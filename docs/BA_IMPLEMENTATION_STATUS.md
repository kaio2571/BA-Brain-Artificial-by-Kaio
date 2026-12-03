# BA — Estado de Implementação e Evidências

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Fonte única do estado atual do repositório.** Outros documentos podem definir contratos técnicos ou registrar evidências históricas, mas não devem publicar uma baseline concorrente.

**Snapshot funcional de referência:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` (HEAD de `main` imediatamente antes da PR #32, 2026-12-03). A PR #32 atualiza documentação, workflows e ferramenta de status, sem alterar código Rust, manifestos Cargo ou as capacidades funcionais descritas nesta baseline.  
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
- SHA auditado: `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`.
- Árvore do commit: 150 arquivos; 66 arquivos Rust; 9 arquivos Python; 6 scripts shell; 51 documentos em `docs/`.
- `AGENTS.md`: não encontrado na árvore desse SHA.
- Cargo: três crates independentes com manifestos locais; ainda não há workspace raiz nem `Cargo.lock`.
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
- O Python `kba_bridge` oferece cliente local e memória operacional. Não é uma aplicação desktop, RAG ou adapter Ollama.
- Testes representativos: `governed_runtime_fails_closed_when_durable_lease_grant_cannot_be_recorded`; `unfinished_lease_is_marked_interrupted_and_never_reactivated_after_restart`; `reports_journal_commit_without_snapshot`; `test_client_ledger_queries_and_explicit_path_configuration`.

### Persistência desenvolvimental

- P1 Archive, P2 Bridge tipado e P3 restore read-only foram integrados pelas PRs #16, #17 e #18.
- O restore atual valida referências, identidade, schema, sequência, digest e proveniência; reconstrói somente os domínios efetivamente serializados.
- O restore continua detached/read-only. Não ativa estado, não promove candidato, não cria hereditariedade nem realiza rewiring.
- NeuralDNA, NeuralStem e BACKBONE permanecem referências independentes com maturidade `SpecificationOnly`; genoma executável e hereditariedade funcional não foram demonstrados.
- Teste representativo: `restore_round_trip_rebuilds_validated_domains_without_mutating_active_candidate`.

### Entregas recentes integradas

| PR | Entrega | Estado no SHA auditado | Limite explícito |
|---|---|---|---|
| #25 | Crash injection Archive/Journal | Integrada; teste de aborto de subprocesso antes do COMMIT | Não é power-loss, falha física de disco ou cobertura de todos os pontos de crash |
| #26 | Checkpoint e persistência EnvironmentalSeries | Integrada; restore e idempotência testados | Snapshot ambiental não está anexado ao manifesto P2/P3 |
| #27 | Lease admission durável | Integrada; grant persistido antes do executor; falha fechada testada | Handles/reservas permanecem process-local; falha ao registrar release pós-efeito exige reconciliação |
| #28 | DevelopmentProgram v0.1 | Integrada; DAG, pior região, revisão explícita e rollback testados | Não implementa genoma, hereditariedade, diferenciação ou promoção automática |
| #29 | Probe sequencial EnvironmentalSeries no Zyphon | Código e runner integrados | Código presente não significa probe físico executado |
| #30 | Sincronização documental anterior | Integrada | Sua documentação foi novamente superada pelo merge #31 e requer este baseline |
| #31 | Runner gate-safe | Integrada | CI de sintaxe/safety não é execução física |

## CI no SHA auditado

- **License Policy:** PASS — run [47116829156](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47116829156).
- **BA Core ↔ K.BA Bridge / Rust 1.75:** PASS — run [47116829034](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47116829034). Incluiu fmt, Clippy, testes das três crates, ajuda do probe, sintaxe dos runners e safety contracts.
- **K.BA Runtime / Rust stable + 1.75 e Python 3.11:** NOT RUN nesse SHA; o workflow não foi disparado pelo conjunto de caminhos alterados do merge #31.
- **BA Core workflow isolado / Rust stable + 1.75:** NOT RUN nesse SHA; o Bridge run acima só executou BA Core no job Rust 1.75.
- **Gate 1 completo conforme a meta desta entrega:** ainda não aprovado até os workflows faltantes executarem no mesmo HEAD.
- **Auditoria independente Gate 2:** FAIL no HEAD `da386e3280e7764750df4f344e334535e7260a34` — 1 major (contradição README↔matriz) e 2 minor (links relativos e precisão da contagem). Correções documentais e do contador estão em branch de revisão; auditoria independente do HEAD corrigido ainda pendente.
- **Benchmark de overhead e RSS Gate 3:** NOT RUN.

A CI do PR ou de outro commit não substitui a execução no SHA desta seção. Os runs são repetidos no próximo commit de validação da Etapa 0.

## Evidência física e Gate 4

- Existe registro histórico de continuidade validada no Zyphon no SHA `392b425307ce0591e53f4d6d63792597405ebec6`. Esse resultado pertence exclusivamente àquele SHA.
- A captura sequencial EnvironmentalSeries, persistência ambiental e restore read-only pelo probe atual: **NOT RUN** no SHA `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`.
- O caminho real Ollama → Python client → runtime governado ainda não está integrado.
- O ensaio físico de 200 chamadas, p99 de overhead e 1.000 chamadas para RSS drift: **NOT RUN**.
- Nenhuma alegação de conclusão percentual global é emitida por este documento.

## Lacunas para o objetivo end-to-end advisory

1. Workspace Cargo e `Cargo.lock` versionado.
2. Schema v2 com DTOs explícitos para anexar EnvironmentalSeries; schema v1 deve continuar restaurando.
3. Reconciliação de restart entre LeaseLifecycleJournal e Execution Ledger, marcando intents órfãs sem replay ou reidratação.
4. Caminho e2e de observação → feedback Allostasis consultivo → admission → lease durável → Python client → adapter Ollama → Ledger/Journal → reconcile.
5. Timeout, deadline e cancelamento cooperativo do adapter Ollama.
6. Fault injection nas fronteiras novas: falha de grant, crash entre escritas, mistura schema v1/v2, hash chain corrompida, replay de sequência, timeout e cancelamento.
7. Relatório de overhead governado vs não governado e deriva de RSS.
8. Validação física pelo operador no Zyphon com log completo no SHA fixado.

## Fora do escopo desta entrega

- Genoma executável, hereditariedade e diferenciação funcional de NeuralDNA, NeuralStem ou BACKBONE.
- Swarm ou execução distribuída.
- Computação durante suspensão do host ou arquitetura de sono computacional.
- Executor que escreva em cgroups, sysfs, clocks, GPU, firmware, power controls ou qualquer política global do host.
- Promoção autônoma de fenótipo ou rewiring estrutural.

## Sequência de gates

| Etapa | Entrega | Condição de saída |
|---|---|---|
| 0 — Truth baseline | Matriz, claims ledger, fonte única, arquivos históricos arquivados e cabeçalho Git-gerado | CI verde no SHA exato; auditoria documental sem defeitos acima de minor |
| 1 — Build reproduzível | Workspace, lockfile, cargo-deny e refatorações puras | Rust 1.75/stable, Python 3.11, testes e licença verdes; contagens não diminuem |
| 2 — Continuidade | Schema v2 e reconciliação de leases/intents | v1 continua restaurando; fault injection passa; sem replay |
| 3 — Slice end-to-end | Loop advisory/shadow com fake executor e adapter Ollama de probe | CI e fault injection passam; overhead/RSS medidos |
| 4 — Zyphon | Probe humano com comandos e sinais esperados | NOT RUN até o operador fornecer logs do SHA exato |

Não iniciar a etapa seguinte se a condição de saída da etapa atual falhar.
