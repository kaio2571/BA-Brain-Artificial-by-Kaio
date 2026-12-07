# BA — Matriz de promessas e código

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Snapshot-base desta matriz:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1` (baseline anterior à PR #32). As classificações originais descrevem aquele snapshot. **Incrementos posteriores:** PR #42 integrou o ciclo adaptativo v1 (`3f1b129a...`); PR #43 integrou UEFI Foundation, H0.1 e H0.2; PR #44 integrou H0.3/H0.4 no merge `db43b999bdbfcfe008428cc8949694cfc10d3010`; PR #45 integrou H0.5 e o mapa arquitetural mestre no merge `b0b76d1debc626bea00e65b0ca85bf81cca3b9e4`. O H0.4.1 mapping-contract foi integrado pela PR #46 no squash `8178803af1c7872b020d1556a83134907e185805`; passou 138 testes UEFI + 6/6 workflows de PR no code/test SHA `2b2d370866a3c57c06135d45f658ef4c137486d7` e seis workflows pós-merge. PR #47 integrou H0.6 PCI config discovery read-only no squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`; code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974` passou 160 testes UEFI, Clippy, PE/COFF e QEMU/OVMF com marcador PCI.

## Critério de classificação

- **Implemented:** código presente na `main` e evidência de teste identificável. A classificação não amplia o escopo além do que o teste demonstra.
- **SpecificationOnly:** há contrato, referência ou descrição arquitetural, mas não implementação funcional completa do componente prometido.
- **Only-in-another-branch:** foi identificado código em uma branch específica, mas ele não está no SHA auditado. Nenhum componente abaixo recebeu essa classificação sem inspeção direta de seu código e teste na branch.
- **Missing:** nenhum módulo/arquivo de implementação ou teste correspondente foi identificado na árvore auditada.

## Matriz — componentes dos níveis e das tecnologias

| Componente prometido | Estado na main | Evidência de código / teste | Limite que não deve ser ocultado |
|---|---|---|---|
| Aplicação desktop Python + PySide6 | **Missing** | A árvore contém `kba_bridge/client.py` e `kba_bridge/memory.py`, mas não contém aplicação PySide6, entry point desktop ou UI; `tests/unit/test_kba_runtime_client.py::test_client_starts_persistent_process_correlates_requests_and_shuts_down` cobre somente o cliente local | Cliente Python não é aplicação desktop |
| Runtime operacional K.BA | **Implemented** | `kba/src/runtime.rs`, `kba/src/execution_ledger.rs`, `kba/src/guardian.rs`; `kba/tests/governed_middleware.rs::governed_runtime_journals_decision_and_executes_only_after_permit`; `...::governed_runtime_fails_closed_when_durable_lease_grant_cannot_be_recorded` | Não é, isoladamente, a BA desenvolvimental completa; handles/reservas não são reidratados após restart |
| ACCA | **Missing** | Nenhum módulo ACCA ou teste correspondente na árvore auditada | A descrição no README é arquitetura-alvo, não prova de código |
| NAPA | **Missing** | Nenhum módulo NAPA ou teste correspondente na árvore auditada | Não declarar classificação/capacidades NAPA operacionais |
| RAG | **Missing** | Nenhum pipeline de ingestão/recuperação ou teste RAG identificado na árvore auditada | O cliente/memória K.BA não é RAG |
| NeSA | **Missing** | Nenhum indexador NeSA/FTS de páginas ou teste identificado na árvore auditada | A descrição de fichas por página e índice FTS5 no README é proposta futura, não funcionalidade disponível |
| NeuralModel Hub e catálogo de especialistas | **Missing** | Nenhum Hub, registro de modelos ou teste de catálogo identificado na árvore auditada | A descrição de catálogo e descoberta no README é objetivo arquitetural futuro, não funcionalidade disponível |
| Adaptadores de modelos / Ollama | **Missing** | `kba/src/executor.rs` fornece a fronteira genérica de execução; não foi identificado adaptador Ollama nem teste de timeout/cancelamento de Ollama | Executor genérico não equivale a adapter funcional |
| Adaptive Resource Manager | **SpecificationOnly** | Há primitivas consultivas: `ba_core/src/cgroup_memory_budget.rs`, `ba_core/src/allostatic_resource_feedback.rs`; teste `ba_core/src/linux_process_memory_telemetry.rs::finite_cgroup_provider_snapshot_flows_into_advisory_memory_budget` e `allostatic_resource_feedback.rs::every_feedback_is_advisory_only` | Existe orçamento/feedback limitado, não um gerenciador geral de CPU/RAM/GPU/armazenamento com enforcement |
| Neural Elastic Execution | **Missing** | Nenhum motor/cache de especialistas, simulador ou teste de execução elástica identificado na árvore auditada | A fase inicial descrita no README não está implementada; não há simulação disponível nesta baseline |
| BA Core — substrato e ciclo adaptativo | **Implemented** | `ba_core/src/integrated_adaptive_loop.rs`, `allostasis.rs`, `homeostasis.rs`, `signal_ecology.rs`, `topology.rs`; testes `integrated_adaptive_loop.rs::persistent_local_signal_drives_slow_allostasis_and_local_phenotype` e `...::downstream_allostasis_overflow_rolls_back_state_and_active_clock` | Loop local e tipos existem; não comprovam por si sós o fluxo e2e físico/modelo descrito na Etapa 3 |
| Telemetria Linux procfs | **Implemented** | `ba_core/src/linux_proc_telemetry.rs`; teste `provider_is_query_only_and_declares_supported_scopes` e `cpu_and_disk_rates_require_two_samples_and_handle_counter_reset` | Métricas têm escopos e limitações próprios; ausência não vira zero |
| Telemetria Linux hwmon | **Implemented** | `ba_core/src/linux_hwmon_telemetry.rs`; teste `provider_is_query_only_and_has_no_privilege_requirement` e `malformed_or_implausible_temperature_is_faulted` | Não prova cobertura de todos os sensores ou GPUs |
| Telemetria de processo/cgroup v2 | **Implemented** | `ba_core/src/linux_process_memory_telemetry.rs`; teste `reports_process_rss_separately_from_cgroup_current` e `unreadable_ancestor_prevents_claiming_an_effective_limit` | Leitura observacional; sem escrita de cgroup |
| EnvironmentalSeries | **Implemented** | `ba_core/src/environmental_series.rs`; teste `retains_bounded_samples_and_estimates_trend_inside_one_clock_domain` e `never_combines_provider_clock_epochs` | Série bounded/descritiva; não aciona controlador |
| Archive ambiental e round-trip | **Implemented** | `ba-kba-bridge/src/environmental_archive.rs`; teste `environmental_series_archive_round_trip_preserves_qualified_history` e `environmental_series_archive_retry_is_idempotent` | PR #39 permite ligar referência validada do snapshot ao manifesto v2; não atualiza `environment_state` nem alimenta o controlador |
| DevelopmentProgram | **Implemented** | `ba_core/src/development_program.rs`; teste `staged_prerequisites_require_independent_approval`, `worst_region_regression_rejects_candidate_despite_high_mean` e `rollback_discards_candidate_without_changing_active_identity` | Programa de estágios e gates; não implementa genoma, hereditariedade ou promoção automática |
| Persistência e restore desenvolvimental P1/P2/P3 | **Implemented** | `ba-kba-bridge/src/developmental_snapshot.rs`, `developmental_restore.rs`; teste `restore_round_trip_rebuilds_validated_domains_without_mutating_active_candidate` | Restore detached/read-only; não ativa estado nem preenche campos ausentes |
| NeuralDNA / NeuralStem | **SpecificationOnly** | Referências/versionamentos persistidos pelo Bridge; `developmental_snapshot.rs::persists_identity_memory_connectome_phenotype_and_manifest_as_linked_snapshots` | Não há genoma executável, hereditariedade ou diferenciação funcional demonstrados |
| BA BACKBONE — UEFI Foundation + Hosted Discovery H0.1/H0.2 | **Implemented — partial** | PR #43 merged; `ba_backbone/`, `ba_core/src/linux_hardware_inventory.rs`; 63 testes UEFI no code/test HEAD H0.2 e CI/QEMU/OVMF PASS | Fundamento UEFI/Hosted discovery, não sistema operacional completo; sem installer, Bootstrap/kernel handoff, Boot Manager/Recovery, supervisor/hypervisor ou validação física no Zyphon |
| BA BACKBONE — H0.3/H0.4 ACPI/SMBIOS parser e UEFI range contract | **Implemented — merged** | PR #44 merge `db43b999bdbfcfe008428cc8949694cfc10d3010`; 94 testes UEFI e 6/6 workflows nos HEADs verificados | H0.3 recebe slices; H0.4 valida cobertura de range; nenhum mapping ou read físico |
| NeuralPlugin | **Missing** | Nenhum gerenciador de plugins ou teste de instalação/isolamento identificado na árvore auditada | Contrato/nome em documentação não é runtime |
| NeuralInjector / `.neuralinjector` | **Missing** | Nenhum parser, empacotador, validador ou teste NIP identificado na árvore auditada | Não há pacote portátil executável integrado |
| NeuralMap | **Missing** | Nenhum editor/runtime de grafo ou teste de UI identificado na árvore auditada | Tipos Connectome/topologia não são NeuralMap |
| Swarm | **Missing** | Nenhum protocolo de múltiplos nós, scheduler distribuído ou teste correspondente identificado | Fora do escopo desta entrega |
| Sono computacional | **SpecificationOnly** | Descrito como arquitetura futura; nenhum Sleep Controller ou teste de ciclo de sono identificado | Fora do escopo desta entrega |

## Outras capacidades úteis para a entrega end-to-end

| Capacidade | Estado na main | Evidência | Limite |
|---|---|---|---|
| Python `kba_bridge` client e memória operacional | **Implemented** | `kba_bridge/client.py`, `kba_bridge/memory.py`; testes `tests/unit/test_kba_runtime_client.py::test_client_ledger_queries_and_explicit_path_configuration` e `tests/unit/test_kba_memory.py::test_memory_store_rejects_corrupted_snapshot_hash` | Não fornece UI, RAG, adapter Ollama ou loop completo de geração |
| Admission governada com lease durável antes do executor | **Implemented** | `kba/tests/governed_middleware.rs::governed_runtime_fails_closed_when_durable_lease_grant_cannot_be_recorded` | É a admissão do runtime atual; integração e2e com adapter Ollama ainda não demonstrada |
| Crash injection Archive/Journal | **Implemented** | `kba/src/execution_ledger.rs::crash_child_aborts_between_archive_and_journal_commit` e `archive_and_journal_recover_atomically_after_process_crash` | Abrange aborto de processo antes do COMMIT; não power-loss ou falha física do disco |

## Incrementos posteriores ao snapshot-base — PR #39

| Capacidade acrescentada | Estado na main após PR #39 | Evidência | Limite que permanece |
|---|---|---|---|
| Reconciliação persistente de leases interrompidas no startup | **Implemented** | `kba/src/persistent_lease.rs::LeaseLifecycleJournal::reconcile_after_restart`; `kba/tests/host_protocol.rs` startup recovery; teste `restart_reconciliation_persists_interruption_once_without_reactivating_lease`; consulta Python `ledger_startup_lease_recovery` | Grava marcador `LeaseInterrupted` de forma idempotente; não reidrata reservas/handles, não renova lease e não repete operação. Fault injection durante recuperação multi-lease e correlação completa com efeitos externos ainda pendentes |
| Manifesto do organismo com referência EnvironmentalSeries v2 | **Implemented** | `ba-kba-bridge/src/developmental_snapshot.rs::persist_organism_state_with_environment`; `developmental_restore.rs::restore_organism_state`; testes `schema_v2_manifest_links_and_restores_environmental_series_with_v1_children` e `schema_v2_capture_rejects_environment_snapshot_from_another_organism` | Apenas manifesto usa v2; artefatos filhos e snapshot ambiental permanecem v1. Restore é detached/read-only; não alimenta controlador nem preenche `environment_state`, `body_topology`, `metabolic_state` ou `temporal_evidence` |

## Observações de integridade

1. A classificação se refere somente ao SHA informado. Não se promove código de outras branches para a `main`.
2. A presença de um tipo, contrato, simulador ou referência não prova uma capacidade operacional.
3. As evidências de teste acima identificam testes presentes no código. A execução e seu resultado precisam ser vinculados a um run de CI e SHA no [Claims Ledger](BA_CLAIMS_LEDGER.md).
4. Nenhum dado nulo de schema é inferido ou preenchido por esta matriz.

 
## Candidatos fora da main — não contar como capacidade integrada

| Capacidade | Estado fora da main | Evidência candidata | Limite |
|---|---|---|---|
| Feedback durável após crash e replay idempotente | **Implemented** | PR #42 integrada; `kba_bridge/memory.py`, `kba_bridge/client.py`, testes `test_kba_durable_feedback_ledger.py` | Single-writer POSIX; garantia local at-least-once + idempotência, não exactly-once distribuído |
| Replanejamento com feedback recuperado após restart | **Implemented** | PR #42 integrada; `test_kba_evidence_driven_memory_cycle.py::test_validated_feedback_survives_host_restart_and_changes_next_plan` | Usa fixtures sintéticas; não demonstra benefício ambiental real |

 
## Ciclo adaptativo v1 — integrado à main pela PR #42

| Capacidade | Estado | Evidência | Limite |
|---|---|---|---|
| AdaptiveCheckpoint com restauração transacional | **Implemented** | `adaptive_checkpoint.rs`, probe cross-process | Não é memória arbitrária nem power-loss recovery |
| Checkpoint fault injection/process crash/concurrency | **Implemented** | Testes PR #82–#84 portados e classificação pós-rename #95 | Sem teste de falha de hardware/energia |
| AdaptiveRemediation Shadow | **Implemented** | `adaptive_remediation.rs` + Linux cgroup evidence modules | Sem atuador; owner/delegation são caller declarations |
| Primeiro ciclo vertical BA Core | **Implemented** | `adaptive_vertical_cycle_probe.rs` | Fixture sintética e `action_applied=false` |
| Durable K.BA feedback/replanning | **Implemented** | PR #42 integrada na main | Regressão sintética; feedback Shadow não é automaticamente ingerido |


## Adaptive Cycle v1 — integrated into main

| Capability | Code state | Evidence | Acceptance boundary |
|---|---|---|---|
| Phase 5.3 provider temporal evidence → Allostasis | Present and reused in fork | Existing fork sources plus PR #42 BA Core tests | No new clock/controller was introduced |
| Phase 5.4 AdaptiveCheckpoint | Integrated by PR #42 | Rust 1.75/stable tests and separate-process probe | Checksum is corruption detection, not authenticity; no power-loss claim |
| Phase 5.5 AdaptiveRemediation | Integrated by PR #42 | Shadow engine and cgroup evidence tests | `action_applied=false`; no host actuator |
| First BA vertical cycle | Integrated by PR #42 | Deterministic vertical probe on Rust 1.75/stable | Synthetic fixtures; no causal benefit claim |
| K.BA durable feedback and restart/re-planning | Integrated by PR #42 | 42 crash/memory tests and post-restart re-planning workflow | Synthetic task feedback; exact-once distributed semantics not claimed |
| Independent source review | Explicitly waived by maintainer for PR #42 | PR #42 conversation/merge record | Not an independent technical approval |
| Zyphon validation of consolidated HEAD | Not executed | No exact-HEAD physical run | Required before claims of live physical adaptation |
| Production / market readiness | Not established | No operational/customer acceptance campaign | Do not infer from CI |

Full run IDs, exact SHA and limits: [BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md](BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md).


## BACKBONE / HCIS — estado integrado e lacunas remanescentes

| Capacidade | Estado | Evidência candidata | Limite |
|---|---|---|---|
| BA BACKBONE Platform Architecture (H/S/N) | **SpecificationOnly** | `docs/BA_BACKBONE_PLATFORM_ARCHITECTURE.md`, importado seletivamente da upstream PR #73 | Define autoridade e modos; não implementa supervisor, kernel, hypervisor ou Operating Environment Manager |
| UEFI Foundation A/B + Platform Discovery H0.2 | **Implemented — partial** | PR #43; final PR HEAD `e6b166fb29b3ec7457d3b09cadee5d9a59932e3f`; 63 testes UEFI, build PE/COFF, Clippy e QEMU/OVMF; 7/7 workflows e 14/14 check-runs PASS | Software/VM only; sem installer, Bootstrap, kernel handoff, Boot Manager/Recovery ou cold boot no Zyphon; revisão independente dispensada |
| Linux PCI/USB Hosted inventory H0.1 | **Implemented — read-only** | PR #43; inventário Linux PCI/USB via sysfs allowlisted | Sem driver resolution, writes ou identidade física persistente |
| HCIS v0.1 | **SpecificationOnly** | `docs/BA_HARDWARE_COMPATIBILITY_AND_INITIALIZATION.md` e auditoria histórica #104 | Sem resolver/instalar drivers, package transaction, offline recovery ou rollback |


### BACKBONE — novos incrementos pós-snapshot-base

| Capacidade | Classificação | Evidência | Limite |
|---|---|---|---|
| ACPI topology parsers H0.5 | **Implemented — merged, parser-only** | PR #45, merge `b0b76d1debc626bea00e65b0ca85bf81cca3b9e4`; 123 testes UEFI e 6/6 workflows no HEAD `0f531e4106beba1da701a5c7b9345b8228c2f689` | MADT/SRAT/SLIT/MCFG recebem slices fornecidos; não leem firmware físico nem acessam PCI config space |
| H0.4.1 mapping lifecycle contract | **Implemented — merged** | PR #46, squash `8178803af1c7872b020d1556a83134907e185805`; code/test SHA `2b2d370866a3c57c06135d45f658ef4c137486d7`; 138 UEFI tests, six PR workflows and six post-merge workflows PASS | Provider interface + lease RAII; no physical mapper or page-table implementation |
| PCI configuration discovery H0.6 | **Implemented — merged, bounded/read-only** | PR #47, squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`; code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974`; 160 tests, rustfmt, Clippy UEFI/QEMU, PE/COFF and OVMF PCI-read marker PASS; post-merge UEFI/License PASS (https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791744, https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791702) | Up to 8 root bridges, 32 descriptors, 8 bus windows/root, 512 functions and 32,768 config reads/root; only offsets 0x00/0x08/0x0C/0x18; no writes/BAR/MMIO/I/O/DMA/interrupt/driver operations |
| Installer / Bootstrap / Recovery / Supervisor / Native | **Not implemented** | Gates C–F e P3–P5 documentados | Não declarar BACKBONE instalado, soberano ou nativo |
