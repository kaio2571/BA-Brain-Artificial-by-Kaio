# BA — Estado de Implementação e Evidências

**Atualizado em:** 2026-12-02  
**Finalidade:** registrar o estado verificável do projeto, separando arquitetura-alvo, implementação, validação e integração.  
**Regra:** branches e PRs não equivalem a código integrado na `main`. Resultados de CI não substituem validação física no hardware-alvo.


## Atualização verificável — fork Kaio e fila de integração (2026-12-02)

Esta seção é a referência operacional atual do fork `kaio2571/BA-Brain-Artificial-by-Kaio`. As seções históricas abaixo preservam a fotografia do repositório de origem em 2026-11-22; não devem ser interpretadas como o estado atual do fork.

### Linha principal e merges confirmados

- HEAD atual da `main`: `941b837fa5a6859c9f1a171c4edf451e459d568d`.
- PR #2 — Phase 5.3 / regulação temporal do BA Core: merge commit `8d25a5946f09c4cb55f043ace7e3d157d6ac7c2b`.
- PR #3 — K.BA Runtime 0.5: merge commit `ffc2a66c4af48fb29129be7b899b60de9b7eafac`.
- PR #4 — Bridge tipado BA Core ↔ K.BA: merge commit `941b837fa5a6859c9f1a171c4edf451e459d568d`.
- CI pós-merge executada no HEAD exato: BA Core/K.BA Bridge [run 46792110501](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46792110501), K.BA Runtime [run 46792110391](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46792110391) e License Policy [run 46792110397](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46792110397) — todos success.
- Os checks anteriores ao merge da PR #4 também passaram no HEAD `99719d0d8a513cd759ec05c1151a5e6f35237e93`.

### Estado por subsistema

- **BA Core:** substrato, telemetria Linux read-only, Self-Model, orçamento metabólico consultivo, regulação temporal e alostase. No commit da branch Gate C, a suíte e a validação Linux read-only passaram no Zyphon; isso não equivale a enforcement físico geral.
- **K.BA Runtime 0.5:** rede operacional, planner, execução por adaptadores registrados, leases lógicos, host JSONL v2, cliente Python e memória SQLite inicial.
- **Bridge:** exige identidade cgroup, provider, clock domain, tick, frescor e sequência coerentes; troca snapshot/orçamento lógico atomicamente e preserva a rede cognitiva. Não cria providers nem executa enforcement físico.
- **NeuralDNA, NeuralStem e BACKBONE:** permanecem pilares da arquitetura maior; não são substituídos pela memória SQLite inicial.
- **Execution Ledger:** ainda não está integrado à `main`. A implementação 0.1 está na branch `phase/execution-ledger-v0.1`; contém intenção antes do adaptador, receipt agregado, hash de integridade, lock exclusivo e recuperação conservadora após crash. CI e revisão ainda pendentes.

### Gate C Runner 0.1 — validação física delimitada aprovada

- Branch: `phase/gate-c-runner-v0.1`.
- Implementação proposta: runner systemd com `MemoryHigh=3G`, `MemoryMax=4G`, `MemorySwapMax=0`, alocação anônima mmap de 16 MiB, confirmação da cobrança em `memory.current`, liberação e verificação dos contadores OOM.
- O runner não escreve diretamente em cgroupfs; pede ao systemd um escopo transitório e verifica os limites efetivos antes do teste.
- Helpers de parsing, identidade do escopo e validação de limites têm testes de software dedicados.
- A suíte `scripts/ba_validation_suite.sh` padroniza Rust 1.75/stable, Clippy, testes Rust/Python, política de licença e probe Linux read-only; `--with-gate-c` opta explicitamente pelo ensaio físico.
- Workflows GitHub Actions foram ampliados para disparar também quando scripts/testes do runner ou da suíte mudarem.
- **Estado físico:** aprovado no Zyphon em 2026-12-02, no commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`. Preflight PASS; unidade `ba-gate-c-20261202-071934.scope`; limites efetivos 3 GiB / 4 GiB / swap 0; alocação 16 MiB refletida integralmente em `memory.current`; uso retornou ao baseline de 10.674.176 bytes; contadores `oom`, `oom_kill` e `oom_group_kill` permaneceram em zero. Logs: `~/Downloads/ba-gate-c-20261202-071926.log` e `~/Downloads/ba-gate-c-20261202-071934.log`.

### Limites conhecidos e próximos gates

- Os orçamentos e leases do K.BA/Bridge são controles lógicos de admissão; não aplicam quotas no kernel nem controlam CPU/GPU/NPU.
- O Bridge não coleta telemetria e não é executor físico.
- O host JSONL planeja e sincroniza estado; execução real requer adaptadores registrados no processo consumidor.
- A memória SQLite inicial do K.BA persiste snapshots de rede e metadados; não é o Execution Ledger, NeuralDNA, NeuralStem ou BACKBONE.
- Os guards de epoch/sequência do Bridge são de memória de processo e exigem política explícita de restart; durabilidade ainda deve ser resolvida pelo Ledger.
- Ordem de dependências: runner e prova Gate C no Zyphon → Ledger durável/recuperação → Guardian/Journal/leases integrados → ciclo adaptativo controlado.

## 1. Histórico do snapshot de origem (não representa o estado atual do fork)

- Branch padrão: `main`.
- Commit de integração do BA Core: `2c5f95fe5fab9830b349a26497d27c0225832d30`; commits documentais posteriores sincronizaram o estado e o manifesto.
- O crate independente `ba_core/`, sua documentação técnica, manifesto de integração e workflow dedicado agora estão presentes na `main`.
- A integração preservou a cadeia histórica da aplicação/K.BA fora da linha principal; não houve merge da PR #14 nem das PRs empilhadas #55–#60.

A atualização documental da `main` não importa código da antiga linha de integração AILocal/K.BA. A separação entre o substrato desenvolvimental BA e um eventual runtime operacional K.BA deve ser preservada.

## 2. Linha histórica de desenvolvimento BA Core na origem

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

## 3. PRs históricas do repositório de origem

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

A linha atual deste fork utiliza GPL-3.0-only para materiais originais sob controle do titular, preservando a atribuição e os avisos do projeto. Dependências, modelos, pesos, datasets, ferramentas e demais conteúdos de terceiros continuam regidos pelos seus próprios termos. A CI pós-merge da política de licença passou no commit `941b837fa5a6859c9f1a171c4edf451e459d568d`.

## 6. Limites funcionais e achados de auditoria

A integração atual ainda não demonstra:

- enforcement geral de orçamento adaptativo sobre qualquer executor;
- ciclo adaptativo contínuo integrado e seguro;
- recuperação de todas as intenções/efeitos após encerramento abrupto;
- memória episódica de longo prazo ou consolidação desenvolvimental;
- promoção autônoma de módulos, plasticidade estrutural persistente ou linhagem NeuralDNA;
- integração completa de NeuralDNA, NeuralStem e BACKBONE;
- expansão universal para CPU/GPU/FPGA/múltiplos nós;
- consciência subjetiva.

Os limites técnicos ativos são:

1. **Gate C:** a PR #4 integrou admissão lógica, não executor físico. O runner 0.1 foi testado fisicamente em escopo systemd delimitado no Zyphon. O resultado não demonstra enforcement geral do Bridge nem controle de CPU/GPU.
2. **Ledger:** K.BA tem memória SQLite para snapshots de rede e metadados, mas ainda precisa de ledger de intenção/receipt com transação durável e recuperação após crash.
3. **Restart:** os guards de epoch/sequência do Bridge não sobrevivem por si próprios ao restart; a nova época da fonte deve ser confirmada externamente.
4. **Relatório alostático:** o relatório preserva avaliação temporal do feedback, mas ainda precisamos demonstrar proveniência ponta a ponta no ciclo integrado e no histórico durável.
5. **Ciclo operacional:** percepção, Self-Model, orçamento, alostase, planejamento, execução e feedback ainda precisam ser exercitados como uma única trajetória controlada.

A existência de CI verde comprova os contratos testados no commit indicado; não comprova comportamento físico no Zyphon nem autonomia operacional.

## 7. Próximo trabalho técnico

A próxima etapa ativa é concluir a revisão e integração do **Gate C Runner 0.1**, preservando a evidência física obtida no Zyphon para o SHA testado.

1. Revisar o diff do runner e a CI dos helpers de segurança.
2. Integrar o runner após a revisão da PR.
3. Executar primeiro o preflight read-only no Zyphon.
4. Criar um escopo systemd transitório com MemoryHigh=3 GiB, MemoryMax=4 GiB e MemorySwapMax=0.
5. Tocar 16 MiB de páginas anônimas, confirmar aumento de `memory.current`, liberar via `munmap` e verificar recuperação sem incremento de OOM.
6. Registrar log, boot ID, kernel, cgroup, limites efetivos e SHA exato.
7. Somente depois promover a etapa seguinte: Execution Ledger durável, intenção antes da mutação, receipt, migração de esquema e testes de recuperação após encerramento abrupto.
8. Integrar Guardian/Journal/leases e, então, validar o primeiro ciclo adaptativo controlado.

Em paralelo, contratos e documentação de NeuralDNA, NeuralStem e BACKBONE podem avançar sem alegar implementação ou validação física. Não criar providers, relógios ou memórias duplicadas.

## 8. Regra de atualização

Após cada entrega, registrar branch e SHA exatos, arquivos alterados, testes realmente executados, workflows, resultados, limitações, estado das PRs e próximo passo. A PR #61 está merged; o próximo passo é concluir a CI pós-merge e iniciar Phase 5.3 — Temporal Resource Regulation sobre a base consolidada. Distinguir sempre CI, teste sintético, replay, experimento no host e capacidade operacional integrada.


## Atualização de continuidade — Gate C Runner 0.1 e Execution Ledger 0.1 (2026-12-02)

A Bridge BA Core ↔ K.BA está integrada na `main` pelo PR #4, commit `941b837fa5a6859c9f1a171c4edf451e459d568d`. A CI pós-merge do Bridge, K.BA Runtime e License Policy passou 3/3 nesse SHA.

A branch `phase/gate-c-runner-v0.1`, commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, contém o runner limitado de cgroup v2. Em 2026-12-02, o preflight e a prova física foram executados no Zyphon e aprovados. O escopo systemd confirmou `MemoryHigh=3 GiB`, `MemoryMax=4 GiB`, `MemorySwapMax=0`, contabilização exata de 16 MiB, liberação até o baseline e nenhum incremento de OOM. Os logs estão em `~/Downloads/ba-gate-c-20261202-071926.log` e `~/Downloads/ba-gate-c-20261202-071934.log`.



## Continuidade — padrão transversal de erros (2026-12-02)

Na PR #5, os entrypoints Bash do Gate C e da suíte foram refatorados para retornar status pela função principal e imprimir erros padronizados, sem chamadas diretas a `exit`. O CLI Python do probe centraliza os erros no limite de comando e não chama diretamente `sys.exit`/SystemExit; exceções tipadas permanecem disponíveis aos consumidores da biblioteca. A CI preserva status não zero quando os comandos falham.

Os testes adicionais verificam:
- ausência de encerramento direto nos scripts;
- mensagens ERROR visíveis nos três CLIs;
- status não zero em argumentos inválidos;
- ausência de traceback rotineiro no CLI Python;
- ajuda sem classificar a execução como falha.

Padrão para todas as fases futuras: [BA_ERROR_HANDLING_STANDARD.md](BA_ERROR_HANDLING_STANDARD.md). A CI desta revisão ainda deve ser confirmada no HEAD final da PR #5.
