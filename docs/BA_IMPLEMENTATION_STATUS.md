# BA — Estado de Implementação e Evidências

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Fonte única do estado atual do repositório.** Outros documentos podem definir contratos técnicos ou registrar evidências históricas, mas não devem publicar uma baseline concorrente.

**Baseline funcional histórica auditada antes da PR #32:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`. A PR #39 acrescentou o incremento funcional de continuidade documentado abaixo; seu merge commit é `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6`.  
**Snapshot de verificação Stage 0:** `161309009e5f8eadf59c457859d83933ec80b75a` (merge da PR #32, 2026-12-03). A atualização alterou documentação, workflows e a ferramenta de status, sem alterar crates Rust ou manifestos Cargo.  
**Último incremento funcional do BACKBONE integrado:** PR #44, merge commit `db43b999bdbfcfe008428cc8949694cfc10d3010`; PR #43 (`e55407fd2b1ef33acc8aa05285784c9a783667d3`) integrou antes a fundação UEFI, Hosted inventory H0.1 e Platform Discovery H0.2. A PR #44 integrou H0.3/H0.4; a PR #42 (`3f1b129a90e81ad4c0426c22c6325e4ebe294056`) permanece o marco do ciclo adaptativo/feedback e PR #39 o marco anterior de continuidade. **Integrações documentais anteriores:** PR #37 (`2959bc0`) e PR #38 (`57cf047`). **HEAD corrente de `main`:** dinâmico; obter no checkout com `git rev-parse HEAD` ou `python3 scripts/generate_ba_status_header.py`. A baseline histórica `b9842715` permanece a referência da auditoria Stage 0; não representa todos os incrementos posteriores. O Gate 2 permanece `INCONCLUSIVE`; a Etapa 1 continua bloqueada.  
**Cabeçalho dinâmico:** executar `python3 scripts/generate_ba_status_header.py` no checkout para produzir branch, HEAD, estado do worktree e contagens lexicais de atributos de teste Rust em código, excluindo comentários e strings.  
**Matriz promessa↔código:** [BA_PROMISE_VS_CODE.md](BA_PROMISE_VS_CODE.md).  
**Alegações vinculadas a SHA:** [BA_CLAIMS_LEDGER.md](BA_CLAIMS_LEDGER.md).  
**Roadmap:** [BA_ROADMAP.md](BA_ROADMAP.md).

## Regras de evidência

1. Uma branch ou PR aberta não é código integrado.
2. Um símbolo, contrato, documento ou simulador não demonstra sozinho uma capacidade operacional.
3. Contagem de atributos `#[test]` é estática e lexical; somente logs de execução vinculados ao SHA comprovam testes executados.
4. CI não substitui validação física no host-alvo.
5. `Measured` e `Estimated` permanecem estados distintos.
6. Observe, estime, planeje, experimente e promova são operações separadas.
7. Não inferir campos `null`, identidade, clock domain, proveniência ou capacidade que não esteja registrada.
8. Não atribuir ao HEAD atual uma validação executada em SHA anterior.

## Estado da baseline

- Repositório: `kaio2571/BA-Brain-Artificial-by-Kaio`.
- Branch de referência: `main`.
- Baseline funcional auditada: `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`.
- Snapshot de documentação/workflows verificado: `161309009e5f8eadf59c457859d83933ec80b75a`.
- Último incremento funcional após a baseline histórica Stage 0: PR #43 (`e55407fd2b1ef33acc8aa05285784c9a783667d3`), que integrou o BACKBONE UEFI Foundation, Linux Hosted inventory H0.1 e Platform Discovery H0.2. A PR #43 passou 7/7 workflows de PR e 14/14 check-runs no HEAD exato `e6b166fb29b3ec7457d3b09cadee5d9a59932e3f`; revisão independente dispensada pelo mantenedor, sem parecer independente. PR #42 (`3f1b129a90e81ad4c0426c22c6325e4ebe294056`) continua sendo a integração do ciclo adaptativo v1. O HEAD atual é dinâmico e deve ser lido do Git.
- Árvore da baseline funcional: 150 arquivos; 66 arquivos Rust; 9 arquivos Python; 6 scripts shell; 51 documentos em `docs/`.
- `AGENTS.md`: não encontrado na árvore da baseline; os contratos IA Roadmap foram aplicados externamente e estão registrados nesta reconciliação.
- Cargo na `main` antes do port BACKBONE: três crates independentes com manifestos locais; ainda não há workspace raiz. Esta branch acrescenta `ba_backbone/` como pacote independente, com `Cargo.lock` próprio e Rust 1.91, sem alterar o MSRV Rust 1.75 do BA Core/K.BA.
- Aplicação desktop PySide6, ACCA/NAPA, RAG/NeSA, NeuralModel Hub, Neural Elastic Execution, NeuralPlugin, NeuralInjector, NeuralMap e Swarm: **não implementados** nesse snapshot. NeuralDNA/NeuralStem/BACKBONE e sono computacional são `SpecificationOnly`. O Adaptive Resource Manager existe somente como primitivas consultivas limitadas, não como gerenciador geral. Ver matriz para classificação e limites por componente.

## Funcionalidades integradas no código

### Substrato BA Core e observação ambiental

- BA Core contém topologia, signal ecology, homeostase, alostase, ciclo adaptativo integrado, evidência temporal, pesquisa de metabolismo e providers Linux.
- Providers identificados: procfs, hwmon e processo/cgroup v2. A disponibilidade de uma fonte depende do host e do escopo permitido.
- EnvironmentalSeries mantém histórico bounded, preserva relógios/epochs e só calcula tendências dentro do mesmo domínio temporal.
- O feedback de recursos é consultivo. Não concede autoridade para alterar cgroups, sysfs, clocks, GPU, energia ou políticas do host.
- Testes representativos: `persistent_local_signal_drives_slow_allostasis_and_local_phenotype`; `provider_is_query_only_and_declares_supported_scopes`; `reports_process_rss_separately_from_cgroup_current`; `never_combines_provider_clock_epochs`.

### K.BA e continuidade operacional

- K.BA fornece runtime Rust, planejamento, guardian/policy, Execution Ledger, Decision Journal, admission governada e histórico de lifecycle de leases.
- O grant durável precede a invocação do executor. Falha ao gravar grant precisa manter zero chamadas ao executor.
- A reconciliação de Archive/Journal é read-only. Leases sem transição terminal após restart são interrompidos; não há reidratação de handles nem replay.
- O Python `kba_bridge` oferece cliente local, memória operacional e consulta read-only do relatório de leases interrompidas. Não é uma aplicação desktop, RAG ou adapter Ollama.
- Testes representativos: `governed_runtime_fails_closed_when_durable_lease_grant_cannot_be_recorded`; `unfinished_lease_is_marked_interrupted_and_never_reactivated_after_restart`; `reports_journal_commit_without_snapshot`; `test_client_ledger_queries_and_explicit_path_configuration`.

### Persistência desenvolvimental

- P1 Archive, P2 Bridge tipado e P3 restore read-only foram integrados pelas PRs #16, #17 e #18.
- O restore atual valida referências, identidade, schema, sequência, digest e proveniência; reconstrói somente os domínios efetivamente serializados. A PR #39 adiciona referência opcional à EnvironmentalSeries v1 em manifesto do organismo v2; manifestos v1 continuam restauráveis e a série é retornada detached/read-only.
- O restore continua detached/read-only. Não ativa estado, não promove candidato, não cria hereditariedade nem realiza rewiring.
- NeuralDNA e NeuralStem permanecem referências independentes `SpecificationOnly`; genoma executável e hereditariedade funcional não foram demonstrados. O BA BACKBONE possui arquitetura H/S/N especificada; a fundação UEFI, o Hosted inventory H0.1 e o Platform Discovery H0.2 estão integrados pela PR #43; H0.3 (parsers puros ACPI/SMBIOS) e H0.4 (contrato de cobertura dos endereços de entry point pelo UEFI Memory Map) foram integrados pela PR #44 no merge `db43b999bdbfcfe008428cc8949694cfc10d3010`. A leitura física e o mapeamento/lifecycle continuam pendentes.
- Teste representativo: `restore_round_trip_rebuilds_validated_domains_without_mutating_active_candidate`.

### Entregas recentes integradas

| PR | Entrega | Estado no SHA auditado | Limite explícito |
|---|---|---|---|
| #25 | Crash injection Archive/Journal | Integrada; teste de aborto de subprocesso antes do COMMIT | Não é power-loss, falha física de disco ou cobertura de todos os pontos de crash |
| #26 | Checkpoint e persistência EnvironmentalSeries | Integrada; restore e idempotência testados | Vinculação ao manifesto e restore detached foram acrescentados depois pela PR #39; não há integração com controlador |
| #27 | Lease admission durável | Integrada; grant persistido antes do executor; falha fechada testada | Handles/reservas permanecem process-local; falha ao registrar release pós-efeito exige reconciliação |
| #28 | DevelopmentProgram v0.1 | Integrada; DAG, pior região, revisão explícita e rollback testados | Não implementa genoma, hereditariedade, diferenciação ou promoção automática |
| #29 | Probe sequencial EnvironmentalSeries no Zyphon | Código e runner integrados | Código presente não significa probe físico executado |
| #30 | Sincronização documental anterior | Integrada | Sua documentação foi novamente superada pelo merge #31 e requer este baseline |
| #31 | Runner gate-safe | Integrada | CI de sintaxe/safety não é execução física |

## Conciliação das PRs e branches históricas — 2026-12-06

- **PR #1 — proveniência do fork:** encerrada sem merge em 2026-12-06, após a integração da PR #33. O conteúdo útil (origem `K410Sh4/BA-Brain-Artificial-by-Kaio`, commit inicial `a48c38292626304a2587ad3a1e07b7cf6b2a398c` e preservação dos avisos) foi incorporado ao README pela PR #33.
- **PR #22 — sincronização documental P3/ambiente/Ledger:** encerrada sem merge em 2026-12-06 como supersedida pela PR #33. Sua branch estava 8 commits à frente e 12 atrás do snapshot `1613090`, partia da baseline `6bdba28` e alterava somente três documentos. O patch integral não deve ser reaplicado: os fatos úteis já estão refletidos nos documentos canônicos e a aplicação completa reintroduziria estados documentais anteriores.
- **PR #33 — proveniência e Stage 0:** merged em `main`; HEAD da PR `85e3dafaf8652c3f045b9a3f88087ebedcb33625`, merge commit `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7`. Alterou somente `README.md`, `docs/BA_IMPLEMENTATION_STATUS.md`, `docs/BA_CLAIMS_LEDGER.md` e `docs/BA_ROADMAP.md`; não alterou crates Rust nem manifestos Cargo. Os cinco workflows pré-merge passaram no HEAD da PR.
- **PR #8:** encerrada sem merge; a evolução posterior do mesmo recurso foi integrada pela PR #9. Não há código pendente a resgatar desse primeiro HEAD.
- As PRs de implementação #2–#21 (exceto a #8 supersedida) e #23–#32 estão merged. As PRs #1 e #22 foram fechadas sem merge; a PR #33 foi integrada em `f9cd128`.
- **PRs #34 e #35:** encerradas sem merge como supersedidas, com seus HEADs preservados como pais do commit de consolidação `b8e1dd72a0700ef5715f8d0c27e5f1c8829d4d8c`.
- **PR #36 — consolidação documental e hardening:** merged em `main` em 2026-12-06; HEAD da PR `7620fdc75ee8be44dc1d0622eae47175dddd4330`, merge commit `404096ed483aa7e074d4507241b1c5162622e2dc`. O merge incorporou 14 caminhos sem sobreposição entre os conjuntos originais. A integração foi autorizada pelo mantenedor mesmo com Gate 2 `INCONCLUSIVE`; essa exceção operacional não é uma aprovação independente, não muda o veredicto do Gate 2 e não libera a Etapa 1. A CI pré-merge passou 5/5 no HEAD exato da PR. Os resultados pós-merge estão registrados no Claims Ledger.
- A triagem de branches confirmou que a existência de refs divergentes não significa código pendente. Os arquivos centrais das branches `feat/ba-45-persistent-lease-admission` (`kba/src/runtime.rs`, `kba/tests/governed_middleware.rs`), `feat/ba-45-crash-injection-archive-journal` (`kba/src/execution_ledger.rs`), `feat/ba-45-development-program-v0.1` (`ba_core/src/development_program.rs`), `feat/ba-45-environmental-series-persistence` (`ba-kba-bridge/src/environmental_archive.rs`, `ba_core/src/environmental_series.rs`), `feat/ba-45-environmental-series-zyphon` (`ba-kba-bridge/examples/environmental_series_capture_probe.rs`) e `fix/continuity-35-banner-printf` (`scripts/ba_continuity_35_validation.sh`) têm blobs idênticos aos da `main`. `phase/execution-ledger-v0.1`, `phase/gate-c-runner-v0.1`, `integration/ba-kba-resource-bridge-v0.1`, `integration/kba-runtime-foundation-v0.5` e `feat/kba-execution-ledger-host-api-v0.2` estão totalmente atrás da `main`. Não reimportar commits desses branches sem diff semântico novo.

### Incremento de continuidade — PR #39

A PR #39 foi merged em `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` (HEAD da PR `6203cca387dfb950c91956f4e475f281f6b1cfca`).

- **Lease restart reconciliation:** `LeaseLifecycleJournal::reconcile_after_restart` grava `LeaseInterrupted` no Decision Journal para cada lease sem transição terminal. Se o processo cair durante a reconciliação, a próxima inicialização retoma apenas os registros ainda ativos. O RuntimeHost executa a operação ao abrir o Ledger e expõe o relatório via `health` e `ledger_startup_lease_recovery`; o cliente Python tem método read-only correspondente.
- **Organism manifest v2:** `persist_organism_state_with_environment` associa uma referência exata a um snapshot EnvironmentalSeries v1 do mesmo organismo, depois de validar/restaurar o snapshot antes da escrita. Apenas o manifesto sobe para schema v2; identidade, memória, Connectome e fenótipos continuam schema v1. Restore v1 permanece compatível; restore v2 revalida envelope, identidade, referência/digest e retorna a série desacoplada.
- **Segurança preservada:** nenhuma reserva ou handle de lease é reconstituído; nenhuma execução é repetida; restore não ativa o estado, promove fenótipo, altera hereditariedade, controla hardware ou aciona o ciclo adaptativo.
- **Limites:** `environment_state`, `body_topology`, `metabolic_state` e `temporal_evidence` permanecem null/ausentes quando não há DTOs próprios. A série persistida não alimenta controlador; adapter Ollama e ciclo e2e continuam ausentes.

## CI — Stage 0 no snapshot `161309009e5f8eadf59c457859d83933ec80b75a`

Os cinco workflows abaixo concluíram `completed / success` no mesmo commit exato:

- **K.BA Runtime:** PASS — [run 47130055901](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130055901). Jobs Python client/cognitive memory, Rust 1.75 e Rust stable passaram; o contador lexical preservou os mínimos.
- **BA Core:** PASS — [run 47130053624](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053624). Rust stable e Rust 1.75, fmt, Clippy e testes passaram.
- **BA Core ↔ K.BA Resource Bridge:** PASS — [run 47130053584](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053584). Incluiu testes das três crates, safety contracts e `--help` do probe. O próprio job informa que o probe foi exercitado **sem coleta do host**.
- **BA RAPL Collector Tests:** PASS — [run 47130053717](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053717). Testes unitários dos coletores Python passaram.
- **License Policy:** PASS — [run 47130053813](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47130053813).

**Gate 1 / CI Stage 0:** PASS no SHA `161309009e5f8eadf59c457859d83933ec80b75a`.

**Gate 2 / auditoria documental independente:** houve um `FAIL` histórico no commit `da386e3280e7764750df4f344e334535e7260a34` (1 major e 2 minor). O commit `161309009e5f8eadf59c457859d83933ec80b75a` contém as correções documentais. Não há revisão independente registrada para o snapshot corrigido `1613090`, para `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7`, para o merge funcional #36 `404096ed` nem para o merge #39 `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6`. Os merges excepcionais anteriores não substituem parecer independente. Portanto, o Gate 2 permanece **INCONCLUSIVE**, não PASS; a Etapa 1 continua bloqueada.

**Gate 3 — overhead e RSS:** NOT RUN.  
**Gate 4 — validação física no Zyphon:** NOT RUN para a captura sequencial EnvironmentalSeries no snapshot `1613090` e no HEAD documental atual `f9cd128`. A CI não coleta sensores nem executa o probe físico.


## CI pós-merge histórica — HEAD `f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7` (PR #33)

Os cinco workflows de `push` concluíram `completed / success` no merge commit da PR #33:

- **K.BA Runtime:** PASS — [run 47685696433](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696433).
- **BA Core:** PASS — [run 47685696498](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696498).
- **BA Core ↔ K.BA Resource Bridge:** PASS — [run 47685696437](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696437).
- **BA RAPL Collector Tests:** PASS — [run 47685696488](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696488).
- **License Policy:** PASS — [run 47685696365](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47685696365).

**Gate 1 / CI da `main` atual:** PASS para os cinco workflows acima. Isso comprova apenas os jobs executados no SHA indicado; não fecha Gate 2, Gate 3 ou Gate 4.

## CI pós-merge — merge commit funcional da PR #36 `404096ed483aa7e074d4507241b1c5162622e2dc`

A PR #36 foi integrada em 2026-12-06. O HEAD da PR foi `7620fdc75ee8be44dc1d0622ae47175dddd4330`, com 5/5 workflows de pré-merge aprovados. Os cinco workflows de `push` também concluíram `completed / success` no merge commit atual:

- **K.BA Runtime:** PASS — [run 47694722988](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722988).
- **BA Core:** PASS — [run 47694722917](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722917).
- **BA Core ↔ K.BA Resource Bridge:** PASS — [run 47694722979](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722979).
- **BA RAPL Collector Tests:** PASS — [run 47694722951](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722951).
- **License Policy:** PASS — [run 47694722929](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47694722929).

**Gate 1 / CI pós-merge:** PASS no SHA `404096ed483aa7e074d4507241b1c5162622e2dc` para os cinco workflows listados. A CI não constitui aprovação do Gate 2 nem validação física.

**Gate 2:** permanece **INCONCLUSIVE**. O merge foi uma exceção autorizada pelo mantenedor sem veredicto independente registrado; não liberar a Etapa 1 com base nesse merge.

**Gate 3 — overhead e RSS:** NOT RUN.  
**Gate 4 — captura física no Zyphon:** NOT RUN; o workflow Bridge não coleta sensores.

## Sincronização documental — PR #37, merge commit `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614`

A PR #37 atualizou README, estado de implementação, Claims Ledger e Roadmap após a integração da PR #36. Seu HEAD foi `3fb69fc48ef03471be1d692515315cf111e9af62`, com 5/5 workflows pré-merge aprovados. A CI pós-merge também concluiu 5/5 workflows no merge commit `2959bc0bbb08f5c3c934ec7beafd9cf0c7065614`. A atualização é documental e não altera o estado dos gates.

## Evidência física e Gate 4

- Existe registro histórico de continuidade validada no Zyphon no SHA `392b425307ce0591e53f4d6d63792597405ebec6`. Esse resultado pertence exclusivamente àquele SHA.
- A captura sequencial EnvironmentalSeries, persistência ambiental e restore read-only pelo probe atual: **NOT RUN** no snapshot de verificação `161309009e5f8eadf59c457859d83933ec80b75a`. O workflow Bridge executou apenas `--help`, explicitamente sem coleta do host.
- O caminho real Ollama → Python client → runtime governado ainda não está integrado.
- O ensaio físico de 200 chamadas, p99 de overhead e 1.000 chamadas para RSS drift: **NOT RUN**.
- Nenhuma alegação de conclusão percentual global é emitida por este documento.

## Lacunas para o objetivo end-to-end advisory

1. Workspace Cargo e `Cargo.lock` versionado.
2. DTOs próprios para os campos ambientais ainda ausentes (topologia corporal, estado ambiental consolidado, metabolismo e evidência temporal); a referência opcional v2 à EnvironmentalSeries não preenche esses campos.
3. Fault injection para crash durante reconciliação de múltiplas leases, falha de append terminal pós-efeito e corrupção/ausência de referências na restauração v1/v2.
4. Caminho e2e de observação → feedback Allostasis consultivo → admission → lease durável → Python client → adapter Ollama → Ledger/Journal → reconcile.
5. Timeout, deadline e cancelamento cooperativo do adapter Ollama.
6. Correlação integral entre intents do Execution Ledger e lifecycle de leases após falhas de efeito externo; manter fail-closed e sem replay automático.
7. Relatório de overhead governado vs não governado e deriva de RSS.
8. Validação física pelo operador no Zyphon com log completo no SHA fixado.

## Fora do escopo desta entrega

- Genoma executável, hereditariedade e diferenciação funcional de NeuralDNA ou NeuralStem.
- Swarm ou execução distribuída.
- Computação durante suspensão do host ou arquitetura de sono computacional.
- Executor que escreva em cgroups, sysfs, clocks, GPU, firmware, power controls ou qualquer política global do host.
- Promoção autônoma de fenótipo ou rewiring estrutural.

## Sequência de gates

| Etapa | Entrega | Condição de saída |
|---|---|---|
| 0 — Truth baseline | Matriz, claims ledger, fonte única, arquivos históricos arquivados e cabeçalho Git-gerado | CI verde no SHA exato; auditoria documental sem defeitos acima de minor |
| 1 — Build reproduzível | Workspace, lockfile, cargo-deny e refatorações puras | Rust 1.75/stable, Python 3.11, testes e licença verdes; contagens não diminuem |
| 2 — Continuidade | Referência Ambiental v2 no manifesto, restore v1/v2 e interrupção durável de leases | CI e testes v1/v2/restart passam; fault injection de falha durante reconciliação e efeito externo segue pendente; sem replay |
| 3 — Slice end-to-end | Loop advisory/shadow com fake executor e adapter Ollama de probe | CI e fault injection passam; overhead/RSS medidos |
| 4 — Zyphon | Probe humano com comandos e sinais esperados | NOT RUN até o operador fornecer logs do SHA exato |

Não iniciar a etapa seguinte se a condição de saída da etapa atual falhar.

 
## Durable Feedback Ledger v0.1 — incorporado pela PR #42

**Estado:** incorporado à `main` pela PR #42 (merge `3f1b129a90e81ad4c0426c22c6325e4ebe294056`); a antiga PR #41 foi encerrada como supersedida. Proveniência upstream: especificação #135 (`3d82cbf4da6e367e73f4eb4a4b2b843e8fabf616`), implementação #137 (`35149c9caabffe8d98544bd0d60fd2fda6337648`) e regressão de replanejamento #126 (`eecffb2c5d8e86b86df7073838d4a172e51f46cf`).

- `KbaMemoryStore` acrescenta DB schema v2 mantendo o schema do snapshot cognitivo v1 e migração de DB v1→v2.
- A intenção de feedback é persistida antes da mutação do host; single-writer POSIX por namespace; no máximo uma operação pendente por namespace.
- O replay valida digest, versão de rede e fingerprints de capability/component. Inconsistência permanece pending e bloqueia replay.
- Snapshot, evento metadata-only e estado terminal são gravados na mesma transação SQLite.
- `KbaRuntimeClient` conserva `execution_ledger_path` e APIs read-only do Execution Ledger do fork; o port não substitui essa superfície.
- Testes adicionados cobrem falhas antes do dispatch, depois da mutação, após export, durante/depois do commit e replanejamento após restart.

**Evidência do fork:** a cadeia PR #41 foi consolidada pela PR #42. No HEAD exato `9fe86a782a4321fd3785503430e643038e6f8f89`, os workflows de crash/recovery, replanejamento, runtime e license passaram; a suíte Python de K.BA registrou 42 testes aprovados. A PR #42 foi integrada à main no squash `3f1b129a90e81ad4c0426c22c6325e4ebe294056`.

**Limites:** garantia local de intenção durável + dispatch at-least-once + aplicação idempotente + commit atômico, não exactly-once distribuído. `validation_ref` não autentica a qualidade da avaliação. SQLite não está criptografado em repouso. `flock` é POSIX. A regressão de replanejamento usa fixtures sintéticas e não demonstra benefício adaptativo ambiental real. Não inclui adapter Ollama, atuação no host ou promoção autônoma.

 
## Ciclo adaptativo v1 — integrado pela PR #42

**Branch:** `integration/ba-adaptive-cycle-v1`  
**Baseline da cadeia K.BA:** PR #41, HEAD `7dadbe39d407b9b3aea42bd950bd89b4d968f49c`  
**Estado:** integrada à `main` pela PR #42 no squash `3f1b129a90e81ad4c0426c22c6325e4ebe294056`. Os 16 checks aplicáveis passaram no HEAD da PR `9fe86a782a4321fd3785503430e643038e6f8f89`. A revisão independente foi dispensada excepcionalmente pelo mantenedor; não há parecer independente.

- A Phase 5.3 temporal/provider convergence já existente foi reutilizada; não foram criados outro relógio, Self-Model ou controlador.
- Phase 5.4: `AdaptiveCheckpoint` versionado, restauração transacional e testes de falha no save, encerramento abrupto de processo e concorrência.
- Phase 5.5: `AdaptiveRemediationDecisionEngine`, identidade cgroup read-only, telemetria e Shadow records; nenhum atuador foi adicionado.
- PR #74: probe vertical que encadeia evidência temporal, orçamento CPU/RAM, gate cgroup, Allostasis, Homeostasis, World, checkpoint e decisão Shadow.
- K.BA: ledger de feedback durável, recuperação após crash e replanejamento depois de restart, vindos da PR #41.

**Limite de integração:** o probe BA Core e a regressão K.BA são validados no mesmo pacote, mas ainda não existe um adapter que transforme uma decisão Shadow em feedback validado do K.BA. Elegibilidade Shadow não é sucesso de execução e não pode alimentar o ledger como se fosse resultado real.

**Validação:** workflow `.github/workflows/ba-adaptive-cycle.yml` executa Rust 1.75.0 e stable, Clippy, todos os testes, o probe vertical e checkpoint capture/verify em processos separados. Os workflows K.BA executam crash recovery e feedback → SQLite → restart → replanning. Só os resultados no mesmo HEAD final contam como aceitação.

**Não provado:** benefício causal em workload real, atuação física, Guardian/leases/rollback, power-loss durability, overhead sustentado ou prontidão comercial.


## Exact-HEAD software validation — Adaptive Cycle v1 (merged)

The implementation in [PR #42](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/42) was merged into `main` as squash commit `3f1b129a90e81ad4c0426c22c6325e4ebe294056`. All 16 applicable checks passed on exact PR HEAD `9fe86a782a4321fd3785503430e643038e6f8f89`, including BA Core Rust 1.75/stable, adaptive/checkpoint probes, K.BA crash recovery (42 Python tests), restart re-planning, Bridge, RAPL collector tests and GPL policy.

Detailed workflow/run provenance and limits: [BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md](BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md).

**State:** MERGED. The maintainer expressly waived independent review for PR #42; this is not independent technical approval. Physical validation of the consolidated code on Zyphon, causal workload benefit and runtime overhead campaigns remain NOT RUN. Software CI does not establish market readiness or authorize host actuation.


## BA BACKBONE — fundação H0.1–H0.4 integrada; próximos gates pendentes (reconciliação pós-merge, 2026-12-07)

**Estado integrado:** PR #43 merged em `main` no commit `e55407fd2b1ef33acc8aa05285784c9a783667d3`, a partir do HEAD `e6b166fb29b3ec7457d3b09cadee5d9a59932e3f`; base `3f1b129a90e81ad4c0426c22c6325e4ebe294056`. PR #43 integrou a fundação UEFI, BA Setup, Hosted inventory H0.1 e Platform Discovery H0.2. A revisão independente foi dispensada pelo mantenedor à época; não houve parecer independente.

- `ba_backbone/`: crate isolado `no_std`, target `x86_64-unknown-uefi`, Rust 1.91. BA Setup e descoberta UEFI read-only, Block I/O, Device Path e probing GPT read-only opt-in.
- `ba_core::linux_hardware_inventory`: inventário Linux PCI/USB Hosted H0.1 read-only, independente da telemetria.
- H0.2: CPUID do logical processor corrente e presença dos GUIDs ACPI/SMBIOS na UEFI Configuration Table; não valida os payloads.
- **PR #44 — merged:** H0.3/H0.4 integrados na `main` pelo squash `db43b999bdbfcfe008428cc8949694cfc10d3010`; code/test HEAD `e24a7523e6251b8d33f21e630e5593b6dd0eeb81`, base `e55407fd2b1ef33acc8aa05285784c9a783667d3`.
- H0.3: parsers puros/bounded para ACPI RSDP/SDT/RSDT/XSDT e SMBIOS 2.x/3.x sobre slices fornecidos, incluindo SMBIOS pre-2.2 (2.0/2.1) e Type 127 a partir de 2.2.
- H0.4: contrato de cobertura de intervalo físico contra o snapshot UEFI Memory Map, allowlists próprias para ACPI/SMBIOS, aritmética `u128` para o endpoint exclusivo 2^64, limite de 1.024 descritores, proibição de juntar descritores adjacentes e rejeição fail-closed de GUIDs duplicados.
- **Validação exata — PASS:** UEFI [run `47721549658`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549658): 94/94 testes, fmt, Clippy padrão/QEMU, build UEFI, PE/COFF e boot QEMU/OVMF. BA Core [`47721549654`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549654), K.BA Runtime [`47721549793`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549793), Bridge [`47721549639`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549639), RAPL [`47721549666`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549666) e License Policy [`47721549705`](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47721549705) também concluíram em success: **6/6 workflows**.
- Essa evidência comprova software/VM, não mapeamento nem leitura dos payloads de firmware, instalação, `ExitBootServices()`, boot físico no Zyphon ou autoridade de plataforma.
- Revisão independente do diff H0.3/H0.4: **dispensada por autorização explícita do mantenedor**; não houve parecer independente. PR #44 está merged.

### Gate B — estado e lacunas

**Concluído em software na PR #44:** parser-only H0.3 e range-coverage H0.4.  
**Ainda não implementado:** mapping/lifecycle seguro e leitura física de ACPI/SMBIOS, checksums de payloads vivos, MADT/SRAT/SLIT/MCFG, topologia SMP/cache/NUMA/PCIe, installer, Bootstrap, Boot Manager, Recovery, kernel handoff e modos Sovereign/Native operacionais.

Consulte [BA_BACKBONE_INTEGRATION_AUDIT_2026-12-06.md](BA_BACKBONE_INTEGRATION_AUDIT_2026-12-06.md), [Claims Ledger](BA_CLAIMS_LEDGER.md) e [UEFI Foundation](BA_BACKBONE_UEFI_FOUNDATION.md).


### Reconciliação pós-merge da PR #44 — baseline atual do BACKBONE

- **Main:** `db43b999bdbfcfe008428cc8949694cfc10d3010`; base anterior `e55407fd2b1ef33acc8aa05285784c9a783667d3`.
- **PR:** [#44](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/44), squash merged; final PR/documentation HEAD `888c1a469caa5274d41e29b132889995edc77559`; code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81`.
- **H0.3 integrado:** parsers ACPI RSDP/SDT/RSDT/XSDT e SMBIOS 2.x/3.x operam sobre slices fornecidos pelo chamador, sem alocação, `unsafe` ou leitura de endereço físico.
- **H0.4 integrado:** valida cobertura dos prefixos mínimos das entry points ACPI/SMBIOS contra o mesmo snapshot UEFI Memory Map, com allowlists por finalidade, limites e falha fechada. É prova de cobertura de intervalo, não capacidade de dereferência.
- **CI pré-merge no code/test SHA:** 6/6 workflows PASS; UEFI 94/94 testes, fmt, Clippy, build PE/COFF e QEMU/OVMF; BA Core, K.BA Runtime, Bridge, RAPL e License Policy também PASS.
- **CI no HEAD documental da PR:** seis workflows PASS. **CI pós-merge no merge SHA:** seis workflows de push PASS.
- **Revisão:** a revisão independente foi dispensada por autorização explícita do mantenedor; não houve parecer independente.
- **Não implementado:** mapeamento/lifecycle e leitura física de payloads; parsers MADT/SRAT/SLIT/MCFG e topologia SMP/NUMA/PCIe; installer, Bootstrap, `ExitBootServices()`, Boot Manager, Recovery completo, kernel handoff, Platform Supervisor, hypervisor, IOMMU/DMA enforcement e ambiente Native.
- **Validação física no Zyphon:** NOT RUN para BACKBONE/UEFI cold boot, instalação e handoff. O QEMU/OVMF confirma apenas o escopo virtual executado.

**Próxima dependência técnica:** formalizar o contrato de leitura/mapeamento associado à propriedade e ao ciclo de vida das páginas, antes de qualquer dereferência; depois avançar os parsers de topologia com fixtures bounded e reconciliar suas informações sem atribuir autoridade física.
