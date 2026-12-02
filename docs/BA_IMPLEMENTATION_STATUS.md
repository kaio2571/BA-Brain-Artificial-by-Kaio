# BA — Estado de Implementação e Evidências

**Atualizado em:** 2026-12-01  
**Finalidade:** registrar o estado verificável do projeto, separando arquitetura-alvo, implementação, validação e integração.  
**Regra:** branches e PRs não equivalem a código integrado na `main`. Resultados de CI não substituem validação física no hardware-alvo.


## Atualização verificável — fork Kaio e fila de integração (2026-12-02)

Esta seção é a referência operacional atual do fork `kaio2571/BA-Brain-Artificial-by-Kaio`. As seções históricas abaixo preservam a fotografia do repositório de origem em 2026-11-22; não devem ser interpretadas como o estado atual do fork.

### Linha principal e Phase 5.3

- `main` antes desta etapa: `ffc2a66c4af48fb29129be7b899b60de9b7eafac` — Phase 5.3 e K.BA Runtime 0.5 integrados (PRs #2 e #3).
- A importação incluiu 23 caminhos da cadeia upstream #70 + #138; os conteúdos foram conferidos por Git blob SHA na origem e no destino.
- A CI do fork após o merge passou em Rust 1.75, Rust stable, formatação, Clippy, testes BA Core e License Policy.
- O passo de probe Linux desse workflow foi pulado por ter sido um evento `push`; nenhuma nova execução física de validação temporal no Zyphon foi realizada neste fork.
- O Gate C histórico de memória física é evidência da revisão de origem e precisa ser reexecutado no SHA composto do fork quando Bridge e executor físico forem integrados.

### K.BA Runtime 0.5 — integrada

- A fundação do K.BA Runtime 0.5 foi integrada pelo PR #3 em `ffc2a66c4af48fb29129be7b899b60de9b7eafac`.
- O código mantém crate separado do BA Core, host JSONL v2, cliente Python, rede/planner, leases e memória SQLite inicial.
- CI no HEAD de PR `f9d607773ae1cb397d7f337872655dbfad6ddf53`: K.BA Runtime run 46787426391 e License Policy run 46787426413 — ambos success.
- A memória SQLite inicial não substitui NeuralDNA, NeuralStem, BACKBONE ou o futuro Execution Ledger.

### Bridge BA Core ↔ K.BA — implementado, aguardando revisão e merge

- PR #4: https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/4
- Branch: integration/ba-kba-resource-bridge-v0.1.
- Base auditada: ffc2a66c4af48fb29129be7b899b60de9b7eafac.
- Snapshot de código integralmente validado: 51176f57ee618af273c43ece01868abe516c9ecb.
- O desenho da PR #125 upstream foi selecionado por contrato; a cadeia histórica de 116 commits não foi importada.
- O Bridge exige current/hard/soft do mesmo provider, cgroup, clock domain e tick; aplica política explícita de frescor e sequência por métrica.
- O coordenador mantém internamente epoch e sequence guard; falhas não confirmam guards nem alteram o orçamento/runtime.
- A API pública usa ResourceRefreshInput; as rotinas de admissão de baixo nível são privadas.
- O K.BA recebe substituição atômica de snapshot/budget lógico; rede cognitiva e executores permanecem intactos; lease managers mais permissivos que o novo budget são rejeitados.
- Testes Bridge: 9/9 passaram, incluindo stale, sequência ausente/retry, identidade, replay, tick fora de ordem, Unbounded, atomicidade e leases.
- CI Bridge Rust 1.75 (PR run 46791161916): success — format, Clippy e testes dos crates K.BA, BA Core e Bridge.
- CI K.BA Runtime (PR run 46791161833): success — Rust 1.75, stable, Python client e cognitive memory.
- License Policy (PR run 46791161822): success — GPL-3.0-only.
- A main permanece em ffc2a66c4af48fb29129be7b899b60de9b7eafac; o PR está aberto e aguarda sua revisão. Não foi feito merge.
- Executor físico, mmap, Gate C e persistência do guard em restart permanecem fora desta etapa. Nenhuma validação física foi executada nesta PR.

### Limites conhecidos e próximos gates

- O K.BA não coleta recursos físicos: recebe snapshots do chamador. A validação de origem, frescor, relógio, sequência e identidade de cgroup depende do Bridge.
- O orçamento K.BA e os leases limitam admissão lógica; não aplicam quotas no kernel nem controlam CPU/GPU/NPU.
- O host JSONL planeja e sincroniza estado; a execução de componentes requer adaptadores registrados no processo consumidor.
- O armazenamento SQLite inicial guarda snapshots da rede cognitiva e metadados. Não é NeuralDNA, BACKBONE ou ledger durável de execução.
- A janela de crash entre a mutação do host e o commit SQLite permanece pendente para o Ledger durável; idempotência limitada aos últimos 4096 feedbacks e `validation_ref` ainda não autenticado devem continuar explícitos.
- Ordem: K.BA Runtime → Bridge → executor físico/Gate C no fork → Ledger durável e testes de restart → consolidação da evidência. Não importar a branch histórica completa nem criar um segundo provedor/relógio/memória.


## 1. Estado da linha principal

- Branch padrão: `main`.
- Commit de integração do BA Core: `2c5f95fe5fab9830b349a26497d27c0225832d30`; commits documentais posteriores sincronizaram o estado e o manifesto.
- O crate independente `ba_core/`, sua documentação técnica, manifesto de integração e workflow dedicado agora estão presentes na `main`.
- A integração preservou a cadeia histórica da aplicação/K.BA fora da linha principal; não houve merge da PR #14 nem das PRs empilhadas #55–#60.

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
| [#61](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/61) | Extração independente do BA Core | Merged — squash `2c5f95f` |

A PR #60 tem como base a branch da PR #59 e permanece Draft. No HEAD auditado `176afa265b249b0ad84cfaac504272099c083ce3`, contém 10 commits, 6 arquivos alterados, 609 adições e 24 remoções. Além do módulo de feedback e da integração alostática, restringe a construção de `CgroupMemoryBudget` e `AllostaticResourceFeedback` ao crate e expõe getters de leitura para consumidores externos.

A PR [#61](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/61) foi integrada em 2026-11-22 por squash merge. Resultado: commit `2c5f95fe5fab9830b349a26497d27c0225832d30`. A PR foi fechada como merged; a extração incorporou 41 arquivos (19 do crate, 19 documentos técnicos, README, manifesto e workflow), derivada do HEAD `176afa265b249b0ad84cfaac504272099c083ce3`. A linha histórica de 784 commits e a aplicação antiga/K.BA não foram mescladas. O diff e as fronteiras foram revisados remotamente; não havia reviews formais registradas. A CI do HEAD da PR passou em Rust 1.75.0 e stable. A execução pós-merge [run `45037541594`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45037541594) também concluiu com sucesso nos dois jobs (Rust 1.75.0 e stable). A integração e a validação automatizada pós-merge estão concluídas; validações físicas no host-alvo continuam pendentes.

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
- A PR #61 foi integrada à `main` por squash merge; a validação pós-merge está registrada abaixo.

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

Após cada entrega, registrar branch e SHA exatos, arquivos alterados, testes realmente executados, workflows, resultados, limitações, estado das PRs e próximo passo. A PR #61 está merged; o próximo passo é concluir a CI pós-merge e iniciar Phase 5.3 — Temporal Resource Regulation sobre a base consolidada. Distinguir sempre CI, teste sintético, replay, experimento no host e capacidade operacional integrada.


## Atualização de integração — Bridge BA Core ↔ K.BA (2026-12-02)

A etapa está isolada no PR de integração da branch `integration/ba-kba-resource-bridge-v0.1`. O trabalho seleciona somente a fronteira de admissão de recursos da proposta upstream #125; não importa PRs empilhadas, executor físico nem o runner de Gate C.

### Critérios verificáveis
- Evidências `CgroupMemoryCurrent`, `CgroupMemoryLimit` e `CgroupMemoryHigh` devem ser da mesma identidade/provider/clock domain/tick.
- A derivação usa `advisory_cgroup_memory_budget_with_temporal_sequence` com referência e política de frescor explícitas.
- As três observações devem estar Fresh e sequenciadas; legacy budget sem qualificação temporal é rejeitado.
- Só a dimensão RAM de um budget de trabalho opcional pode ser reduzida; o ResourceSnapshot e outras dimensões são preservados.
- O runtime troca snapshot/budget atomicamente e rejeita lease manager maior que o novo budget.
- Falha ou replay não avança os guards nem altera o estado instalado.

### Evidências
- Base auditada: `ffc2a66c4af48fb29129be7b899b60de9b7eafac`.
- CI Bridge/K.BA/BA Core e License Policy: pendente de execução no HEAD final.
- Nenhuma validação física foi executada nesta etapa.
