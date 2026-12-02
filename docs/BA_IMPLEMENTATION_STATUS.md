# BA — Estado de Implementação e Evidências

**Atualizado em:** 2026-12-02  
**Finalidade:** registrar o estado verificável do projeto, separando arquitetura-alvo, implementação, validação e integração.  
**Regra:** branches e PRs não equivalem a código integrado na `main`. Resultados de CI não substituem validação física no hardware-alvo.


## Snapshot atual e evidências do fork Kaio (2026-12-02)

Esta seção é a fonte operacional atual. As seções numeradas seguintes preservam o histórico da origem e do desenvolvimento anterior; não substituem o estado da `main`.

### Linha principal e integrações confirmadas

- HEAD da `main`: `489311318032904a9a9150bd7ff2b41206e2e154` — merge da PR #6.
- PR #2 — BA Core / Phase 5.3: merged.
- PR #3 — K.BA Runtime 0.5: merged.
- PR #4 — Bridge tipado BA Core ↔ K.BA: merged.
- PR #5 — Gate C Runner 0.1 e suíte de validação: merged, merge commit `9668040d5440e56af63c35c06161fe7676fb2cda`.
- PR #6 — K.BA Execution Ledger 0.1: merged, merge commit `489311318032904a9a9150bd7ff2b41206e2e154`.

### CI pós-merge no HEAD exato

Os seis check-runs associados ao SHA `489311318032904a9a9150bd7ff2b41206e2e154` estão `completed/success`, cobrindo os três workflows (o workflow de licença foi executado nos eventos `push` e `pull_request`):

- Bridge / BA Core — [run 46869063362](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46869063362).
- K.BA Runtime, Rust 1.75.0, Rust stable e cliente Python — [run 46869063596](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46869063596).
- License Policy — [run 46869063564](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46869063564).

Isso confirma os checks executados nesse snapshot; não equivale a validação física ou aprovação irrestrita do sistema.

### Gate C Runner 0.1 — software integrado; prova física delimitada

- O runner e a suíte de validação foram incorporados à `main` pela PR #5.
- A prova física reportada no Zyphon foi executada no commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, no escopo systemd `ba-gate-c-20261202-071934.scope`.
- Limites confirmados nesse ensaio: `MemoryHigh=3 GiB`, `MemoryMax=4 GiB`, `MemorySwapMax=0`.
- A alocação mmap de 16 MiB foi contabilizada integralmente; após liberação, `memory.current` retornou ao baseline; contadores OOM não aumentaram.
- A evidência valida somente esse ensaio/commit e cenário cgroup v2. Não demonstra enforcement geral do Bridge, controle de CPU/GPU, leases físicos ou validação física de todo o HEAD `4893113`.

### K.BA Execution Ledger 0.1 — integrado com fronteira explícita

- O Ledger operacional SQLite está em `kba/src/execution_ledger.rs`, separado da memória cognitiva `KbaMemoryStore`.
- `CognitiveRuntime::execute_with_ledger` persiste intenção e marcador `executing` antes do adaptador, e receipt depois do resultado.
- Eventos são append-only com hash encadeado; intenção/receipt usam SHA-256; lock exclusivo impede dois processos de possuir o mesmo banco.
- Recuperação de operações interrompidas leva `executing` a `reconciliation_required`; não existe replay automático. Reconciliação exige consulta externa autoritativa, receipt e referência de evidência.
- Metadados não devem conter prompts, payloads, documentos, credenciais ou texto livre.

### Lacuna atual de integração — próxima etapa

- `kba/src/host.rs` ainda não define comandos Host JSONL para consultar ou administrar o Ledger.
- `kba_bridge/client.py` ainda não oferece métodos de Ledger.
- O Host atual não mantém uma instância persistente de `ExecutionLedger`; a integração 0.1 cobre o caminho Rust do Runtime, não a interface Host/Python.
- Não introduzir execução de adaptadores pelo JSONL nesta próxima fatia. Primeiro, desenhar e testar uma superfície de consulta/integridade: operação por ID, fila de recuperação, eventos e `verify_integrity`, com ausência de banco explicitamente tratada.
- Comandos mutáveis de recuperação/reconciliação devem permanecer fora da API inicial até existir contrato específico de autoridade, evidência externa e confirmação.

### Estado arquitetural preservado

- BA Core continua responsável pelo substrato, sinais, topologia, observações, metabolismo, homeostase e alostase.
- K.BA continua sendo runtime operacional separado; Bridge tipado não duplica providers, relógios ou controladores.
- NeuralDNA, NeuralStem e BACKBONE permanecem pilares independentes: não são substituídos por `KbaMemoryStore` ou Execution Ledger.
- Guardian/Journal/leases integrados e o primeiro ciclo adaptativo controlado ainda são etapas posteriores.
- A PR #1 continua Draft sobre um baseline antigo e contém uma descrição de integração superada pelas PRs #2–#6; não deve ser mesclada sem reconciliação documental.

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
2. **Ledger:** o Execution Ledger 0.1 já foi integrado e testado na CI. O gap atual é sua exposição segura pelo Host JSONL/cliente Python; a transação SQLite não torna efeitos externos atômicos e operações incertas continuam exigindo reconciliação autoritativa.
3. **Restart:** os guards de epoch/sequência do Bridge não sobrevivem por si próprios ao restart; a nova época da fonte deve ser confirmada externamente.
4. **Relatório alostático:** o relatório preserva avaliação temporal do feedback, mas ainda precisamos demonstrar proveniência ponta a ponta no ciclo integrado e no histórico durável.
5. **Ciclo operacional:** percepção, Self-Model, orçamento, alostase, planejamento, execução e feedback ainda precisam ser exercitados como uma única trajetória controlada.

A existência de CI verde comprova os contratos testados no commit indicado; não comprova comportamento físico no Zyphon nem autonomia operacional.

## 7. Próximo trabalho técnico — K.BA Execution Ledger 0.2

A próxima fatia deve fechar a lacuna entre o Ledger 0.1 já integrado no caminho Rust e os consumidores Host/Python, sem abrir prematuramente execução de adaptadores pela interface.

1. **Contrato de propriedade do Ledger:** definir como o Host recebe um caminho explícito e seguro, mantém uma única instância/lock durante a vida do processo e informa estado `not_configured` sem criar banco silenciosamente em local implícito.
2. **Superfície inicialmente read-only:** expor consulta por `operation_id`, fila de recuperação, leitura de eventos e verificação de integridade. Limitar resultados, validar identificadores, preservar códigos de erro e não vazar payload bruto.
3. **Cliente Python:** incluir métodos tipados equivalentes, preservando request_id, timeout, correlação e limites de 4 MiB.
4. **Testes de contrato:** Host sem Ledger configurado, Ledger ausente/inicializado, operação inexistente, banco bloqueado por outro processo, corrupção/integridade, filas vazias, evento inexistente e erro de protocolo.
5. **Recuperação:** não executar `recover_interrupted` nem `resolve_reconciliation` por comandos genéricos nesta fatia. Definir política de startup/restart e autoridade de reconciliação antes de expor mutações.
6. **Não objetivo:** não incluir comando JSONL para executar adaptadores, chamadas externas, escrita em cgroups, controle de CPU/GPU ou alteração do sistema operacional.

Depois da integração Host/Python, avançar Guardian, Journal e leases como contratos separados, e só então desenhar o primeiro ciclo adaptativo operacional controlado. NeuralDNA, NeuralStem e BACKBONE continuam em trilhas próprias, com contratos, proveniência, versionamento e validação independentes.

## 8. Regra de atualização

Após cada entrega, registrar branch e SHA exatos, arquivos alterados, testes realmente executados, workflows, resultados, limitações, estado das PRs e próximo passo. No snapshot atual, a `main` está em `489311318032904a9a9150bd7ff2b41206e2e154`, com PRs #2–#6 merged e CI pós-merge aprovada. A próxima etapa indicada é K.BA Ledger 0.2 (Host JSONL/Python read-only), seguida por Guardian/Journal/leases e pelo primeiro ciclo adaptativo controlado. Distinguir sempre CI, teste sintético, replay, experimento no host e capacidade operacional integrada.


## Atualização de continuidade — integrações PR #5 e PR #6 (2026-12-02)

O Gate C Runner 0.1 foi integrado pela PR #5 (merge commit `9668040d5440e56af63c35c06161fe7676fb2cda`). A evidência física no Zyphon pertence ao SHA `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4` e ao ensaio delimitado de 16 MiB; não deve ser generalizada para outros limites, executores ou recursos.

O K.BA Execution Ledger 0.1 foi integrado pela PR #6 (merge commit/HEAD `489311318032904a9a9150bd7ff2b41206e2e154`). O caminho Rust `execute_with_ledger` está disponível e a recuperação conservadora por crash foi testada em subprocesso na CI. O Host JSONL e o cliente Python ainda não expõem operações do Ledger; este é o próximo gap de integração.

## Continuidade — padrão transversal de erros (2026-12-02)

Na PR #5 (merged), os entrypoints Bash do Gate C e da suíte foram refatorados para retornar status pela função principal e imprimir erros padronizados, sem chamadas diretas a `exit`. O CLI Python do probe centraliza os erros no limite de comando e não chama diretamente `sys.exit`/SystemExit; exceções tipadas permanecem disponíveis aos consumidores da biblioteca. A CI preserva status não zero quando os comandos falham.

Os testes adicionais verificam:
- ausência de encerramento direto nos scripts;
- mensagens ERROR visíveis nos três CLIs;
- status não zero em argumentos inválidos;
- ausência de traceback rotineiro no CLI Python;
- ajuda sem classificar a execução como falha.

Padrão para todas as fases futuras: [BA_ERROR_HANDLING_STANDARD.md](BA_ERROR_HANDLING_STANDARD.md). A PR #5 foi integrada; os checks pós-merge do HEAD `4893113` também passaram.
