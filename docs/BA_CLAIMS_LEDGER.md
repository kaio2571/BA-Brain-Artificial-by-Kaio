# BA — Claims Ledger / Registro de alegações

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Snapshot funcional de código:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`  
**Snapshot Stage 0 de documentação/workflows e CI:** `161309009e5f8eadf59c457859d83933ec80b75a`  
**HEAD documental atual de `main`:** `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` (PR #33; sem alteração de código executável)  
**Branch:** `main`  
**Data desta reconciliação:** 2026-12-06

Este registro vincula cada afirmação técnica a um SHA e a evidência localizada. Não transfere evidência física de um SHA para outro.

## Claims verificáveis

| Alegação | SHA de referência | Evidência | Resultado / limite |
|---|---|---|---|
| Snapshot base usado pela Stage 0 | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | SHA-base da PR #32, que era o HEAD de `main` imediatamente antes desta baseline documental | Confirmado; não significa que `main` permaneça nesse SHA após o merge da PR #32 |
| PRs #25–#31 estão integradas | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Merge commits #25 `6094b72f6edfb442264acb0ccd73e149a733e966`; #26 `cd2d09a6a5ca20f9ebc9b1c9222aad8a4dd6c7ef`; #27 `1670f7dfc61a911df3780f26c9f6e522fbfdabfd`; #28 `3b25684d4052221519e89183eb2355403514edc8`; #29 `aaf29912285674ed8a39d487e3ecc67908ccfbe3`; #30 `2fc694232c9a4bd480d89d21882f357b165704de`; #31 `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Confirmado por API do GitHub |
| PRs #32 e #33 atualizaram a reconciliação documental da `main` | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | PR #32 merge `161309009e5f8eadf59c457859d83933ec80b75a`; PR #33 merge `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7`; PR #33 alterou quatro documentos | Confirmado por API do GitHub; sem mudança nos crates Rust ou manifestos Cargo |
| License Policy passou no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | [Run 47116829156](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47116829156) | SUCCESS |
| Bridge / BA Core / K.BA Rust 1.75 passou no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | [Run 47116829034](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47116829034) | SUCCESS; inclui fmt, Clippy, testes das três crates, probe `--help`, sintaxe do runner e safety contracts |
| K.BA Runtime Rust stable + Rust 1.75 e testes Python 3.11 passaram no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Nenhum run identificado para esse workflow nesse SHA | **NOT RUN neste SHA**; um run anterior em outro SHA não substitui esta evidência |
| BA Core workflow isolado Rust stable + 1.75 passou no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Nenhum run identificado para esse workflow nesse SHA | **NOT RUN neste SHA**; o Bridge run cobre os testes BA Core apenas no job Rust 1.75 |
| Probe físico EnvironmentalSeries executou no Zyphon | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Nenhum log de execução do probe para este SHA fornecido nesta sessão | **NOT RUN** |
| Overhead governado p99 ≤ 10 ms, ≥ 200 chamadas | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Nenhum benchmark governado/ungoverned disponível para este SHA | **NOT RUN** |
| RSS drift ≤ 5% após 1.000 chamadas | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Nenhum ensaio de 1.000 chamadas disponível | **NOT RUN** |
| Auditoria independente Gate 2 no snapshot pré-correção | `da386e3280e7764750df4f344e334535e7260a34` | Relatório independente registrou 1 achado major e 2 minor; não há review independente registrada para `1613090` nem para o HEAD atual `f9cd128` | **FAIL** no snapshot antigo; **INCONCLUSIVE** na `main` atual até auditoria independente do SHA exato |

## Evidência Stage 0 — commit `161309009e5f8eadf59c457859d83933ec80b75a`

| Alegação | SHA | Evidência | Resultado / limite |
|---|---|---|---|
| K.BA Runtime (Python, Rust 1.75 e stable) passou | `161309009e5f8eadf59c457859d83933ec80b75a` | [Run 47130055901](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130055901) | PASS; todos os jobs do workflow passaram |
| BA Core (Rust stable e 1.75) passou | `161309009e5f8eadf59c457859d83933ec80b75a` | [Run 47130053624](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053624) | PASS; fmt, Clippy e testes nos dois toolchains |
| BA Core ↔ K.BA Resource Bridge passou | `161309009e5f8eadf59c457859d83933ec80b75a` | [Run 47130053584](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053584) | PASS; inclui `--help` sem coleta física e safety contracts |
| Coletores RAPL Python passaram | `161309009e5f8eadf59c457859d83933ec80b75a` | [Run 47130053717](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053717) | PASS; testes unitários do coletor, não atribuição energética exclusiva da BA |
| GPL-3.0-only License Policy passou | `161309009e5f8eadf59c457859d83933ec80b75a` | [Run 47130053813](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053813) | PASS |
| Gate 1 / CI Stage 0 está verde | `161309009e5f8eadf59c457859d83933ec80b75a` | Os cinco runs acima | PASS para os workflows listados |
| Gate 2 independente foi aprovado após as correções | `161309009e5f8eadf59c457859d83933ec80b75a` | Nenhuma revisão independente ou review thread registrada para o HEAD corrigido | **INCONCLUSIVE / NOT RUN**; as correções estão no commit, mas a verificação independente não foi demonstrada |
| Probe EnvironmentalSeries executou fisicamente no Zyphon | `161309009e5f8eadf59c457859d83933ec80b75a` | O run Bridge executou somente `--help` sem coleta | **NOT RUN** |
| Adapter Ollama, overhead p99 e RSS drift passaram | `161309009e5f8eadf59c457859d83933ec80b75a` | Sem evidências e sem adapter Ollama integrado no snapshot | **NOT RUN** |


## Evidência pós-merge — HEAD atual `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7`

| Alegação | SHA | Evidência | Resultado / limite |
|---|---|---|---|
| K.BA Runtime pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696433](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696433) | PASS |
| BA Core pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696498](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696498) | PASS |
| BA Core ↔ K.BA Bridge pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696437](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696437) | PASS |
| Coletores RAPL pós-merge passaram | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696488](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696488) | PASS |
| GPL-3.0-only License Policy pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696365](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696365) | PASS |
| Gate 1 / CI da `main` atual | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Os cinco runs acima | PASS; somente para os jobs executados |
| Gate 2 independente da `main` atual | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Nenhuma revisão independente registrada | **INCONCLUSIVE / NOT RUN** |
| Gate 3 — overhead p99 e RSS drift | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Nenhum benchmark representativo vinculado ao SHA | **NOT RUN** |
| Gate 4 — captura EnvironmentalSeries no Zyphon | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Nenhum log físico do probe sequencial vinculado ao SHA | **NOT RUN**; a CI executa somente testes/`--help` do workflow |

## PRs de acompanhamento abertas — evidência exclusiva das branches

Estas PRs ainda **não estão integradas na main**. Os checks abaixo comprovam somente os HEADs das respectivas branches; não alteram o estado de Gate 2, Gate 3 ou Gate 4.

| PR | HEAD da branch | Evidência | Resultado / limite |
|---|---|---|---|
| #34 — reconciliação documental e leases | `0abc94b21065fe56138227ee34f3ea43a7dcf1bd` | [BA Core run 47687060283](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47687060283); [License Policy run 47687060282](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47687060282); [RAPL tests run 47687060237](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47687060237); [K.BA Runtime run 47687060285](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47687060285); [Bridge run 47687060263](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47687060263) | 5/5 PASS; alterações documentais somente; PR aberta, revisão independente pendente |
| #35 — segurança e fail-closed dos runners Zyphon | `20076439300c8b443a7d22b6c57742744db258bc` | [Bridge run 47688652376](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47688652376); [License Policy run 47688652523](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47688652523) | 2/2 PASS; três crates format/Clippy/test, probe --help, sintaxe Bash, 13 testes Gate C e 8 testes runner; PR aberta, revisão independente pendente |
| #35 — hardening de runners e logs de evidência, HEAD validado | `cf682f4c41c926248b844bd3b227ff909acbd7ba` | [Bridge run 47691106597](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691106597); [K.BA Runtime run 47691106768](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691106768); [License Policy run 47691106604](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691106604) | 3/3 PASS; três crates fmt/Clippy/test, probe `--help`, sintaxe de quatro scripts, 16 testes Gate C e 10 testes de runner; sem captura física; revisão independente pendente |
| #34 — snapshot documental validado | `cea8755c892311ce3431b37142e7bd52815787a5` | [BA Core run 47689946400](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47689946400); [K.BA Runtime run 47689946407](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47689946407); [License Policy run 47689946402](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47689946402); [RAPL tests run 47689946413](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47689946413); [Bridge run 47689946398](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47689946398) | 5/5 PASS nesse SHA. Qualquer commit posterior exige CI própria; revisão independente pendente |

A regressão mais relevante da PR #35 injeta uma falha Cargo com status 42 e verifica que o runner retorna esse status sem emitir `RESULT: PASS`. Nenhum probe físico foi executado no Zyphon.

Os checks registrados para PRs abertas são imutáveis por SHA. A consulta dos checks da PR deve sempre usar o HEAD atual; resultados de um predecessor não devem ser considerados aprovação do commit seguinte.

A PR #34 recebeu atualizações documentais posteriores ao HEAD testado `0abc94b`; o resultado 5/5 não deve ser transferido para o novo tip até a conclusão da CI correspondente.

## Evidência histórica que não pode ser transferida

- O gate de continuidade historicamente aprovado em Zyphon está limitado ao SHA `392b425307ce0591e53f4d6d63792597405ebec6`.
- Esse resultado não valida automaticamente P3, EnvironmentalSeries multi-coleta, PRs #25–#31 nem o HEAD `b9842715`.
- A CI pré-merge de cada PR comprova os jobs executados no HEAD daquela PR; o registro acima usa o SHA de merge quando existe run pós-merge.
- O workflow de Bridge no SHA auditado não executa o adapter Ollama nem o probe ambiental real; o passo de `--help` não é captura.

## Regra de atualização

Cada novo commit que introduza capacidade ou evidência deve acrescentar uma linha com:
1. alegação exata, sem termos mais fortes que a prova;
2. SHA exato;
3. caminho e nome de teste ou log;
4. link do run/artefato;
5. resultado `PASS`, `FAIL` ou `NOT RUN`;
6. limites não cobertos.
