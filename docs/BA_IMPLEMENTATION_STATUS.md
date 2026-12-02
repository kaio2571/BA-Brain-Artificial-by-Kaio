# BA — Estado de Implementação e Evidências

**Atualizado em:** 2026-12-02  
**Finalidade:** registrar o estado verificável do projeto, separando arquitetura-alvo, implementação, validação e integração.  
**Regra:** branches e PRs não equivalem a código integrado na `main`. Resultados de CI não substituem validação física no hardware-alvo.


## Snapshot atual e evidências do fork Kaio (2026-12-02)

Esta seção é a fonte operacional do estado integrado. As seções numeradas seguintes preservam o histórico da origem e do desenvolvimento anterior; não substituem o estado atual da `main`.

### Linha principal e integrações confirmadas

- Base da `main` após o merge da PR #10: `da3bee6be14eed954daf8fc0cb1149d414ae7b65`.
- PR #2 — BA Core / Phase 5.3: merged.
- PR #3 — K.BA Runtime 0.5: merged.
- PR #4 — Bridge tipado BA Core ↔ K.BA: merged.
- PR #5 — Gate C Runner 0.1 e suíte de validação: merged, merge commit `9668040d5440e56af63c35c06161fe7676fb2cda`.
- PR #6 — K.BA Execution Ledger 0.1: merged, merge commit `489311318032904a9a9150bd7ff2b41206e2e154`.
- PR #9 — K.BA Execution Ledger 0.2: merged, merge commit `2429018c3d221a15ad28798b180ecd94d1fa48cc`.
- PR #10 — K.BA Adaptive Middleware v0.1: merged, merge commit `da3bee6be14eed954daf8fc0cb1149d414ae7b65`.
- PR #7 contém a consolidação documental anterior; PR #8 foi fechada sem merge. A PR #1 de proveniência continua separada e ainda não altera a baseline de código.

### K.BA Adaptive Middleware v0.1 — PR #10 integrada

- PR #10: [feat(kba): integrate governed adaptive middleware v0.1](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/pull/10), merged.
- Branch original: `feat/adaptive-middleware-governed-v0.1`; HEAD auditado `868b94e96308496ccbb24aa7b425ecaca79367ba`.
- Guardian v0.1: avaliação determinística Permit/Deny/RequireHuman; limites de recursos/duração; allow/deny rules; mutações exigem referências Fresh e uma `EvidenceAuthority` injetada; `Guardian::new` sem autoridade falha fechada para mutações; irreversíveis são negadas e privilegiadas exigem aprovação humana.
- Journal v0.1: domínio append-only separado do Execution Ledger no mesmo SQLite privado/lock; sequência e hash-chain próprias; paginação e verificação de integridade; migração de schema v1→v2.
- Lease Lifecycle v0.1: IDs, TTL, renovação e cancelamento cooperativo. Cada lease finita fornece ao adapter um `ExecutionControl` próprio com deadline; o controle do chamador é propagado como pai sem ser cancelado pela expiração da lease. A renovação atualiza o deadline compartilhado. A expiração do manager continua lazy, e a reserva permanece contabilizada até o handle ser descartado.
- Integração: `CognitiveRuntime::execute_governed_with_ledger` registra proposta/decisão, bloqueia deny/require-human antes do adapter, executa com leases TTL, registra concessão/liberação e persiste receipt no Ledger.
- Validação automatizada no HEAD `868b94e96308496ccbb24aa7b425ecaca79367ba`: Rust 1.75/stable, cliente Python, Bridge e License Policy — **todos success** conforme execução da PR #10. Esta é CI de software, não validação física. Validação no Zyphon: **NOT RUN / não aplicável**, pois a PR não alterou enforcement físico.
- Limites mantidos: não há verificador criptográfico de produção/gestão de chaves, UI de aprovação humana, persistência de leases ou enforcement físico; Host JSONL continua read-only.

### Candidata seguinte — Adaptive Evidence & Approval + Shadow Mode v0.1

- Branch: `feat/phase-5-7-governed-shadow-cycle-v0.1`, baseada na baseline `da3bee6be14eed954daf8fc0cb1149d414ae7b65`.
- Objetivo: conectar um relatório real `TemporalAdaptiveCycleProviderReport` da BA Core ao Bridge, Guardian e Journal sem executar adaptadores ou aplicar mudanças de recursos.
- Escopo da candidata: pisos de risco por tipo de ação e componente selecionado; contratos tipados para evidência e aprovação com escopo/política/validade; append atômico de lotes no Journal; preservação de ExecutionReport quando a gravação de auditoria pós-execução falhar; avaliação shadow com evidência sequenciada, CPU/RAM exigidos pela política e cgroup fresco.
- Gate Shadow: seis evidências críticas de admissão (CPU utilization, RAM used/capacity e cgroup current/hard/soft) exigidas exatamente uma vez, por provider/escopo/device, com frescor e sequência qualificados. Telemetria complementar (swap/PSI/RSS/storage) permanece no relatório sem ser promovida a evidência fresca.
- Entrada operacional: exemplo `ba-kba-bridge/examples/temporal_shadow_cycle_probe.rs` reutiliza providers Linux procfs/cgroup read-only, exige 18 parâmetros de política e grava apenas os eventos Shadow em Journal SQLite dentro de diretório privado 0700. Não chama executor, não cria Execution Ledger intent e não aplica alterações do sistema.
- Estado: implementação em branch, CI aprovada no HEAD `2450668b874a4333e8c8c47ad1284112cf807832`; fixtures paralelos do Journal agora criam diretórios temporários exclusivos com contador atômico e criação exclusiva. Validação física no Zyphon ainda não realizada. PR #11 permanece Draft e não foi integrada à `main`.
- Limites: EvidenceAuthority e HumanApprovalAuthority permanecem interfaces injetáveis; não há implementação criptográfica concreta, gestão de chaves ou UI de aprovação. Journal e Ledger continuam transações separadas; o batch do Journal só garante atomicidade dentro do próprio domínio. Eventos de renovação/expiração/cancelamento de leases e recuperação persistente continuam pendentes. Shadow Mode não executa adaptação nem prova benefício causal.

### K.BA Execution Ledger 0.2 — Host JSONL e cliente Python

- O Host passa a possuir uma instância/lock exclusivo do Ledger quando configurado por `KBA_EXECUTION_LEDGER_PATH`; sem configuração, continua funcional e as consultas retornam `ledger_not_configured`.
- O startup marca operações que ficaram em `executing` como `reconciliation_required`; não repete operações, não tenta inferir efeitos externos e não faz replay.
- O Host expõe apenas `ledger_get_operation`, `ledger_recovery_queue`, `ledger_list_events` e `ledger_verify_integrity`; a paginação é limitada a 100 itens.
- O cliente Python oferece métodos tipados correspondentes e configura o caminho apenas no processo Host filho, quando fornecido.
- Não há comando Host para executar adaptadores, iniciar/encerrar operações, ou reconciliar efeitos externos. A autoridade de reconciliação permanece no componente que verifica o sistema externo.
- Segurança de arquivos: o diretório final do banco, se ausente, é criado com modo Unix `0700`; diretórios existentes precisam já ser privados e nunca têm permissões alteradas automaticamente. Caminhos de banco/lock que apontem a symlinks ou hard links são recusados.
- A CI da PR #9 passou no HEAD `55dbe18f3937ddbec06cf782cf7e62ca20288709`: Rust 1.75, Rust stable, Python, Bridge e GPL-3.0-only. A CI cobre contratos automatizados; não substitui validação física no Zyphon, que não era parte deste escopo read-only.

### Gate C Runner 0.1 — software integrado; prova física delimitada

- O runner e a suíte de validação foram incorporados à `main` pela PR #5.
- A prova física reportada no Zyphon foi executada no commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, no escopo systemd `ba-gate-c-20261202-071934.scope`.
- Limites confirmados nesse ensaio: `MemoryHigh=3 GiB`, `MemoryMax=4 GiB`, `MemorySwapMax=0`.
- A alocação mmap de 16 MiB foi contabilizada integralmente; após liberação, `memory.current` retornou ao baseline; contadores OOM não aumentaram.
- A evidência valida somente esse ensaio/commit e cenário cgroup v2. Não demonstra enforcement geral do Bridge, controle de CPU/GPU, leases físicos ou validação física de todo o HEAD atual.

### Estado arquitetural e próximos limites

- BA Core continua responsável pelo substrato, sinais, topologia, observações, metabolismo, homeostase e alostase.
- K.BA continua sendo runtime operacional separado; Bridge tipado não duplica providers, relógios ou controladores.
- NeuralDNA, NeuralStem e BACKBONE permanecem pilares independentes: não são substituídos por `KbaMemoryStore` ou Execution Ledger.
- Guardian/Journal/leases integrados e o primeiro ciclo adaptativo controlado ainda são etapas posteriores.
- Permanecem fora do escopo do Ledger 0.2 a execução de adaptadores pelo Host, reconciliação remota de efeitos externos e enforcement físico.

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

A linha atual deste fork utiliza GPL-3.0-only para materiais originais sob controle do titular, preservando a atribuição e os avisos do projeto. Dependências, modelos, pesos, datasets, ferramentas e demais conteúdos de terceiros continuam regidos pelos seus próprios termos. A CI pós-merge da política de licença passou no HEAD `489311318032904a9a9150bd7ff2b41206e2e154` (run `46869063564`).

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
2. **Ledger:** Execution Ledger 0.1 e Host/Python 0.2 estão integrados. A API Host permanece read-only, exceto pela recuperação conservadora no startup; a transação SQLite não torna efeitos externos atômicos e operações incertas continuam exigindo reconciliação autoritativa.
3. **Restart:** os guards de epoch/sequência do Bridge não sobrevivem por si próprios ao restart; a nova época da fonte deve ser confirmada externamente.
4. **Relatório alostático:** o relatório preserva avaliação temporal do feedback, mas ainda precisamos demonstrar proveniência ponta a ponta no ciclo integrado e no histórico durável.
5. **Ciclo operacional:** percepção, Self-Model, orçamento, alostase, planejamento, execução e feedback ainda precisam ser exercitados como uma única trajetória controlada.

A existência de CI verde comprova os contratos testados no commit indicado; não comprova comportamento físico no Zyphon nem autonomia operacional.

## 7. Próximo trabalho técnico — Guardian, Journal e leases

O Ledger 0.2 fechou a lacuna de consulta Host JSONL/Python. A próxima fase deve integrar Guardian, Journal e leases como contratos distintos, sem fundir memória cognitiva, registro operacional e desenvolvimento/hereditariedade.

1. **Guardian:** formalizar autoridade, políticas, pré-condições, risco, orçamento, negação e necessidade de aprovação humana. O Host JSONL não deve herdar autoridade de execução por existir uma API de consulta.
2. **Journal:** definir eventos operacionais append-only e proveniência ponta a ponta, sem duplicar o hash-chain e os receipts do Execution Ledger. O Journal deve registrar decisões e evidências em seu domínio; o Ledger continua registrando intenção/resultado de execução.
3. **Leases:** integrar admissão lógica e ciclo de vida com Guardian/Runtime; provar expiração, concorrência, cancelamento, restart e recuperação. Não promover leases lógicos a cgroups/quota física sem executor separado, gate de segurança e validação no host.
4. **Reconciliação:** definir autoridade externa que verifica o efeito real, produz receipt e autoriza resolução; referência de evidência isolada não é prova. Não expor mutações de reconciliação genéricas pelo Host.
5. **Ciclo adaptativo:** somente após contratos anteriores, exercitar percepção → Self-Model → metabolismo → decisão autorizada → execução controlada → avaliação → feedback, com checkpoints, budget, rollback e verificador independente.
6. **Desenvolvimento em paralelo:** NeuralDNA, NeuralStem e BACKBONE continuam trilhas independentes, com contratos, proveniência, versionamento, validação e critérios de promoção próprios.

Critérios de saída: testes de contrato positivos/negativos, CI no SHA exato, revisão do diff, política de recuperação após crash, evidência de que nenhuma operação de risco ultrapassa Guardian e demonstração de rollback/reversibilidade. Validação física é exigida somente para mudanças que efetivamente alterem contratos de enforcement físico.

## 8. Regra de atualização

Após cada entrega, registrar branch e SHA exatos, arquivos alterados, testes realmente executados, workflows, resultados, limitações, estado das PRs e próximo passo. A base de código da `main` após a PR #9 é `2429018c3d221a15ad28798b180ecd94d1fa48cc`; a PR #7 consolida esta documentação. PRs #2–#6 e #9 estão merged. A próxima etapa arquitetural é Guardian/Journal/leases, seguida do primeiro ciclo adaptativo controlado. Distinguir sempre CI, teste sintético, replay, experimento no host e capacidade operacional integrada.


## Atualização de continuidade — Gate C e Ledger 0.1/0.2 integrados (2026-12-02)

O Gate C Runner 0.1 foi integrado pela PR #5 (merge commit `9668040d5440e56af63c35c06161fe7676fb2cda`). A evidência física no Zyphon pertence ao SHA `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4` e ao ensaio delimitado de 16 MiB; não deve ser generalizada.

O K.BA Execution Ledger 0.1 foi integrado pela PR #6 (merge commit `489311318032904a9a9150bd7ff2b41206e2e154`). O caminho Rust `execute_with_ledger` persiste intenção/receipt, hash encadeado, lock exclusivo e recuperação conservadora após crash.

O K.BA Execution Ledger 0.2 foi integrado pela PR #9 (merge commit/base de código `2429018c3d221a15ad28798b180ecd94d1fa48cc`). O Host JSONL e o cliente Python oferecem consultas read-only e verificação de integridade; o Host mantém o lock e marca operações interrompidas como `reconciliation_required` no startup, sem replay. A política de diretórios privados evita chmod de diretórios existentes e recusa symlinks/hard links nos caminhos do banco/lock.

## Continuidade — padrão transversal de erros (2026-12-02)

Na PR #5 (merged), os entrypoints Bash do Gate C e da suíte foram refatorados para retornar status pela função principal e imprimir erros padronizados, sem chamadas diretas a `exit`. O CLI Python do probe centraliza os erros no limite de comando e não chama diretamente `sys.exit`/SystemExit; exceções tipadas permanecem disponíveis aos consumidores da biblioteca. A CI preserva status não zero quando os comandos falham.

Os testes adicionais verificam:
- ausência de encerramento direto nos scripts;
- mensagens ERROR visíveis nos três CLIs;
- status não zero em argumentos inválidos;
- ausência de traceback rotineiro no CLI Python;
- ajuda sem classificar a execução como falha.

Padrão para todas as fases futuras: [BA_ERROR_HANDLING_STANDARD.md](BA_ERROR_HANDLING_STANDARD.md). A PR #5 foi integrada; os checks pós-merge do HEAD `4893113` também passaram.
