# BA Core ↔ K.BA Resource Bridge 0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Responsabilidade

Este crate é a fronteira tipada entre o substrato desenvolvimental BA Core e o runtime operacional K.BA. Ele não é sensor, controlador, planner alternativo ou memória.

Fluxo:

`provider Linux read-only → TelemetryBatch validado → SelfModelComposition → orçamento cgroup temporalmente qualificado → Bridge → ResourceSnapshot/ResourceBudget lógico → K.BA`

O BA Core continua dono das observações, proveniência, clocks, política temporal e cálculo de orçamento. O K.BA continua dono do grafo operacional, planejamento, leases e execução. O Bridge apenas converte evidência qualificada em um teto lógico para trabalho evolucionário opcional.

## Contrato de admissão

A API pública de atualização é `ResourceRefreshCoordinator::refresh_from_composition`, com entradas agrupadas em `ResourceRefreshInput`:

- exige identidade exata do cgroup esperado;
- rejeita orçamento sem veredito temporal completo `Fresh`;
- exige qualificação de sequência do provider para as três métricas: `CgroupMemoryCurrent`, `CgroupMemoryLimit` e `CgroupMemoryHigh`;
- falha fechada para observação ausente, stale, futura, de outro clock domain, sem resolução/política ou sem sequência;
- usa o menor headroom finito entre limite hard e pressão soft;
- trata `Unbounded` como estado sem teto numérico, nunca como RAM livre;
- reduz somente `ResourceBudget.max.ram_bytes`; preserva o `ResourceSnapshot` e as demais dimensões exatamente.

A política de frescor é fornecida pelo coordenador da aplicação através de `CgroupBudgetFreshnessPolicy`. O Bridge não inventa uma janela universal. A referência temporal também é fornecida pelo dono do relógio; não cria um clock próprio.

## Atualizações recorrentes e atomicidade

Para atualizar um `CognitiveRuntime` existente, use `ResourceRefreshCoordinator::refresh_from_composition`. Ele:

1. exige que current, hard e high sejam do mesmo provider, cgroup, clock domain e tick;
2. deriva o orçamento com `advisory_cgroup_memory_budget_with_temporal_sequence`;
3. avalia frescor com `TemporalReference` e a política explícita;
4. valida replay/regressão com o guard interno de `TemporalSequenceGuard` e a época anterior;
5. calcula a admissão completa antes de mudar o runtime;
6. instala snapshot e orçamento de forma atômica, sem substituir a rede cognitiva;
7. só então confirma os guards de sequência/época.

Falha em qualquer estágio deixa o orçamento instalado, a rede, o último epoch aceito e o guard interno inalterados. O chamador mantém uma instância do coordenador por runtime e serializa as atualizações. O coordenador não coleta telemetria e não cria threads.

## Limites de confiança e segurança

- `ResourceSnapshot` deve ser produzido por um coordenador ambiental confiável e não pode ser inferido de apenas `memory.current`.
- Esta integração não aplica quotas, não escreve em cgroups, procfs, sysfs ou kernel, não reserva páginas, não altera scheduler, clocks, energia, firmware ou hardware.
- O orçamento e os leases permanecem controles lógicos do K.BA; não são enforcement físico.
- As rotinas de admissão de baixo nível são privadas; consumidores atualizam o runtime somente pelo coordenador, que possui o guard durante seu ciclo de vida.
- O estado de recursos não substitui NeuralDNA, NeuralStem, BACKBONE nem o futuro Execution Ledger.
- Não há executor físico nesta etapa. Gate C deverá ser repetido no SHA composto do fork na etapa seguinte.

## Validação

O workflow `.github/workflows/ba-kba-resource-bridge.yml` testa K.BA, BA Core e o crate Bridge separadamente em Rust 1.75. O workflow BA Core e o K.BA Runtime existentes continuam como verificações independentes. Fixtures de teste são sintéticas; CI não equivale a validação no Zyphon.
