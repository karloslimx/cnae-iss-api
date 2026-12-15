use reqwest::header::HeaderMap;
use serde_json::{Value, json};
use std::collections::HashSet;
use vercel_runtime::{Error, Request, Response, ResponseBody, run, service_fn};

const BASE_CNAE_JSON: &str = include_str!("../data/cnae_servicos.json");
const BASE_IBS_CBS_JSON: &str = include_str!("../data/ibs_cbs_correlacao.json");

#[tokio::main]
async fn main() -> Result<(), Error> {
    run(service_fn(handler)).await
}

async fn handler(req: Request) -> Result<Response<ResponseBody>, Error> {
    // 1. CORS: responder às requisições preflight
    if req.method() == "OPTIONS" {
        return Ok(Response::builder()
            .status(204)
            .header("Access-Control-Allow-Origin", "*")
            .header("Access-Control-Allow-Methods", "GET, OPTIONS")
            .header("Access-Control-Allow-Headers", "Content-Type, Accept")
            .header("Access-Control-Max-Age", "86400")
            .body(ResponseBody::from(String::new()))?);
    }

    // 2. Receber e normalizar o CNPJ
    let uri = req.uri().to_string();

    let cnpj = uri
        .split("cnpj=")
        .nth(1)
        .unwrap_or("")
        .split('&')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();

    if cnpj.len() != 14 || !cnpj.chars().all(|c| c.is_ascii_digit()) {
        return json_response(
            json!({
                "status": "error",
                "message": "Informe um CNPJ com 14 caracteres numéricos."
            }),
            400,
        );
    }

    // 3. Obter token da API
    let token = match std::env::var("CNPJ_API_TOKEN") {
        Ok(value) => value,
        Err(_) => {
            return json_response(
                json!({
                    "status": "error",
                    "message": "Token da API CNPJ não configurado."
                }),
                500,
            );
        }
    };

    // 4. Preparar cabeçalhos
    let mut headers = HeaderMap::new();

    headers.insert(
        "api-token",
        token.parse().map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Token inválido: {e}"),
            )
        })?,
    );

    // 5. Consultar API externa
    let response = reqwest::Client::new()
        .get(format!("https://api.cnpj-api.com/v1/cnpj/{cnpj}"))
        .headers(headers)
        .send()
        .await?;

    let status = response.status();
    let dados_cnpj: Value = response.json().await?;

    if !status.is_success() {
        return json_response(
            json!({
                "status": "error",
                "message": "Não foi possível consultar o CNPJ.",
                "detalhes": dados_cnpj
            }),
            status.as_u16(),
        );
    }

    // 6. Carregar a base CNAE x Item da Lista de Serviços
    let base_cnae: Value = serde_json::from_str(BASE_CNAE_JSON)?;

    let itens_lista = base_cnae
        .get("itens_lista_servico")
        .and_then(Value::as_array)
        .ok_or("Campo itens_lista_servico não encontrado no JSON")?;

    // 7. Carregar a base IBS/CBS x Item LC 116
    let base_ibs_cbs: Value = serde_json::from_str(BASE_IBS_CBS_JSON)?;

    let itens_lc116_ibs_cbs = base_ibs_cbs
        .get("itens_lc116")
        .and_then(Value::as_array)
        .ok_or("Campo itens_lc116 não encontrado no JSON IBS/CBS")?;

    // 8. Extrair CNAEs da empresa
    let cnaes_empresa = extrair_cnaes(&dados_cnpj);

    // 9. Cruzar CNAEs com os itens da Lista de Serviços
    let mut itens_encontrados = Vec::new();
    let mut cnaes_encontrados = HashSet::new();

    for item in itens_lista {
        let cnaes_item = match item.get("cnaes").and_then(Value::as_array) {
            Some(cnaes) => cnaes,
            None => continue,
        };

        let mut correspondencias = Vec::new();

        for cnae_item in cnaes_item {
            let codigo = cnae_item
                .get("cnae")
                .and_then(valor_para_string)
                .map(normalizar_cnae);

            let codigo = match codigo {
                Some(codigo) => codigo,
                None => continue,
            };

            if cnaes_empresa.contains(&codigo) {
                correspondencias.push(cnae_item.clone());
                cnaes_encontrados.insert(codigo);
            }
        }

        if correspondencias.is_empty() {
            continue;
        }

        // 10. Identificar o item LC 116 para cruzar com IBS/CBS
        let item_lc116 = item
            .get("item")
            .and_then(valor_para_string)
            .map(|s| normalizar_item_lc116(&s));

        let correlacoes_ibs_cbs = match item_lc116.as_deref() {
            Some(codigo_item) => buscar_correlacoes_ibs_cbs(itens_lc116_ibs_cbs, codigo_item),
            None => Vec::new(),
        };

        // 11. Retornar item com CNAE + IBS/CBS
        itens_encontrados.push(json!({
            "item": item.get("item"),
            "descricao": item.get("descricao"),
            "aliquota_iss": item.get("aliquota_iss"),
            "marcacoes_x_no_pdf": item.get("marcacoes_x_no_pdf"),
            "cnaes_correspondentes": correspondencias,
            "ibs_cbs": {
                "total_correlacoes": correlacoes_ibs_cbs.len(),
                "correlacoes": correlacoes_ibs_cbs
            }
        }));
    }

    // 12. Identificar CNAEs sem correspondência
    let cnaes_sem_correspondencia: Vec<String> = cnaes_empresa
        .iter()
        .filter(|cnae| !cnaes_encontrados.contains(*cnae))
        .cloned()
        .collect();

    // 13. Retornar resultado
    json_response(
        json!({
            "status": "success",
            "empresa": dados_cnpj,
            "cnaes_consultados": cnaes_empresa,
            "total_itens_encontrados": itens_encontrados.len(),
            "itens_lista_servico": itens_encontrados,
            "cnaes_sem_correspondencia": cnaes_sem_correspondencia
        }),
        200,
    )
}

// Retorna todas as correlações IBS/CBS de um item LC 116
fn buscar_correlacoes_ibs_cbs(itens_lc116: &[Value], item_procurado: &str) -> Vec<Value> {
    let mut correlacoes = Vec::new();

    for item_lc116 in itens_lc116 {
        let codigo_item = item_lc116
            .get("item_lc116")
            .and_then(Value::as_str)
            .map(normalizar_item_lc116);

        let codigo_item = match codigo_item {
            Some(codigo) => codigo,
            None => continue,
        };

        if codigo_item != item_procurado {
            continue;
        }

        let descricao_item = item_lc116.get("descricao");

        let nbs_lista = match item_lc116.get("nbs").and_then(Value::as_array) {
            Some(lista) => lista,
            None => continue,
        };

        for nbs_item in nbs_lista {
            let indop_lista = nbs_item
                .get("indop")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            let cclasstrib_lista = nbs_item
                .get("cclasstrib")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            correlacoes.push(json!({
                "item_lc116": item_lc116.get("item_lc116"),
                "descricao_item_lc116": descricao_item,
                "nbs": nbs_item.get("nbs"),
                "nbs_digitos": nbs_item.get("nbs_digitos"),
                "descricao_nbs": nbs_item.get("descricao_nbs"),
                "cod_ativ_sn": nbs_item.get("cod_ativ_sn"),
                "descricao_ativ_sn": nbs_item.get("descricao_ativ_sn"),
                "indop": indop_lista,
                "cclasstrib": cclasstrib_lista
            }));
        }
    }

    correlacoes
}

// Normaliza item LC 116: "01.01", "0101" e "1.01" -> "0101"
fn normalizar_item_lc116(item: &str) -> String {
    let digitos: String = item.chars().filter(|c| c.is_ascii_digit()).collect();

    if digitos.len() == 3 {
        format!("0{digitos}")
    } else {
        digitos
    }
}

// Retorna JSON com cabeçalhos CORS
fn json_response(data: Value, status: u16) -> Result<Response<ResponseBody>, Error> {
    Ok(Response::builder()
        .status(status)
        .header("Content-Type", "application/json; charset=utf-8")
        .header("Access-Control-Allow-Origin", "*")
        .header("Access-Control-Allow-Methods", "GET, OPTIONS")
        .header("Access-Control-Allow-Headers", "Content-Type, Accept")
        .body(ResponseBody::from(data.to_string()))?)
}

// Extrai CNAEs principal e secundários de diferentes formatos
fn extrair_cnaes(dados: &Value) -> HashSet<String> {
    let mut cnaes = HashSet::new();

    let principal = dados
        .get("atividade_principal")
        .or_else(|| dados.get("cnae_principal"))
        .or_else(|| dados.get("AtividadePrincipal"));

    if let Some(principal) = principal {
        if let Some(codigo) = extrair_codigo(principal) {
            cnaes.insert(codigo);
        }
    }

    let secundarios = dados
        .get("atividades_secundarias")
        .or_else(|| dados.get("cnaes_secundarios"))
        .or_else(|| dados.get("AtividadesSecundarias"));

    if let Some(secundarios) = secundarios {
        if let Some(lista) = secundarios.as_array() {
            for atividade in lista {
                if let Some(codigo) = extrair_codigo(atividade) {
                    cnaes.insert(codigo);
                }
            }
        }
    }

    cnaes
}

fn extrair_codigo(atividade: &Value) -> Option<String> {
    let codigo = if atividade.is_object() {
        atividade
            .get("codigo")
            .or_else(|| atividade.get("cnae"))
            .or_else(|| atividade.get("code"))
            .or_else(|| atividade.get("Codigo"))
    } else {
        Some(atividade)
    };

    codigo
        .and_then(valor_para_string)
        .map(normalizar_cnae)
        .filter(|codigo| !codigo.is_empty())
}

fn valor_para_string(valor: &Value) -> Option<String> {
    if let Some(texto) = valor.as_str() {
        return Some(texto.to_string());
    }

    if valor.is_number() {
        return Some(valor.to_string());
    }

    None
}

fn normalizar_cnae(cnae: String) -> String {
    cnae.chars().filter(|c| c.is_ascii_digit()).collect()
}
