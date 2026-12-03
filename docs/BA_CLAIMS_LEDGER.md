# BA — Claims Ledger / Registro de alegações

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Snapshot de código usado nesta auditoria:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`  
**Branch:** `main`  
**Data de verificação:** 2026-12-03

Este registro vincula cada afirmação técnica a um SHA e a evidência localizada. Não transfere evidência física de um SHA para outro.

## Claims verificáveis

| Alegação | SHA de referência | Evidência | Resultado / limite |
|---|---|---|---|
| Snapshot base usado pela Stage 0 | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | SHA-base da PR #32, que era o HEAD de `main` imediatamente antes desta baseline documental | Confirmado; não significa que `main` permaneça nesse SHA após o merge da PR #32 |
| PRs #25–#31 estão integradas | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Merge commits #25 `6094b72f6edfb442264acb0ccd73e149a733e966`; #26 `cd2d09a6a5ca20f9ebc9b1c9222aad8a4dd6c7ef`; #27 `1670f7dfc61a911df3780f26c9f6e522fbfdabfd`; #28 `3b25684d4052221519e89183eb2355403514edc8`; #29 `aaf29912285674ed8a39d487e3ecc67908ccfbe3`; #30 `2fc694232c9a4bd480d89d21882f357b165704de`; #31 `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Confirmado por API do GitHub |
| License Policy passou no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | [Run 47116829156](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47116829156) | SUCCESS |
| Bridge / BA Core / K.BA Rust 1.75 passou no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | [Run 47116829034](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47116829034) | SUCCESS; inclui fmt, Clippy, testes das três crates, probe `--help`, sintaxe do runner e safety contracts |
| K.BA Runtime Rust stable + Rust 1.75 e testes Python 3.11 passaram no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Nenhum run identificado para esse workflow nesse SHA | **NOT RUN neste SHA**; um run anterior em outro SHA não substitui esta evidência |
| BA Core workflow isolado Rust stable + 1.75 passou no HEAD auditado | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` | Nenhum run identificado para esse workflow nesse SHA | **NOT RUN neste SHA**; o Bridge run cobre os testes BA Core apenas no job Rust 1.75 |
| Probe físico EnvironmentalSeries executou no Zyphon | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1` | Nenhum log de execução do probe para este SHA fornecido nesta sessão | **NOT RUN** |
| Overhead governado p99 ≤ 10 ms, ≥ 200 chamadas | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1` | Nenhum benchmark governado/ungoverned disponível para este SHA | **NOT RUN** |
| RSS drift ≤ 5% após 1.000 chamadas | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1` | Nenhum ensaio de 1.000 chamadas disponível | **NOT RUN** |
| Auditoria independente Gate 2 concluída | `b9842715c928a8afc50cb4e0cd18a0c7e7fc1` | Nenhum relatório de auditor separado anexado | **NOT RUN** |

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
