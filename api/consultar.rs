use reqwest::header::HeaderMap;
use serde_json::{json, Value};
use std::collections::HashSet;
use vercel_runtime::{run, service_fn, Error, Request, Response, ResponseBody};

const BASE_CNAE_JSON: &str = include_str!("../data/cnae_servicos.json");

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

    if cnpj.len() != 14 {
        return json_response(
            json!({
                "status": "error",
                "message": "Informe um CNPJ com 14 caracteres."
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

    // 6. Ler a base CNAE x Item da Lista de Serviços
    let base_cnae: Value = serde_json::from_str(BASE_CNAE_JSON)?;

    let itens_lista = base_cnae
        .get("itens_lista_servico")
        .and_then(Value::as_array)
        .ok_or("Campo itens_lista_servico não encontrado no JSON")?;

    // 7. Extrair CNAEs da empresa
    let cnaes_empresa = extrair_cnaes(&dados_cnpj);

    // 8. Cruzar CNAEs com os itens da Lista de Serviços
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

        if !correspondencias.is_empty() {
            itens_encontrados.push(json!({
                "item": item.get("item"),
                "descricao": item.get("descricao"),
                "aliquota_iss": item.get("aliquota_iss"),
                "marcacoes_x_no_pdf": item.get("marcacoes_x_no_pdf"),
                "cnaes_correspondentes": correspondencias
            }));
        }
    }

    // 9. Identificar CNAEs sem correspondência
    let cnaes_sem_correspondencia: Vec<String> = cnaes_empresa
        .iter()
        .filter(|cnae| !cnaes_encontrados.contains(*cnae))
        .cloned()
        .collect();

    // 10. Retornar resultado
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
    cnae.chars()
        .filter(|c| c.is_ascii_digit())
        .collect()
}