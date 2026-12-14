# CNAE-ISS API

API em Rust, hospedada na Vercel, que consulta um CNPJ e cruza os CNAEs da empresa com a Lista de Serviços de ISS.

Desenvolvida pela W3 Software.

## Como funciona

1. Recebe o CNPJ.
2. Busca os dados da empresa em `api.cnpj-api.com`.
3. Extrai o CNAE principal e os secundários.
4. Cruza os CNAEs com a base `data/cnae_servicos.json`.
5. Devolve os itens da Lista de Serviços, as alíquotas e os CNAEs sem correspondência.

## Uso

```
GET https://cnae-iss-api.vercel.app/api/consultar?cnpj={cnpj}
```

`cnpj`: obrigatório, 14 caracteres (letras e números). Envie sem pontuação.

```bash
curl "https://cnae-iss-api.vercel.app/api/consultar?cnpj=14380200000121"
```

No PowerShell, use `curl.exe`.

### Resposta (200)

Exemplo ilustrativo e resumido, com empresa fictícia:

```json
{
  "status": "success",
  "empresa": { "cnpj": "00000000000000", "razao_social": "EMPRESA EXEMPLO LTDA" },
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
      ]
    }
  ],
  "cnaes_sem_correspondencia": ["6462000"]
}
```

### Erros

| Código | Quando acontece |
|---|---|
| 400 | O CNPJ não tem 14 caracteres. |
| 500 | Token não configurado ou falha interna (nesse caso a resposta pode não ser JSON). |
| Outros | O serviço de CNPJ recusou a consulta. O código é repassado, com os dados em `detalhes`. |

## Desenvolvimento

### Requisitos

- [Rust](https://rustup.rs) (versão estável atual)
- [Node.js](https://nodejs.org) e Vercel CLI (`npm i -g vercel`)
- Token da API de CNPJ (`api.cnpj-api.com`)

### Estrutura

```
cnae-iss-api/
├── api/consultar.rs         # função da API
├── data/cnae_servicos.json  # base CNAE x Lista de Serviços
├── index.html               # página de teste e documentação
└── Cargo.toml
```

### Rodando localmente

Crie o arquivo `.env.local` na raiz e não o envie ao Git:

```
CNPJ_API_TOKEN=seu_token
```

Depois:

```bash
cargo check
vercel dev
```

A API fica em `http://localhost:3000/api/consultar?cnpj=14380200000121`.

A página `index.html` chama a API de produção. Para testar a API local por ela, altere a constante `API_URL`.

### Deploy

Cadastre a variável `CNPJ_API_TOKEN` no painel da Vercel (Settings → Environment Variables) e publique:

```bash
vercel --prod
```

## Sobre os dados

A base foi reconstruída a partir de uma tabela em PDF, e há blocos com layout ambíguo. A base embutida é incluída na compilação: depois de alterar o JSON, faça um novo deploy.

A API serve como apoio. Confirme o enquadramento e a alíquota do ISS na legislação do município.
