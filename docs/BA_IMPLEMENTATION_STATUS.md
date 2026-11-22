# BA — Estado de Implementação e Evidências

**Atualizado em:** 2026-11-22  
**Finalidade:** registrar o estado verificável do projeto, separando arquitetura-alvo, implementação, validação e integração.  
**Regra:** branches e PRs não equivalem a código integrado na `main`. Resultados de CI não substituem validação física no hardware-alvo.

## 1. Estado da linha principal

- Branch padrão: `main`.
- HEAD atual da `main` verificado nesta auditoria: `95e2e17f4c429e495bfadf5f2d9cb84679febf21`.
- Em relação ao merge-base `adae2af8b6c2548b4a713c29741e892f7fe4604c` da PR #61, a `main` contém 2 commits adicionais; a comparação identificou alteração somente neste documento de status, sem mudança de código executável.
- A `main` contém a identidade, a visão arquitetural, o roadmap e o estado do projeto.
- Os módulos BA Core descritos abaixo permanecem em branches de desenvolvimento e PRs empilhadas; não foram integrados à `main`.

A atualização documental da `main` não importa código da antiga linha de integração AILocal/K.BA. A separação entre o substrato desenvolvimental BA e um eventual runtime operacional K.BA deve ser preservada.

## 2. Linha de desenvolvimento BA Core

Branch mais avançada auditada:

- Branch: `feature/ba-allostatic-resource-feedback-v1`
- HEAD: `176afa265b249b0ad84cfaac504272099c083ce3`
- Base da sequência: HEAD `a659babed4ff1e13c4eb396e691385300d96e31f` da PR #59.
- A branch atual contém dez commits adicionais sobre esse HEAD, incluindo correções de integridade de construção e compatibilidade MSRV.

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

A PR #60 tem como base a branch da PR #59 e permanece Draft. No HEAD auditado `176afa265b249b0ad84cfaac504272099c083ce3`, contém 10 commits, 6 arquivos alterados, 609 adições e 24 remoções. Além do módulo de feedback e da integração alostática, restringe a construção de `CgroupMemoryBudget` e `AllostaticResourceFeedback` ao crate e expõe getters de leitura para consumidores externos.

A PR [#61](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/61) propõe uma extração limpa do BA Core para a linha principal. Na auditoria de 2026-11-22, a branch `integration/ba-core-standalone-v1` estava 4 commits à frente e 2 atrás da `main`; o merge-base é `adae2af8b6c2548b4a713c29741e892f7fe4604c` e o HEAD atual da `main` é `95e2e17f4c429e495bfadf5f2d9cb84679febf21`. A comparação mostra 41 arquivos alterados: 19 arquivos do crate, 19 documentos técnicos, README, manifesto e workflow. O snapshot deriva do HEAD `176afa265b249b0ad84cfaac504272099c083ce3`, sem mesclar a cadeia histórica de 784 commits nem importar a aplicação antiga/K.BA. A PR permanece Draft e não foi mesclada. O campo `mergeable` retornou valores divergentes (`false` e `true`) em consultas próximas; por isso, não o considero evidência suficiente para afirmar presença ou ausência de conflito. A comparação de refs feita antes das atualizações documentais desta auditoria indicou 4 commits à frente e 3 atrás, com mudanças posteriores somente neste documento de status. Não há reviews nem threads de revisão registradas. A `main` ainda não contém `ba_core/`; a integração depende de revisão técnica final, revalidação contra a base atual e autorização para o merge.

### Dependência de integração anterior

A cadeia BA Core deriva da linha `integration/unified-architecture-v1`, associada à PR [#14](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/14). Essa PR continua Draft, contém 505 commits e 232 arquivos alterados, e sua base registrada é o commit `ad72555741c0ea40c2ae5c35ce8103993cd5a664`.

Na comparação remota após a atualização do workflow, o merge-base histórico permaneceu `ad72555741c0ea40c2ae5c35ce8103993cd5a664`; a `main` estava 11 commits à frente desse ponto. A branch `feature/ba-allostatic-resource-feedback-v1` estava 784 commits à frente e 11 atrás da `main`; `integration/unified-architecture-v1`, 505 à frente e 11 atrás; `docs/ba-architecture-and-licensing-v1`, 29 à frente e 11 atrás. Essas contagens demonstram divergência histórica, não progresso funcional nem prontidão para merge.

**Consequência:** não realizar merge indiscriminado da PR #14 nem de branches empilhadas. A integração exige revisão da fronteira BA Core/K.BA, reconciliação com a documentação atual da `main`, revisão do diff e validação de cada dependência. O estado de desenvolvimento não deve ser promovido à `main` apenas por estar vários commits à frente.

## 4. Evidências de validação

### PR #59 — HEAD `a659babed4ff1e13c4eb396e691385300d96e31f`

Os workflows GitHub Actions reportaram sucesso para BA Core e Tests. O código inclui fixture de filesystem que percorre o provider cgroup Linux, resolve limites finitos de ancestrais, compõe o Self-Model e calcula o orçamento consultivo.

### PR #60 — HEAD `176afa265b249b0ad84cfaac504272099c083ce3`

Os workflows foram executados no HEAD exato e concluíram com sucesso:

- BA Core: formatação Rust, Clippy com `-D warnings` e `cargo test --all-targets`.
- Tests: lint e testes Python; formatação, Clippy e testes do runtime K.BA em Rust.

Execuções:
- [BA Core](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45033642692)
- [Tests](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45033642807)

Esses resultados comprovam a CI no HEAD indicado. Não comprovam, por si só, comportamento em todos os hosts nem limites cgroup finitos no hardware-alvo.

### PR #61 — extração independente do BA Core

HEAD: `8d97698e5043f34283fb47c43c9b8ae5d8fc14f0`.

- O workflow dedicado `.github/workflows/ba-core.yml` está na `main` e executa Rust 1.75.0 e stable.
- Ambos os toolchains passaram formatação, Clippy e `cargo test --all-targets`.
- [GitHub Actions — Rust 1.75.0 e stable, run `45034304265`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45034304265): os dois jobs concluíram com sucesso, incluindo formatação, Clippy e `cargo test --all-targets`.
- A execução inicial em Rust 1.75 encontrou um `needless_borrow` no provider hwmon; a referência redundante foi removida e os dois toolchains passaram no HEAD atual.
- A PR permanece Draft. Nenhum código foi integrado à `main`.

### Evidência no host

O host Linux anteriormente consultado expôs `memory.max` e `memory.high` sem limites finitos na hierarquia visível. O provider observou `memory.current` e representou os limites como `Unbounded`. Isso não significa memória ilimitada.

Uma execução real em cgroup delegado com limites finitos continua pendente. Não alterar a hierarquia global de cgroups para produzir artificialmente esse cenário.

## 5. Licença, autoria e avisos

A `main` agora identifica o projeto como Brain Artificial by Kaio no `LICENSE`. Foram adicionados `NOTICE.md`, `docs/LICENSING.md`, `docs/PROJECT_IP_REGISTER.md` e `THIRD_PARTY_NOTICES.md`, e o README aponta para esses registros.

O identificador customizado `LicenseRef-AILocal-Universal-Proprietary` foi mantido intencionalmente por compatibilidade com os cabeçalhos SPDX já presentes no código e está alinhado entre `LICENSE`, `NOTICE.md` e o BA Core. Não representa relicenciamento de materiais de terceiros. A extração #61 não adiciona dependências Cargo externas.

## 6. Limites funcionais e achados de auditoria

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
2. Na base da PR #59, `CgroupMemoryBudget` e `AllostaticResourceFeedback` tinham campos públicos. A PR #60 restringiu a construção ao crate e expôs getters; a correção passou CI no HEAD `176afa...`, mas ainda não está integrada à `main`.
3. Os providers Linux usam `Instant` com origens locais por provider e identificadores de clock domain constantes. Isso preserva ordem local durante a execução, mas o identificador não distingue explicitamente uma nova instância do processo; snapshots persistidos/reproduzidos entre reinícios não devem ser comparados como se compartilhassem a mesma época.
4. `monotonic_ticks` é preenchido com `Duration::as_nanos()`, mas a unidade do tick não está formalizada no contrato. Alguns providers fixam `resolution_ns = Some(1)` sem medir a resolução real; outros deixam a resolução desconhecida.
5. Os providers Linux observados deixam `freshness_limit_ms = None`. O contrato valida o campo quando presente, mas não possui ainda uma política central que calcule a idade real das observações.
6. O relatório alostático registra mudanças de estado regional, mas ainda não preserva integralmente a origem, o instante, o estado e a política do feedback de recursos que influenciou a decisão.
7. O mapeamento de observações ambientais para alvos regionais e a integração completa do ciclo adaptativo permanecem etapas distintas; não presumir que a integração do feedback de memória já constitui o organismo integrado.

Os itens 3–7 são achados de auditoria remota do código e permanecem pendentes.

## 7. Próximo trabalho técnico

A próxima dependência coerente é a regulação temporal e a integridade do caminho de feedback, não um novo simulador independente.

Escopo recomendado:

1. Formalizar unidade de tick, resolução medida, semântica de suspensão e identidade/época de cada clock domain.
2. Avaliar um clock Linux compartilhado e de sistema para timestamps comparáveis entre providers, sem perder a proveniência de cada fonte.
3. Usar `CLOCK_BOOTTIME` para frescor que deve incluir suspensão; avaliar `CLOCK_MONOTONIC` para duração de execução que não deve acumular o tempo suspenso. `CLOCK_MONOTONIC_RAW` deve ficar reservado a medições que exijam tempo bruto sem ajustes de frequência. RTC permanece horário civil, não base de duração. Ver [Linux clock_gettime(2)](https://www.man7.org/linux/man-pages/man2/clock_gettime.2.html).
4. Calcular frescor, monotonicidade, sequência e validade temporal; rejeitar replay, regressões, timestamps futuros e amostras expiradas.
5. Definir políticas explícitas de frescor por métrica/provider; ausência de limite não deve significar frescor ilimitado.
6. Preservar proveniência, instante, estado e política no relatório de cada decisão alostática.
7. Testar histerese, persistência, recuperação gradual, suspensão/retomada e falha de provider.
8. Validar um ciclo integrado controlado: telemetria → Self-Model → orçamento → feedback → alostase → relatório, inicialmente sem execução contínua ou enforcement.

O benchmark deve ser infraestrutura de validação dentro dos módulos e testes BA Core. Não deve se tornar um subsistema concorrente nem deslocar o foco do organismo.

## 8. Regra de atualização

Após cada entrega, registrar branch e SHA exatos, arquivos alterados, testes realmente executados, workflows, resultados, limitações, estado das PRs e próximo passo. Distinguir sempre CI, teste sintético, replay, experimento no host e capacidade operacional integrada.
