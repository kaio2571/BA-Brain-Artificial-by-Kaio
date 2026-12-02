# BA Core ↔ K.BA Resource Bridge 0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Estado

Implementação proposta na branch `integration/ba-kba-resource-bridge-v0.1`, baseada no desenho upstream da PR [#125](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/125), mas reconciliada contra o snapshot atual do fork. Nenhum histórico empilhado foi importado em bloco.

## Propriedade e fluxo de dados

- **BA Core:** única fonte dos providers read-only, TelemetryBatch, SelfModelComposition, relógio, política temporal, sequência e CgroupMemoryBudget.
- **Bridge:** valida identidade do cgroup e o veredito temporal; transforma somente headroom qualificado em limite consultivo para RAM de trabalho evolucionário opcional; emite evidência de admissão.
- **K.BA:** mantém o ResourceSnapshot ambiental, instala ResourceBudget lógico e continua proprietário do planner, rede cognitiva, executores e leases.

Fluxo:
`provider → TelemetryBatch → SelfModelComposition → temporal cgroup budget → Bridge admission → K.BA logical budget → planner/runtime`

Não é permitido combinar observações de providers, cgroups, amostras, ticks ou epochs distintos.

## Pré-condições para admissão

Para cada atualização, o Bridge exige:

1. métricas `CgroupMemoryCurrent`, `CgroupMemoryLimit`, `CgroupMemoryHigh` para o mesmo device/cgroup;
2. mesmo provider, clock domain e monotonic tick para o conjunto usado no orçamento;
3. `TemporalReference` em clock domain compatível, nanossegundos e resolução válida;
4. política explícita por métrica via `CgroupBudgetFreshnessPolicy`;
5. `TemporalAssessment::Fresh` nas três observações;
6. sequence counters presentes e crescentes no guard interno do `ResourceRefreshCoordinator`;
7. `BudgetEnforcement::AdvisoryOnly` e valores de byte exatos/qualificados no BA Core.

Qualquer campo ausente, stale, futuro, regressivo, com clock domain incompatível, provider/device divergente ou sequência repetida bloqueia a atualização. O Bridge não converte unknown/unavailable em zero.

## Transformação de recursos

A admissão escolhe:
`ram_cap = min(requested_optional_ram, snapshot_available_ram, finite(memory.max_headroom), finite(memory.high_headroom))`

Se um limite for explicitamente `Unbounded`, ele não adiciona um teto numérico. O limite soft `memory.high` permanece pressão advisory, não limite hard de kernel. As demais dimensões de ResourceVector e todo o ResourceSnapshot são preservados.

A admissão não altera o orçamento para cognição foreground; o chamador deve fornecer um budget já classificado para a classe opcional adequada.

## Atomicidade e recuperação

O K.BA passa a expor `replace_resource_state(snapshot, budget)`, que valida o par inteiro antes de alterar ambos os campos, e `resource_state()` para leitura. O Bridge constrói a atualização em valores candidatos e somente efetua a substituição após todas as verificações. A rede cognitiva, feedback aprendido, conexões e registry de executores não são substituídos.

`ResourceRefreshCoordinator` mantém epoch aceito e `TemporalSequenceGuard` internamente. Ambos são confirmados somente depois que a substituição do runtime tem sucesso. Falhas mantêm os estados anteriores. O chamador mantém uma instância do coordenador por runtime e serializa as atualizações. `ResourceRefreshInput` agrupa snapshot, budget, composição, política temporal, referência de clock, política de frescor e identidade esperada.

A persistência do guard através de reinício de processo não faz parte desta etapa. Reinício exige confirmação externa de uma nova época de fonte e chamada explícita a `reset_after_source_restart`, que limpa os dois guards. O futuro Ledger deverá persistir intenções e receipts quando essa trilha for integrada.

## Segurança e não objetivos

- Nenhum provider ou clock adicional.
- Nenhum poller, daemon, scheduler ou worker criado pelo Bridge.
- Nenhuma escrita em cgroup, procfs, sysfs ou kernel.
- Nenhuma alocação física ou teste mmap nesta etapa.
- Nenhum controle de CPU/GPU/VRAM/NPU inferido por telemetria de RAM.
- Nenhuma quota, enforcement físico, firmware ou alteração de hardware.
- SQLite do K.BA não substitui NeuralDNA, NeuralStem, BACKBONE ou Execution Ledger.

## Critérios de saída

- Rust 1.75: format, Clippy com `-D warnings`, testes BA Core, K.BA e Bridge.
- Testes de preservação de snapshot e dimensões não-RAM.
- Testes para Fresh/Unbounded, legacy unqualified, stale/future/missing, identidade e sequência.
- Atualização atômica do runtime; falha não pode alterar budget, network nem guards.
- Lease externo maior que o novo budget deve ser rejeitado.
- License Policy GPL-3.0-only.
- Revisão humana do diff e dos limites de confiança.

CI sintética valida contratos de software. Não substitui repetição do Gate C no host físico após a integração do executor limitado.


## Evidência de validação do fork

Snapshot do código validado: 51176f57ee618af273c43ece01868abe516c9ecb.

- Bridge + K.BA + BA Core, Rust 1.75, format, Clippy e testes: [run 46791161916](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46791161916) — success.
- K.BA Runtime, Rust 1.75/stable e cliente Python: [run 46791161833](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46791161833) — success.
- GPL-3.0-only: [run 46791161822](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46791161822) — success.

A PR #4 permanece aberta para revisão humana. Esses testes usam fixtures sintéticas e não substituem Gate C no Zyphon.
