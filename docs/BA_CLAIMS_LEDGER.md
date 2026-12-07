# BA — Claims Ledger / Registro de alegações

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Snapshot funcional de código:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`  
**Snapshot Stage 0 de documentação/workflows e CI:** `161309009e5f8eadf59c457859d83933ec80b75a`  
**Último incremento funcional do BACKBONE:** PR #47, squash merge `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`, integrando H0.6 PCI config discovery read-only; PR #46 integrou H0.4.1; PR #45 integrou H0.5/mapa mestre; PR #44 integrou H0.3/H0.4 e PR #43 integrou UEFI Foundation/H0.1/H0.2. O HEAD corrente de `main` é dinâmico e deve ser obtido do Git.
**Branch:** `main`  
**Data desta reconciliação:** 2026-12-07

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

| PR #39 — continuidade operacional fechada | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` (PR HEAD `6203cca387dfb950c91956f4e475f281f6b1cfca`) | [PR #39](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/39); `restart_reconciliation_persists_interruption_once_without_reactivating_lease`; host protocol `ledger_startup_lease_recovery`; `schema_v2_manifest_links_and_restores_environmental_series_with_v1_children`; `schema_v2_capture_rejects_environment_snapshot_from_another_organism` | MERGED; CI pré e pós-merge 3/3 nos workflows acionados; manifesto v2 opcional preserva artefatos v1; leases interrompidas recebem marcador durável sem reativação/replay; sem captura física Zyphon |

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


## Evidência pós-merge histórica — HEAD `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` (PR #33)

| Alegação | SHA | Evidência | Resultado / limite |
|---|---|---|---|
| K.BA Runtime pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696433](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696433) | PASS |
| BA Core pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696498](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696498) | PASS |
| BA Core ↔ K.BA Bridge pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696437](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696437) | PASS |
| Coletores RAPL pós-merge passaram | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696488](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696488) | PASS |
| GPL-3.0-only License Policy pós-merge passou | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | [Run 47685696365](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696365) | PASS |
| Gate 1 / CI no SHA histórico da `main` | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Os cinco runs acima | PASS; somente para os jobs executados naquele SHA |
| Gate 2 independente naquele snapshot | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Nenhuma revisão independente registrada | **INCONCLUSIVE / NOT RUN**; o veredicto atual continua inconclusivo também no merge commit `404096ed` |
| Gate 3 — overhead p99 e RSS drift | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Nenhum benchmark representativo vinculado ao SHA | **NOT RUN** |
| Gate 4 — captura EnvironmentalSeries no Zyphon | `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` | Nenhum log físico do probe sequencial vinculado ao SHA | **NOT RUN**; a CI executa somente testes/`--help` do workflow |

## Consolidação das PRs de acompanhamento — evidência exclusiva por SHA

As PRs #34 e #35 foram encerradas sem merge como supersedidas pela PR #36. A PR #36 foi merged na `main` em `404096ed483aa7e074d4507241b1c5162622e2dc`. Seus HEADs originais foram preservados como pais do commit de consolidação `b8e1dd72a0700ef5715f8d0c27e5f1c8829d4d8c`; a revisão de 14 caminhos não encontrou sobreposição entre as duas propostas.

| PR | HEAD / vínculo | Evidência | Resultado / limite |
|---|---|---|---|
| #34 — reconciliação documental (supersedida) | `00f6b672d1f5bfddf3dea9eab0ad307cb7f3c40f` | [BA Core 47691611418](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691611418); [K.BA Runtime 47691611496](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691611496); [License 47691611422](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691611422); [RAPL 47691611457](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691611457); [Bridge 47691611424](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691611424) | 5/5 PASS; alterações somente documentais; encerrada sem merge, incorporada à árvore candidata #36 |
| #35 — hardening dos runners (supersedida) | `cf682f4c41b00cc727195321a37efebbc8ed860a` | [Bridge 47691106597](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691106597); [K.BA Runtime 47691106768](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691106768); [License 47691106604](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47691106604) | 3/3 PASS; 16 testes Gate C, 10 testes dos runners, sem captura física; encerrada sem merge, incorporada à árvore candidata #36 |
| #36 — consolidação documental + hardening (merged) | HEAD `7620fdc75ee8be44dc1d0622ae47175dddd4330`; merge `404096ed483aa7e074d4507241b1c5162622e2dc` | [Bridge 47692540210](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692540210); [K.BA Runtime 47692540132](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692540132); [BA Core 47692540217](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692540217); [RAPL 47692540179](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692540179); [License 47692540122](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692540122) | 5/5 PASS no HEAD da PR; 14 caminhos integrados; revisão independente não registrada; merge por exceção autorizada, Gate 2 INCONCLUSIVE |
| #36 — follow-up documental pré-merge (snapshot `7fe55a7f9657818597622841a982baed91181c47`) | `7fe55a7f9657818597622841a982baed91181c47` | [Bridge 47692971592](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692971592); [K.BA Runtime 47692971565](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692971565); [BA Core 47692971614](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692971614); [RAPL 47692971561](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692971561); [License 47692971553](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47692971553) | 5/5 PASS; Bridge: 16 testes Gate C + 10 testes EnvironmentalSeries runners; sem captura física; revisão independente pendente |

A regressão mais relevante originada na PR #35 injeta uma falha Cargo com status 42 e verifica que o runner retorna esse status sem emitir `RESULT: PASS`. Nenhum probe físico foi executado no Zyphon.

O follow-up documental `7fe55a7f9657818597622841a982baed91181c47`, que registra a supersessão das propostas, também passou 5/5 workflows nos runs acima. Esse resultado pertence somente a esse SHA; o novo commit que registra esta evidência exige sua própria CI. Resultados de um predecessor nunca devem ser considerados aprovação automática do commit seguinte.

## Evidência pós-merge — merge commit funcional da PR #36 `404096ed483aa7e074d4507241b1c5162622e2dc`

| Alegação | SHA | Evidência | Resultado / limite |
|---|---|---|---|
| PR #36 integrada | `404096ed483aa7e074d4507241b1c5162622e2dc` | [PR #36](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/36); merge commit com pais `f9cd128` e `7620fdc` | MERGED por autorização explícita do mantenedor; não equivale a Gate 2 PASS |
| K.BA Runtime pós-merge | `404096ed483aa7e074d4507241b1c5162622e2dc` | [Run 47694722988](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722988) | PASS |
| BA Core pós-merge | `404096ed483aa7e074d4507241b1c5162622e2dc` | [Run 47694722917](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722917) | PASS |
| BA Core ↔ K.BA Bridge pós-merge | `404096ed483aa7e074d4507241b1c5162622e2dc` | [Run 47694722979](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722979) | PASS; três crates, probe `--help`, sintaxe dos quatro scripts, 16 testes Gate C e 10 testes EnvironmentalSeries runners |
| RAPL Collector Tests pós-merge | `404096ed483aa7e074d4507241b1c5162622e2dc` | [Run 47694722951](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722951) | PASS |
| License Policy pós-merge | `404096ed483aa7e074d4507241b1c5162622e2dc` | [Run 47694722929](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722929) | PASS |
| Gate 1 / CI pós-merge | `404096ed483aa7e074d4507241b1c5162622e2dc` | Os cinco workflows acima | PASS |
| Gate 2 independente | `404096ed483aa7e074d4507241b1c5162622e2dc` | Nenhum review/verdict independente registrado; merge por exceção autorizada | **INCONCLUSIVE / NOT RUN**; Etapa 1 segue bloqueada |
| Gate 3 — overhead p99 e RSS drift | `404096ed483aa7e074d4507241b1c5162622e2dc` | Nenhum benchmark vinculado ao merge SHA | **NOT RUN** |
| Gate 4 — captura EnvironmentalSeries no Zyphon | `404096ed483aa7e074d4507241b1c5162622e2dc` | Nenhum log físico do probe vinculado ao merge SHA | **NOT RUN** |

## Sincronização documental pós-merge — PR #37

| Alegação | SHA | Evidência | Resultado / limite |
|---|---|---|---|
| PR #37 integrada | `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614` | [PR #37](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/37); HEAD pré-merge `3fb69fc48ef03471be1d692515315cf111e9af62` | MERGED; quatro arquivos documentais; sem alterações executáveis |
| K.BA Runtime pré-merge | `3fb69fc48ef03471be1d692515315cf111e9af62` | [Run 47695407998](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695407998) | PASS |
| BA Core pré-merge | `3fb69fc48ef03471be1d692515315cf111e9af62` | [Run 47695407929](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695407929) | PASS |
| Bridge pré-merge | `3fb69fc48ef03471be1d692515315cf111e9af62` | [Run 47695407971](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695407971) | PASS; 16 testes Gate C e 10 testes EnvironmentalSeries runners, sem captura física |
| RAPL e License pré-merge | `3fb69fc48ef03471be1d692515315cf111e9af62` | [RAPL 47695408251](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695408251); [License 47695407930](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695407930) | PASS |
| K.BA Runtime pós-merge | `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614` | [Run 47695675381](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695675381) | PASS |
| BA Core pós-merge | `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614` | [Run 47695675266](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695675266) | PASS |
| Bridge pós-merge | `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614` | [Run 47695675334](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695675334) | PASS; testes das três crates, `--help`, sintaxe shell e testes regressivos |
| RAPL e License pós-merge | `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614` | [RAPL 47695675351](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695675351); [License 47695675341](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47695675341) | PASS |
| Gate 1 / CI pós-merge da PR #37 | `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614` | Os cinco workflows pós-merge acima | PASS |
| Gate 2 independente | Último merge funcional `404096ed`; sync documental `2959bc0` | Nenhum parecer independente registrado; merge #36 ocorreu por exceção autorizada | **INCONCLUSIVE / NOT RUN**; Etapa 1 segue bloqueada |

A PR #37 não alterou o veredicto do Gate 2 nem iniciou a Etapa 1. O HEAD corrente de `main` deve ser obtido dinamicamente no checkout; os SHAs acima identificam os merges e recibos específicos, não um HEAD presumido para commits futuros.

## Continuidade operacional — PR #39

| Alegação | SHA | Evidência | Resultado / limite |
|---|---|---|---|
| PR #39 integrada | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | [PR #39](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/39); PR HEAD `6203cca387dfb950c91956f4e475f281f6b1cfca` | MERGED; 8 arquivos; continuidade de leases e vínculo de EnvironmentalSeries |
| K.BA Runtime pré-merge | `6203cca387dfb950c91956f4e475f281f6b1cfca` | [Run 47698638864](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47698638864) | PASS; Rust stable/1.75 e Python |
| BA Core ↔ K.BA Bridge pré-merge | `6203cca387dfb950c91956f4e475f281f6b1cfca` | [Run 47698638901](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47698638901) | PASS; fmt, Clippy, testes das três crates, `--help`, quatro scripts shell e 16 + 10 testes regressivos |
| License Policy pré-merge | `6203cca387dfb950c91956f4e475f281f6b1cfca` | [Run 47698638889](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47698638889) | PASS |
| RAPL Collector Tests pré-merge | `6203cca387dfb950c91956f4e475f281f6b1cfca` | Workflow não foi acionado por filtro de caminhos; PR #39 não alterou fontes RAPL | NOT TRIGGERED; não declarar teste RAPL como PASS nesta PR |
| K.BA Runtime pós-merge | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | [Run 47698973168](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47698973168) | PASS |
| BA Core ↔ K.BA Bridge pós-merge | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | [Run 47698973101](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47698973101) | PASS; três crates, probe `--help`, sintaxe shell e 26 testes regressivos; sem captura física |
| License Policy pós-merge | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | [Run 47698973099](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47698973099) | PASS |
| Gate 1 / CI pós-merge da PR #39 | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | Três workflows acionados acima | PASS 3/3; RAPL não acionado por path filter |
| Gate 2 independente | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | Nenhum parecer independente registrado para este SHA | **INCONCLUSIVE / NOT RUN**; CI e merge não substituem revisão |
| Gate 3 — overhead p99/RSS drift | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | Sem benchmark governado/ungoverned no SHA | **NOT RUN** |
| Gate 4 — EnvironmentalSeries física no Zyphon | `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` | CI executou somente probe `--help`, sem coleta | **NOT RUN** |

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

 
## Continuidade — PR #41 incorporada pela PR #42

| Alegação | SHA / referência | Evidência | Resultado / limite |
|---|---|---|---|
| Port de intenção durável de feedback | PR #41, branch `feature/kba-durable-feedback-ledger-v0.1`; upstream #137 HEAD `35149c9caabffe8d98544bd0d60fd2fda6337648` | `kba_bridge/memory.py::prepare_feedback_operation`; `kba_bridge/client.py::_apply_feedback_operation`; DB v1→v2 | **MERGED via PR #42**; CI aprovada no HEAD unificado #42 |
| Recuperação após crash sem reaplicar plasticidade duas vezes | PR #41; upstream #137 | `tests/unit/test_kba_durable_feedback_ledger.py` cobre crash antes do dispatch, após mutação, após export, durante e depois do commit | **PASS — software/process integration** no pacote #42; garantia local at-least-once + idempotência, não exactly-once distribuído |
| Replanejamento após restart usando feedback persistido | PR #41; upstream #126 HEAD `eecffb2c5d8e86b86df7073838d4a172e51f46cf` | `tests/unit/test_kba_evidence_driven_memory_cycle.py::test_validated_feedback_survives_host_restart_and_changes_next_plan` | **MERGED via PR #42**; fixtures sintéticas, não evidência de benefício ambiental real |
| Privacidade/minimização do Ledger | PR #41; upstream #135/#137 | Payload mínimo tipado, notas livres removidas, eventos metadata-only, arquivo SQLite 0600 e pragmas documentados | **INTEGRADA VIA PR #42**; não há criptografia em repouso nem garantia de apagamento físico |

 
## Ciclo adaptativo v1 — integrado à main pela PR #42

| Alegação | Artefato | Evidência prevista/existente | Estado e limite |
|---|---|---|---|
| Checkpoint preserva estado adaptativo sem restaurar ambiente/clock antigo | `ba_core/src/adaptive_checkpoint.rs`, probe capture/verify | Rust tests, child-process termination, concorrência, dois processos Linux | **Merged via PR #42**; FNV não autentica/cifra; sem power-loss |
| Falha pós-rename é distinguida de falha pré-commit | `CheckpointError::CommittedButDurabilityUnconfirmed` | Teste com falha injetada de sync do diretório | **Merged via PR #42**; não garante durabilidade do dispositivo |
| Shadow decision é caller-owned e read-only | `adaptive_remediation.rs`, Linux cgroup modules | Unit tests e probe vertical sintético | **Merged via PR #42**; owner/delegation ainda são declarações, não kernel attestation |
| Ciclo BA Core liga evidência→Allostasis→Homeostasis/World→checkpoint→Shadow | `adaptive_vertical_cycle_probe.rs` | Probe determinístico sintético; exige `action_applied=false` | **Merged via PR #42**; sem dados de workload real ou benefício causal |
| Feedback K.BA sobrevive a crash/restart e muda o próximo plano | `kba_bridge/client.py`, `memory.py` e testes | PR #42 final HEAD `9fe86a782a4321fd3785503430e643038e6f8f89`; crash/memory suite 42 testes e regressão feedback→restart→replan | **PASS — software/process integration**; fixtures sintéticas, não benefício ambiental real |
| Decisão Shadow alimenta feedback K.BA apenas após resultado validado | Ainda sem adapter | Contrato de eventos ainda não implementado | **NOT IMPLEMENTED**; não tratar Shadow eligibility como resultado |
| Closed-loop físico no host | Guardian/leases/Actuation Helper/Phase 5.7 | Sem teste físico de atuação neste incremento | **NOT RUN / NOT AUTHORIZED** |


## Adaptive Cycle v1 — software acceptance record

| Claim | Exact evidence | State | Limitation |
|---|---|---|---|
| BA Core vertical cycle compiles and executes on Rust 1.75/stable | PR #42 exact final HEAD `9fe86a782a4321fd3785503430e643038e6f8f89`; 16 applicable check-runs successful | **PASS — software** | Deterministic synthetic fixture; candidate remains Shadow |
| Adaptive checkpoint capture/restore works across processes | Same exact PR #42 HEAD; BA Core and adaptive-cycle workflows | **PASS — software/process integration** | No power-loss/kernel/storage-controller claim |
| Checkpoint persistence fault, process interruption and concurrency tests pass | Same exact PR #42 HEAD; BA Core and adaptive-cycle workflows | **PASS — software** | Last successful rename wins; no logical cross-process version arbitration |
| K.BA durable feedback/crash recovery passes | Same exact PR #42 HEAD; K.BA crash-recovery workflow; 42 Python tests | **PASS — software/process integration** | Local durable intent + at-least-once dispatch + idempotent application; not distributed exactly-once |
| Feedback persists and changes next plan after restart | Same exact PR #42 HEAD; K.BA feedback/replanning workflow | **PASS — synthetic re-planning regression** | Does not prove real-world adaptive benefit |
| BA Core ↔ K.BA Bridge and host safety contracts pass | Same exact PR #42 HEAD; Bridge workflow | **PASS — software** | No actuation enabled |
| Independent source review | Explicitly waived by maintainer for PR #42 | **WAIVED — no independent review** | The waiver is not an independent technical approval |
| Consolidated physical Zyphon validation | No run on exact consolidated HEAD | **NOT RUN** | Prior upstream host evidence is not fork evidence |
| Causal workload benefit / market readiness | No real-workload campaign or product acceptance | **NOT RUN** | No claim made |


## BA BACKBONE — snapshot histórico pré-merge da PR #44 (2026-12-06; supersedido pela seção pós-merge)

| Alegação | Referência | Evidência | Estado / limite |
|---|---|---|---|
| UEFI Foundation A/B builds and boots in OVMF | PR #43 final PR HEAD `e6b166fb29b3ec7457d3b09cadee5d9a59932e3f`; source upstream PR #63 HEAD `c94a25dad4027a298aac04a05b1180a41ad851ae` | UEFI workflow [`47712452422`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47712452422); 63 unit tests, format, Clippy default + `qemu-smoke,gpt-probe`, PE/COFF and QEMU/OVMF read-only smoke. PR #43 closed with 7/7 workflows and 14/14 check-runs successful; merge `e55407fd2b1ef33acc8aa05285784c9a783667d3` | **PASS — software/VM only**; no physical Zyphon proof or installer |
| BACKBONE H/S/N platform architecture | Upstream PR #73 HEAD `1e3778c74d15c38ac16056dfbfad6b5ac1bfda66` | Imported document `docs/BA_BACKBONE_PLATFORM_ARCHITECTURE.md` | **SPECIFICATION**; no Sovereign supervisor, hypervisor, Native kernel or Operating Environment Manager |
| HCIS architecture and capability audit | Upstream PR #104 HEAD `be3548b471a03c955ed1c95224da4e03551e4e25` | `docs/BA_HARDWARE_COMPATIBILITY_AND_INITIALIZATION.md`; dated historical audit | **SPECIFICATION**; no driver resolver, package coordinator, installer or offline recovery |
| Linux PCI/USB Hosted inventory H0.1 | PR #43 final PR HEAD `e6b166fb29b3ec7457d3b09cadee5d9a59932e3f`; source upstream PR #105 HEAD `4be81bd1efa69c7a16f7784576a90101b780b4fa` | BA Core workflow [`47712452420`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47712452420): 389 library tests on Rust stable and 1.75, including the 8 Linux inventory tests and 4 example tests | **PASS — fork software/fixtures**; read-only only; physical Zyphon inventory and driver/compatibility authority not claimed |
| Physical Zyphon validation of fork BACKBONE | No physical execution receipt bound to the merged PR #43 SHA | No cold boot / physical installer / kernel handoff log | **NOT RUN** |
| Installer, Bootstrap, `ExitBootServices()`, Boot Manager and Recovery | No implementation artifact in merged main | Gates C–F of `BA_BACKBONE_UEFI_FOUNDATION.md` | **NOT IMPLEMENTED** |

The H0.1 source module is read-only and separate from BA Core telemetry. The QEMU/OVMF smoke validates only the firmware application path and disposable virtual GPT fixtures; it does not prove installation or physical hardware boot. The merged PR #43 passed 7/7 PR workflows and 14/14 check-runs on exact HEAD `e6b166fb29b3ec7457d3b09cadee5d9a59932e3f`. The maintainer waived independent review; no independent technical approval is claimed. No upstream result is promoted to a fork claim without a matching fork SHA.


### BACKBONE — exact-HEAD validation receipt

| Workflow | Run | Resultado | Escopo comprovado |
|---|---:|---|---|
| BA BACKBONE UEFI (pull_request) | [47710020784](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47710020784) | **PASS** | Rust 1.91, 56 testes, fmt, Clippy default + QEMU/GPT features, PE/COFF e boot OVMF + fixture GPT |
| BA BACKBONE UEFI (push) | [47709920611](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47709920611) | **PASS** | Mesmo smoke UEFI/OVMF |
| BA Core stable / Rust 1.75 | [47710020738](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47710020738) | **PASS** | 389 testes de biblioteca por toolchain; 8 testes do inventário PCI/USB e 4 testes de exemplo |
| BA Core ↔ K.BA Bridge | [47710020719](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47710020719) | **PASS** | Rust 1.75, Core + Bridge + regressões |
| K.BA Runtime | [47710020895](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47710020895) | **PASS** | Rust stable/1.75 e cliente Python/memória |
| BA Adaptive Cycle v1 | [47710020858](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47710020858) | **PASS** | Rust stable/1.75, checkpoint/probe |
| RAPL Collector Tests | [47710020771](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47710020771) | **PASS** | Testes do coletor |
| License Policy | [47710020708](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47710020708) | **PASS** | GPL-3.0-only |

Todos os 7 workflows de pull request terminaram em sucesso no HEAD `7e4b00cce9ff6e3889c88787c6f07b220c27ff8f`; 13/13 check-runs do SHA concluíram com `success`. Os workflows de push UEFI e License também passaram. A revisão independente permanece PENDING; validação física do BACKBONE no Zyphon permanece NOT RUN.

### BACKBONE — Gate B H0.2 exact code/test evidence

| Alegação | Referência exata | Evidência | Estado / limite |
|---|---|---|---|
| CPUID do processador corrente é decodificado com leaves limitadas e flags sem afirmar prontidão de execução | Code/test HEAD `a9af12ef379d1c08eff2b1dda79a5c93e7b6a932`; `ba_backbone/src/platform_discovery.rs` | Sete testes puros; UEFI workflow `47712195496` | **PASS — software**; somente o logical processor corrente; AVX/OSXSAVE não verificam XCR0 nem autorizam uso de instruções |
| UEFI Configuration Table reconhece GUIDs ACPI/SMBIOS | Mesmo code/test HEAD; `uefi::system::with_config_table` | Testes de contagem, ponteiros nulos e duplicatas; execução BA Setup no OVMF | **PASS — presença somente**; conteúdo, checksum, versão e endereços das tabelas não foram lidos/validados |
| BA Setup continua inicializando após H0.2 e valida GPT read-only em fixtures descartáveis | Mesmo code/test HEAD; [PR run `47712195496`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47712195496) | 63 testes da crate (56 baseline + 7 H0.2), fmt, Clippy default + features, PE/COFF e QEMU/OVMF; o log confirma GPT primária/backup e GUIDs duplicados em três discos descartáveis | **PASS — software/VM**; não é instalação nem boot físico |
| H0.2 e regressões relacionadas passam na integração do fork | Mesmo code/test HEAD; 7 workflows PR e 13 check-runs | BA Core stable/1.75, Bridge, K.BA Runtime, Adaptive Cycle, RAPL, License e BACKBONE UEFI | **PASS — software**; exatidão limitada ao SHA indicado |
| Gate B é inventário de plataforma completo | O parser de payloads ACPI/SMBIOS e a topologia SMP/cache/NUMA/PCIe ainda não estão integrados à main | CPUID do núcleo atual e presença de GUIDs de firmware estão na main; parser puro H0.3 está somente na Draft PR #44 | **NOT COMPLETE**; H0.4 deve provar range/mapping antes de qualquer leitura física |
| BACKBONE instalado e boot físico no Zyphon | Nenhum log físico ligado ao SHA | Nenhum cold boot, instalação ou handoff de kernel executado no hardware | **NOT RUN** |

### H0.3 / H0.4 — ACPI/SMBIOS parser and UEFI range contract (historical pre-merge validation snapshot)

| Alegação | Referência | Evidência | Estado / limite |
|---|---|---|---|
| H0.3 valida RSDP/SDT/RSDT/XSDT e SMBIOS 2.x/3.x | Branch `integration/ba-backbone-firmware-tables-h0.3`; PR [#44](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/44) | `ba_backbone/src/firmware_tables.rs`; parser puro, bounded, sem alocação/unsafe e sobre slices fornecidos | **PASS — testado por fixtures**; não lê firmware físico |
| H0.3 respeita SMBIOS 2.1 e versões posteriores | Mesmo HEAD; walker SMBIOS | SMBIOS pre-2.2 (2.0/2.1) exige contagem e tamanho exato sem Type 127; SMBIOS 2.2+ exige Type 127, aceita comprimento variável e reporta bytes restantes no buffer limitado | **PASS — 94 testes da crate no SHA exato** |
| H0.4 cobre por inteiro o prefixo da entry point em uma região de memória autorizada | `ba_backbone/src/firmware_memory.rs`, `platform_discovery.rs`, `hardware_discovery.rs` | UEFI Memory Map capturado uma vez; ACPI e SMBIOS usam allowlists diferentes; sem juntar descritores adjacentes; limite de 1.024 descritores | **PASS — contrato de cobertura somente**; não é mapping/dereference |
| H0.4 representa o limite físico 2^64 e rejeita overflow | `FirmwareRangeCoverage.descriptor_end_exclusive: u128` | Teste específico de intervalo válido terminando exatamente em 2^64; intervalos acima do espaço são rejeitados | **PASS — software** |
| GUIDs UEFI padrão duplicados não selecionam ponteiro por ordem de enumeração | `summarize_firmware_config_table_ranges` | GUID duplicado resulta em todos candidatos rejeitados; teste comprova que validador não é chamado para duplicatas | **PASS — fail closed** |
| CI do conjunto H0.3/H0.4 conclui software/VM no SHA exato | Code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81` | UEFI [`47721549658`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549658): 94 testes, fmt, Clippy default/QEMU, UEFI PE/COFF e QEMU/OVMF; BA Core [`47721549654`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549654); K.BA [`47721549793`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549793); Bridge [`47721549639`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549639); RAPL [`47721549666`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549666); License [`47721549705`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549705) | **PASS 6/6 workflows**; Draft PR #44 não integrada à main |
| O BACKBONE lê, mapeia e valida payloads físicos ACPI/SMBIOS | Nenhuma implementação de mapping/read nesta PR | H0.4 só valida prefixo de entry point; parsers H0.3 recebem slices do chamador | **NOT IMPLEMENTED**; não afirmar acesso físico ou checksum de tabelas vivas |
| MADT/SRAT/SLIT/MCFG fornecem topologia operacional reconciliada | Parsers H0.5 existem, mas não há leitura live nem reconciliação validada com CPUID/SMBIOS/PCIe | H0.5 processa slices fornecidos; H0.6 é um scanner separado de PCI Configuration read-only | **NOT IMPLEMENTED** como topologia operacional completa |
| Revisão técnica independente da PR #44 foi aprovada | Nenhuma review submission/inline thread registrada | PR permanece Draft e sem parecer independente | **PENDING** |

**Limite geral:** H0.3/H0.4 passam validação de software/VM no SHA declarado. Isso não significa PR integrada, leitura física, instalação ou boot físico no Zyphon. A PR #44 permanece Draft até revisão independente e decisão de integração.


## BA BACKBONE — H0.3/H0.4 pós-merge (2026-12-07)

| Alegação | Referência | Evidência | Estado / limite |
|---|---|---|---|
| H0.3 está integrado à main | PR [#44](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/44), merge `db43b999bdbfcfe008428cc8949694cfc10d3010`; code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81` | `firmware_tables.rs`; parsers ACPI RSDP/SDT/RSDT/XSDT e SMBIOS 2.x/3.x sobre slices | **INTEGRATED; PASS no escopo de fixtures**; não lê payload físico |
| H0.4 está integrado à main | Mesmo merge; `firmware_memory.rs` e integração com Hardware Discovery | Validação do prefixo da entry point contra snapshot UEFI Memory Map, allowlists separadas, cobertura em um descritor, limites e duplicatas fail-closed | **INTEGRATED; PASS como contrato de range coverage**; não cria mapping nem dereference |
| CI exata do incremento H0.3/H0.4 | Code/test SHA `e24a7523...`; PR/documentation HEAD `888c1a469caa5274d41e29b132889995edc77559`; merge SHA `db43b999...` | PR code/test: UEFI [47721549658](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549658), Core [47721549654](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549654), K.BA [47721549793](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549793), Bridge [47721549639](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549639), RAPL [47721549666](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549666), License [47721549705](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549705); os seis workflows também passaram no HEAD documental e no push pós-merge | **PASS 6/6** em cada snapshot verificado; CI comprova somente os jobs executados |
| Revisão independente do diff #44 | Histórico de PR #44 e autorização explícita do mantenedor | Não houve review submission independente | **WAIVED BY OWNER**; não apresentar como parecer independente |
| Leitura real de ACPI/SMBIOS, topologia completa ou soberania do BACKBONE | Não há provider físico ou recibo de Zyphon cold boot | H0.3/H0.5 operam sobre slices; H0.4 valida intervalos; H0.4.1 é contrato-only; H0.6 lê PCI config de forma limitada | **NOT IMPLEMENTED / NOT RUN** |

**Conclusão vinculada ao SHA:** o fork integra a base de descoberta UEFI H0.1–H0.4. Isso não prova acesso físico a payloads ACPI/SMBIOS, topologia CPU/APIC/NUMA/PCIe, instalação, `ExitBootServices()`, kernel handoff, supervisor, IOMMU/DMA isolation ou ambiente Native. O BACKBONE permanece uma arquitetura parcialmente implementada, ainda sem autoridade soberana ou nativa demonstrada.


## BA BACKBONE — H0.5 e H0.4.1 integrados (2026-12-07)

| Alegação | Referência exata | Evidência | Estado / limite |
|---|---|---|---|
| PR #45 integrou H0.5 e o mapa arquitetural mestre | PR [#45](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/45); merge `b0b76d1debc626bea00e65b0ca85bf81cca3b9e4`; code/test HEAD `0f531e4106beba1da701a5c7b9345b8228c2f689` | Seis workflows de PR PASS; UEFI 123/123 testes, fmt, Clippy, PE/COFF e QEMU/OVMF; Core, K.BA, Bridge, RAPL e License PASS | **INTEGRATED; PASS software/VM**; sem validação física de payloads firmware ou Zyphon cold boot |
| H0.5 valida tabelas de topologia ACPI | `ba_backbone/src/acpi_topology.rs` | Parsers bounded MADT/SRAT/SLIT/MCFG sobre slices fornecidos; testes de registros válidos/desconhecidos, truncamento, reserved fields, overflow, ECAM windows e limites | **INTEGRATED; parser-only**; não lê tabelas vivas, não faz APIC programming, MMIO ou PCI config access |
| Revisão independente da PR #45 | PR #45 e decisão explícita do proprietário | Nenhuma review submission ou inline thread registrada; a revisão foi dispensada pelo mantenedor | **WAIVED BY OWNER**; não apresentar como aprovação independente |
| H0.4.1 mapping-contract | PR [#46](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio), squash merge `8178803af1c7872b020d1556a83134907e185805`; code/test SHA `2b2d370866a3c57c06135d45f658ef4c137486d7`; `physical_memory.rs` | Requests não falsificáveis e page-aligned, revisão do snapshot, provider read-only unsafe trait, lease RAII; 138/138 testes UEFI; rustfmt, Clippy default/QEMU, build PE/COFF e QEMU/OVMF; seis workflows de PR + seis pós-merge | **INTEGRATED / PASS 6+6**; não implementa mapper físico |
| Payloads ACPI/SMBIOS lidos fisicamente, PCIe BAR/MMIO/driver control, installer/Bootstrap/Supervisor/Native | Nenhum provider físico, BAR sizing, driver adapter ou recibo de Zyphon cold boot | H0.5 continua slice-parser; H0.4.1 é contract-only; H0.6 é PCI config read-only por root bridge | **NOT IMPLEMENTED / NOT RUN** |

**Regra de promoção:** a camada H0.4.1 está integrada após CI no SHA de código e CI pós-merge na main. O backend físico só poderá ser declarado após implementação de provider com ownership de memória, validação real do map generation e testes de lifecycle/handoff; a interface por si só não comprova mapeamento.


## BA BACKBONE — H0.6 PCI Configuration Discovery integrado (2026-12-07)

| Alegação | Referência exata | Evidência | Estado / limite |
|---|---|---|---|
| PR #47 integrou H0.6 | PR [#47](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/47); squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`; code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974` | UEFI workflow [47743442486](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743442486): 160/160 testes, rustfmt, Clippy default/QEMU, locked metadata, release UEFI, PE/COFF, QEMU/OVMF; License [47743442425](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743442425) PASS; pós-merge UEFI [47743791744](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791744) e License [47743791702](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791702) PASS | **INTEGRATED / SOFTWARE-VALIDATED**; não comprova cold boot físico |
| Resource descriptors por root bridge | `pci_discovery.rs` e adapter UEFI `hardware_discovery.rs` | QWORD resource list parser: 32 descriptors, 8 bus windows/root; End Tag e validação de tipo/len/range/overlap | **INTEGRATED / BOUNDED**; resource types memory/I/O são ignorados para enumeração, somente Bus Number ranges são retidos |
| PCI configuration inventory | `scan_pci_root_bridge`, `PciConfigAccess`, `RawPciRootBridgeIo` | Até 8 root bridges, 512 funções/root, 32.768 reads/root; offsets DWORD `0x00`, `0x08`, `0x0C`, `0x18`; 160 testes incluem multifunction gating, limites e fail-closed | **INTEGRATED / READ-ONLY**; sem writes, BAR, MMIO, port I/O, DMA, interrupts ou driver binding |
| Smoke exercita H0.6 em firmware virtual | Script `scripts/ba_backbone_qemu_smoke.sh`; run [47743442486](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743442486) | O smoke exige `BA_BACKBONE_PCI_ROOT_BRIDGE_OK`, emitido após config read bem-sucedido por root bridge | **PASS / QEMU-OVMF**; não é validação física no Zyphon |
| Identidade/compatibilidade PCI global | PR #47 e limites registrados no diff | BDF é root/segment/snapshot scoped; não há dedupe global entre root bridges/boots nem inferência de driver safety | **PARTIAL / NOT IMPLEMENTED** |
| BAR/MMIO/DMA/interrupts/driver binding e hardware físico | Nenhum scanner/adapter dessas operações ou recibo físico | H0.6 apenas reads de config listados; nenhuma escrita ou operação de função | **NOT IMPLEMENTED / NOT RUN** |

**Regra de promoção:** H0.6 pode ser chamada de descoberta read-only parcial no UEFI/OVMF. Não promover para enumeração PCIe completa, compatibilidade de driver, controle de dispositivo ou suporte físico até novos contratos, implementação e evidência própria.
