# BA — Estado de Implementação e Evidências

**Atualizado em:** 2026-11-22  
**Finalidade:** registrar o estado verificável do projeto, separando arquitetura-alvo, implementação, validação e integração.  
**Regra:** branches e PRs não equivalem a código integrado na `main`. Resultados de CI não substituem validação física no hardware-alvo.

## 1. Estado da linha principal

- Branch padrão: `main`.
- HEAD auditado: `9b7cfda7152c73fc09e78fe8d5b8fd469eaa0c3b`.
- A `main` contém a identidade, a visão arquitetural, o roadmap e o estado do projeto.
- Os módulos BA Core descritos abaixo permanecem em branches de desenvolvimento e PRs empilhadas; não foram integrados à `main`.

A atualização documental da `main` não importa código da antiga linha de integração AILocal/K.BA. A separação entre o substrato desenvolvimental BA e um eventual runtime operacional K.BA deve ser preservada.

## 2. Linha de desenvolvimento BA Core

Branch mais avançada auditada:

- Branch: `feature/ba-allostatic-resource-feedback-v1`
- HEAD: `0c677125dc04bb60f07d4ce672948384e2bc6620`
- Ancestral imediato: HEAD `a659babed4ff1e13c4eb396e691385300d96e31f` da PR #59.
- A branch atual contém seis commits adicionais sobre esse HEAD.

A linha de desenvolvimento inclui:

- contratos tipados de telemetria com métrica, unidade, escopo, provider, device, status, timestamp monotônico, clock domain, resolução, confiança e limite de frescor;
- providers Linux read-only para procfs, hwmon, memória de processo e cgroup v2;
- Self-Model construído a partir de batches validados;
- composição entre providers preservando proveniência e domínios temporais independentes;
- orçamento consultivo de memória cgroup, mantendo separados o limite hard `memory.max` e o limiar soft `memory.high`;
- feedback de recursos `Available`, `Pressure`, `Scarcity` e `Unknown`;
- integração explícita de `AllostasisSystem::step_with_resource_feedback`, que aplica uma escala limitada à taxa de adaptação e preserva a atualização atômica das regiões.

O feedback continua `AdvisoryOnly`. Não há mutação de cgroups, quotas, scheduler, firmware ou hardware.

## 3. PRs e integração

A cadeia relevante auditada está aberta e em Draft:

| PR | Escopo | Estado |
|---|---|---|
| [#55](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/55) | Phase 5.1 — Self-Model e metabolismo | Draft |
| [#56](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/56) | Telemetria Linux de processo/cgroup | Draft |
| [#57](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/57) | Correção de traversal cgroup v2 | Draft |
| [#58](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/58) | Composição Self-Model entre providers | Draft |
| [#59](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/59) | Orçamento consultivo de memória cgroup | Draft |
| [#60](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/60) | Feedback de recursos integrado à alostase | Draft |

A PR #60 tem como base a branch da PR #59 e não foi mesclada. A PR #60 altera três arquivos, adicionando o módulo de feedback e integrando-o ao controlador alostático.

### Dependência de integração anterior

A cadeia BA Core deriva da linha `integration/unified-architecture-v1`, associada à PR [#14](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/14). Essa PR continua Draft, contém 505 commits e 232 arquivos alterados, e sua base registrada é o commit `ad72555741c0ea40c2ae5c35ce8103993cd5a664`.

A `main` atual está no commit `9b7cfda7152c73fc09e78fe8d5b8fd469eaa0c3b`, quatro commits à frente daquela base. A PR documental [#53](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/53) também permanece Draft e parte da mesma base antiga.

**Consequência:** não realizar merge indiscriminado da PR #14 nem de branches empilhadas. A integração exige revisão da fronteira BA Core/K.BA, reconciliação com a documentação atual da `main`, revisão do diff e validação de cada dependência. O estado de desenvolvimento não deve ser promovido à `main` apenas por estar vários commits à frente.

## 4. Evidências de validação

### PR #59 — HEAD `a659babed4ff1e13c4eb396e691385300d96e31f`

Os workflows GitHub Actions reportaram sucesso para BA Core e Tests. O código inclui fixture de filesystem que percorre o provider cgroup Linux, resolve limites finitos de ancestrais, compõe o Self-Model e calcula o orçamento consultivo.

### PR #60 — HEAD `0c677125dc04bb60f07d4ce672948384e2bc6620`

Os workflows foram executados no HEAD exato e concluíram com sucesso:

- BA Core: formatação Rust, Clippy com `-D warnings` e `cargo test --all-targets`.
- Tests: lint e testes Python; formatação, Clippy e testes do runtime K.BA em Rust.

Execuções:
- [BA Core](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45032816561)
- [Tests](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45032816658)

Esses resultados comprovam a CI no HEAD indicado. Não comprovam, por si só, comportamento em todos os hosts nem limites cgroup finitos no hardware-alvo.

### Evidência no host

O host Linux anteriormente consultado expôs `memory.max` e `memory.high` sem limites finitos na hierarquia visível. O provider observou `memory.current` e representou os limites como `Unbounded`. Isso não significa memória ilimitada.

Uma execução real em cgroup delegado com limites finitos continua pendente. Não alterar a hierarquia global de cgroups para produzir artificialmente esse cenário.

## 5. Limites funcionais e achados de auditoria

A implementação atual não demonstra:

- um ciclo adaptativo contínuo e autônomo;
- aprendizagem cumulativa de longo prazo ou memória autobiográfica;
- integração global entre percepção corporal, Self-Model, memória, cognição e plasticidade;
- criação e validação autônoma de novos módulos;
- plasticidade estrutural autônoma;
- integração universal com CPU, GPU, FPGA ou clusters;
- consciência subjetiva.

O probe Linux é observacional. A chamada `step_with_resource_feedback` é uma integração explícita e testada, não um processo contínuo que coleta telemetria, decide e atua autonomamente.

Achados que precisam ser tratados antes de qualquer consumidor adaptativo contínuo:

1. `freshness_limit_ms` é validado como campo não nulo/não zero, mas o contrato central ainda não calcula a idade real da observação em relação a um relógio compatível. O status `Stale` pode ser fornecido pelo provider, mas isso não equivale a uma política temporal central.
2. `CgroupMemoryBudget` e `AllostaticResourceFeedback` expõem campos públicos que permitem construir valores manualmente, sem passar pelos respectivos caminhos de qualificação. A fronteira de construção deve ser selada ou explicitamente tratada como confiança do chamador antes de ampliar a autonomia.
3. O relatório alostático registra mudanças de estado regional, mas ainda não preserva integralmente a origem, o instante, o estado e a política do feedback de recursos que influenciou a decisão.
4. O mapeamento de observações ambientais para alvos regionais e a integração completa do ciclo adaptativo permanecem etapas distintas; não presumir que a integração do feedback de memória já constitui o organismo integrado.

Esses itens são achados de auditoria remota do código; ainda não foram corrigidos nesta atualização documental.

## 6. Próximo trabalho técnico

A próxima dependência coerente é a regulação temporal e a integridade do caminho de feedback, não um novo simulador independente.

Escopo recomendado:

1. Definir uma referência temporal por provider/clock domain, sem comparações entre domínios não correlacionados.
2. Calcular frescor, monotonicidade, sequência e validade temporal das observações.
3. Rejeitar replay, regressões temporais e amostras expiradas de forma conservadora.
4. Selar os contratos de orçamento/feedback para que valores adaptativos não possam ser forjados acidentalmente por consumidores externos.
5. Preservar proveniência e política no relatório de cada decisão alostática.
6. Testar histerese, persistência, recuperação gradual e falha de provider.
7. Só então validar um ciclo integrado controlado: telemetria → Self-Model → orçamento → feedback → alostase → relatório, inicialmente sem execução contínua ou enforcement.

O benchmark deve ser infraestrutura de validação dentro dos módulos e testes BA Core. Não deve se tornar um subsistema concorrente nem deslocar o foco do organismo.

## 7. Regra de atualização

Após cada entrega, registrar branch e SHA exatos, arquivos alterados, testes realmente executados, workflows, resultados, limitações, estado das PRs e próximo passo. Distinguir sempre CI, teste sintético, replay, experimento no host e capacidade operacional integrada.
