# CNAE-ISS API

API desenvolvida em Rust e hospedada na Vercel que consulta um CNPJ e cruza os CNAEs da empresa com a Lista de Serviços de ISS (LC 116/2003), incluindo correlações com NBS, INDOP e cClassTrib para apoio à análise da tributação de IBS/CBS.

Desenvolvida pela W3 Software.

## Como funciona

1. Recebe o CNPJ informado na requisição.
2. Busca os dados cadastrais da empresa em `api.cnpj-api.com`.
3. Extrai o CNAE principal e os CNAEs secundários.
4. Cruza os CNAEs com a base `data/cnae_servicos.json`.
5. Identifica os itens correspondentes da Lista de Serviços, suas descrições, alíquotas de ISS e CNAEs relacionados.
6. Cruza os itens da LC 116 com a base `data/ibs_cbs_correlacao.json`.
7. Retorna as correlações encontradas com NBS, códigos de atividade do Simples Nacional, INDOP e cClassTrib.
8. Informa os CNAEs que não possuem correspondência na base.

## Uso

```http
GET https://cnae-iss-api.vercel.app/api/consultar?cnpj={cnpj}
```

`cnpj`: obrigatório, 14 caracteres (letras e números). Envie sem pontuação.

### Exemplo

```bash
curl "https://cnae-iss-api.vercel.app/api/consultar?cnpj=14380200000121"
```

No PowerShell, use `curl.exe`.

### Resposta de sucesso (200)

Exemplo ilustrativo e resumido, com empresa fictícia:

```json
{
  "status": "success",
  "empresa": {
    "cnpj": "00000000000000",
    "razao_social": "EMPRESA EXEMPLO LTDA"
  },
  "cnaes_consultados": ["0161099", "6462000"],
  "total_itens_encontrados": 1,
  "itens_lista_servico": [
    {
      "item": "00.00",
      "descricao": "Locação de bens móveis.",
      "aliquota_iss": 0,
      "marcacoes_x_no_pdf": 0,
      "cnaes_correspondentes": [
        {
          "cnae": "0161099",
          "cnae_formatado": "01.61-0-99",
          "atividade": "Atividades de apoio à agricultura não especificadas anteriormente"
        }
      ],
      "ibs_cbs": {
        "total_correlacoes": 1,
        "correlacoes": [
          {
            "item_lc116": "00.00",
            "descricao_item_lc116": "Descrição ilustrativa do item da LC 116",
            "nbs": "000000000",
            "nbs_digitos": "00000000",
            "descricao_nbs": "Descrição ilustrativa da NBS",
            "cod_ativ_sn": "000000",
            "description_ativ_sn": "Descrição ilustrativa da atividade",
            "indop": ["000001"],
            "cclasstrib": ["000001"]
          }
        ]
      }
    }
  ],
  "cnaes_sem_correspondencia": ["6462000"]
}
```

Os dados acima são apenas ilustrativos. A quantidade de correlações IBS/CBS depende do item da Lista de Serviços encontrado nas bases.

### Respostas de erro

As respostas de erro são retornadas em JSON, contendo o status e uma mensagem explicativa. Os exemplos abaixo são ilustrativos.

#### Erro 400 — CNPJ inválido

```json
{
  "status": "error",
  "message": "O CNPJ deve conter 14 caracteres."
}
```

#### Erro 500 — Falha interna

```json
{
  "status": "error",
  "message": "Erro interno ao processar a consulta."
}
```

#### Erro na consulta ao serviço externo

Quando o serviço de consulta de CNPJ recusa a requisição, a API repassa o código HTTP recebido e disponibiliza os detalhes do erro.

```json
{
  "status": "error",
  "message": "Falha ao consultar os dados do CNPJ.",
  "detalhes": {
    "codigo": 401,
    "mensagem": "Token inválido ou não autorizado."
  }
}
```

| Código HTTP | Descrição |
|---|---|
| 200 | Consulta realizada com sucesso. |
| 400 | CNPJ inválido ou com quantidade incorreta de caracteres. |
| 500 | Token não configurado ou falha interna. |
| Outros | Erros retornados pelo serviço externo de consulta de CNPJ. |

## Desenvolvimento

### Requisitos

- [Rust](https://rustup.rs) (versão estável atual)
- [Node.js](https://nodejs.org)
- Vercel CLI (`npm i -g vercel`)
- Token da API de CNPJ (`api.cnpj-api.com`)

### Estrutura

```text
cnae-iss-api/
├── api/
│   └── consultar.rs                 # Endpoint de consulta
├── data/
│   ├── cnae_servicos.json           # Base CNAE x Lista de Serviços de ISS
│   └── ibs_cbs_correlacao.json      # Base LC 116 x NBS x INDOP x cClassTrib
├── index.html                       # Página de teste e documentação
└── Cargo.toml
```

### Rodando localmente

Crie o arquivo `.env.local` na raiz do projeto. Não envie esse arquivo ao Git.

```env
CNPJ_API_TOKEN=seu_token
```

Execute:

```bash
cargo check
vercel dev
```

A API ficará disponível em:

```text
http://localhost:3000/api/consultar?cnpj=14380200000121
```

A página `index.html` chama a API de produção por padrão. Para testar a API local pela página, altere a constante `API_URL`.

## Deploy

Cadastre a variável `CNPJ_API_TOKEN` no painel da Vercel:

**Settings → Environment Variables**

Depois publique:

```bash
vercel --prod
```

## Sobre os dados

A API utiliza duas bases de dados:

- **`cnae_servicos.json`**: relaciona CNAEs às atividades e aos itens da Lista de Serviços de ISS, com informações de alíquotas e correspondências.
- **`ibs_cbs_correlacao.json`**: relaciona itens da LC 116 com NBS, códigos de atividade do Simples Nacional, INDOP e cClassTrib.

As bases foram estruturadas a partir de tabelas de referência. Podem existir ambiguidades ou limitações decorrentes da organização dos documentos originais. Os arquivos JSON são incorporados à compilação; portanto, alterações nas bases exigem uma nova compilação e um novo deploy.

## Aviso

A API é uma ferramenta de consulta e apoio técnico. As correlações entre CNAE e Lista de Serviços de ISS, assim como entre itens da LC 116 e NBS, INDOP e cClassTrib, não constituem determinação automática de enquadramento ou tributação.

Confirme o enquadramento, a alíquota de ISS e o tratamento tributário aplicável na legislação vigente e nas normas oficiais de IBS/CBS.
