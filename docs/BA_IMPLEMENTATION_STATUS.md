# BA — Estado de Implementação e Evidências

**Atualizado em:** 2026-12-03  
**Baseline da main:** `aaf29912285674ed8a39d487e3ecc67908ccfbe3` (PR #29 merged; probe ambiental sequencial integrado; execução física pendente).  
**Finalidade:** registrar estado integrado, protótipos, evidências e gates pendentes sem confundir implementação de software com validação física.  
**Regra:** PR/branch não é integração; CI não substitui execução no host-alvo; protótipo não é capacidade operacional.

## Snapshot atual — continuidade e frentes de desenvolvimento 45% (2026-12-03)

**Baseline da main:** `aaf29912285674ed8a39d487e3ecc67908ccfbe3`.  
**Regra de medição:** implementação integrada, CI e execução física são evidências diferentes. O gate de continuidade 35% permanece fechado no SHA de host anterior `392b425307ce0591e53f4d6d63792597405ebec6`; esta atualização não transfere aquele resultado físico para o baseline atual.

| Incremento | Estado na main | O que foi validado | O que permanece fora do escopo |
|---|---|---|---|
| P1/P2/P3 — PRs #16–#18 | Integrados | Archive versionado, persistência tipada e restore read-only de identidade/memória/Connectome/fenótipos | Restore não ativa estado nem promove candidato |
| EnvironmentalSeries v0.1 — PR #19 | Integrado | Agregação bounded de evidência Fresh e sequência Qualified por domínio | Sem coleta autônoma e sem controlador |
| Reconciliation/Lease Journal — PR #20 | Integrado | Reconciliação Archive/Journal e histórico durável de transições | Sem restauração de reservas/handles process-local |
| Crash injection — PR #25 | Integrado | Processo-filho aborta após as duas escritas e antes do COMMIT; após reopen, snapshot e evento não confirmados estão ausentes | Não é teste de perda de energia, falha do dispositivo ou corrupção física |
| EnvironmentalSeries checkpoint/archive — PR #26 | Integrado | Checkpoint v1, limites de 256 streams e até 4096 amostras/stream, origem/clock/sequence/freshness/estimativa preservados, restore validado e idempotência | Snapshot ambiental separado; não anexado ainda ao manifesto P2/P3 |
| Lease admission — PR #27 | Integrado | Grant durável antes do executor; falha de grant aborta a operação e mantém zero chamadas ao executor | Release não confirmado gera warning; reserva/handle não são reidratados após restart |
| DevelopmentProgram v0.1 — PR #28 | Integrado | DAG acíclico, pré-requisitos aprovados, fitness regional, evidências, revisão explícita e rollback | Sem genoma, hereditariedade, diferenciação, rewiring ou promoção do fenótipo ativo |
| Probe sequencial Zyphon — PR #29 | Integrado | Binário release, CLI help, runner pinado e sintaxe/safety CI | Não comprova coleta física real até ser executado no Zyphon |

### Testes e CI dos quatro incrementos

- **PR #25 — HEAD `351a2ae57630b54450eddabae7a32fedb855da6e`:** K.BA Rust 1.75 e stable, Bridge, shell/safety checks e License Policy aprovados. Os testes `crash_child_aborts_between_archive_and_journal_commit` e `archive_and_journal_recover_atomically_after_process_crash` passaram.
- **PR #26 — HEAD `317c6aafcd2705d8aac28825711d5c644fe6e358`:** BA Core Rust 1.75 e stable, Bridge/Clippy/testes e License Policy aprovados. Passaram os testes de checkpoint round-trip, rejeição de schema/sequence replay, limite de streams, Archive round-trip e idempotência.
- **PR #27 — HEAD `e39950759f818297993685ec2e4a733bcacdd05b`:** K.BA Rust 1.75 e stable, Bridge e License Policy aprovados. `governed_runtime_fails_closed_when_durable_lease_grant_cannot_be_recorded` confirmou falha fechada e executor sem chamadas.
- **PR #28 — HEAD `19a3d447a350c9e7ff68562f8a3e9b7204aa9a1b`:** BA Core Rust 1.75 e stable, Bridge e License Policy aprovados. Testes cobrem pré-requisitos, DAG, regressão da pior região, baseline stale, aprovação separada e rollback.

**CI pós-merge de `cd2d09a6`:** Bridge run `47110865960`, BA Core run `47110865989` e License Policy run `47110866101` concluíram com sucesso.

### Gate físico atual — EnvironmentalSeries no Zyphon

A PR #29 está integrada na main (`aaf29912285674ed8a39d487e3ecc67908ccfbe3`). O probe passou CI no HEAD pré-merge `79dbf15fe51d9d3633f8b08f80d9565b9f3640e6`: K.BA Rust 1.75/stable, BA Core, Bridge, Clippy, testes, build release `--help`, shell syntax, safety contracts e GPL-3.0-only. A execução física multi-amostra no Zyphon ainda não foi realizada. O probe:
1. reutiliza as mesmas instâncias de providers durante todas as coletas;
2. usa nova referência BOOTTIME por amostra e uma SequenceGuard contínua;
3. retém somente evidência Fresh, Qualified, finita e Measured/Estimated;
4. exige ao menos uma tendência no mesmo domínio de relógio;
5. persiste Archive + Journal e faz restore read-only;
6. declara explicitamente que não executou componente nem alterou recursos do host.

A CI do probe e o ensaio físico no Zyphon ainda precisam passar antes de declarar o marco 45% concluído. A validação física deve ser registrada no SHA exato fixado pelo runner, com log preservado em `~/Downloads` e Journal em diretório 0700.

**Estado de maturidade preservado:** NeuralDNA, NeuralStem e BACKBONE ainda não possuem genoma executável, hereditariedade ou diferenciação funcional; o DevelopmentProgram apenas coordena estágios, critérios e aprovação. O candidato aprovado não é promovido automaticamente. O ciclo adaptativo global, execução autônoma e integração GPU/energia também não são declarados concluídos.

Documento operacional: [BA EnvironmentalSeries — validação sequencial no Zyphon v0.1](BA_ENVIRONMENTAL_SERIES_ZYPHON_V0.1.md).  
Roadmap: [BA Roadmap Evolutivo](BA_ROADMAP.md).


## Snapshot integrado do fork Kaio

### Linha principal confirmada

- PR #2 — BA Core / Phase 5.3: merged.
- PR #3 — K.BA Runtime 0.5: merged.
- PR #4 — Bridge tipado BA Core ↔ K.BA: merged.
- PR #5 — Gate C Runner 0.1: merged.
- PR #6 — Execution Ledger 0.1: merged.
- PR #9 — Execution Ledger 0.2 / Host read-only API: merged.
- PR #10 — Adaptive Middleware v0.1: merged.
- PR #11 — Adaptive Evidence & Approval + Shadow Mode v0.1: merged.
- **PR #12 — Three-Front Integration v0.1: merged** em `00a3b446a3023f6e6d3be77b8ccfe9d89be38358`.
- PR #1 continua separada como proveniência documental. PR #8 foi fechada sem merge.

### PR #12 — três frentes evolutivas integradas

**Escopo incorporado:** `IntegratedAdaptiveLoop`, identidade/memória desenvolvimental, Connectome v0.1 e ligação transacional ao K.BA Journal.

**Frente A — ciclo adaptativo regional**
- Conecta SignalEcology, SignalReceptor, plasticidade fenotípica, Homeostasis e Allostasis.
- Allostasis conserva a propriedade única do alvo defendido; Homeostasis o recebe como entrada somente de leitura.
- Os subsistemas trabalham em candidatos clonados; uma falha downstream impede o commit parcial.
- Feedback de recursos qualificado escala a adaptação opcional; Scarcity/Unknown bloqueiam plasticidade/alostase opcional, preservando a correção homeostática.
- O caminho temporal utiliza o relógio ativo e só confirma o tick após sucesso integral.

**Frente B — identidade e memória desenvolvimental**
- Manifesto versionado exige referências independentes para NeuralDNA, NeuralStem e BACKBONE.
- `IndependentlyValidated` exige digest SHA-256 e referência de validação.
- Episódios vinculam identidade, ciclo Shadow de origem, tick, snapshots e avaliação.
- Bridge exige Shadow aceito, recibo do ciclo integrado correspondente e Journal íntegro; candidato e episódio são gravados em lote atômico.
- **Maturidade atual dos três pilares nos fixtures: `SpecificationOnly`.** A PR não implementa genoma, hereditariedade, diferenciação, linhagem mutável ou persistência desenvolvimental completa.
- A memória episódica do BA Core permanece in-memory; o Journal persiste metadados/proveniência, não o estado integral da memória e do connectome.

**Frente C — Connectome e plasticidade funcional**
- Grafo dirigido em camadas com validação de nós, conexões, direção e limites.
- Candidato versionado por ajuste supervisionado de pesos de saída, com treino e validação separados, erro médio e pior caso.
- Os estímulos de treino/validação não podem compartilhar o mesmo vetor de entrada.
- O candidato fica vinculado ao snapshot completo do connectome de origem, não apenas ao número de revisão.
- `AcceptedForReview` não promove o candidato; não há rewiring estrutural nem alteração do connectome ativo.

### Validação automatizada da PR #12

HEAD exato validado antes do merge: `d75797a60627a0d0971a020724b9b8872a1dea70`.

- BA Core — Rust stable e 1.75: format, Clippy e testes concluídos com sucesso; 303 testes de biblioteca e 4 testes de exemplo por toolchain.
- K.BA Runtime — Rust stable e 1.75: format, Clippy e testes concluídos com sucesso.
- Cliente Python / cognitive memory: success.
- Bridge — Rust 1.75: format, Clippy, testes de integração, shell syntax e Gate C safety contracts: success.
- GPL-3.0-only License Policy: success.

Execuções exatas:
- Bridge PR: [47013128974](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47013128974)
- BA Core PR: [47013128881](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47013128881)
- K.BA Runtime PR: [47013128906](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47013128906)
- License Policy PR: [47013128869](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47013128869)

Os workflows pós-merge foram disparados no merge commit `00a3b446a3023f6e6d3be77b8ccfe9d89be38358`; seus resultados devem ser registrados separadamente. Execuções pré-merge no HEAD exato não são rotuladas como CI pós-merge.

### Evidência física e limites operacionais

**Validação do novo tick integrado no Zyphon: NOT RUN.** A execução Shadow read-only reportada em 2026-12-02 antecede a inclusão do tick integrado desta PR e não comprova essa ligação. O passo Linux read-only de provider/alostase foi pulado nos workflows BA Core; testes em CI não substituem o host-alvo.

Após o merge, é necessário:
1. executar novamente `temporal_shadow_cycle_probe` no Zyphon com política explícita e Journal privado;
2. confirmar `integrated_cycle_recorded=true` e capturar o novo `shadow_cycle_id`;
3. executar `developmental_validation_probe` com esse ID no mesmo Journal;
4. preservar a saída física separada da série sintética baseline/pressão/recuperação.

A série do developmental probe continua sendo um fixture sintético controlado, não uma série de sensores físicos. O sinal proxy do tick integrado deriva da escala efetiva de adaptação; não é sensor bruto nem variável biológica calibrada.

### Limites transversais ainda ativos

- **Autoridade:** EvidenceAuthority e HumanApprovalAuthority ainda são contratos/injeções; assinatura concreta, key store, rotação/revogação e serviço/UI operacional de aprovação permanecem pendentes.
- **Journal/Ledger:** hash-chains e transações de Journal e Execution Ledger são domínios separados; reconciliação crash-safe entre eles permanece pendente.
- **Leases:** persistência/reconstrução após restart permanece pendente; nenhum replay automático.
- **Execução:** PR #12 não chama ComponentExecutor, não cria Execution Ledger intent, não aplica adaptação nem escreve em cgroups, kernel, scheduler, firmware ou hardware.
- **Ciclo contínuo:** ainda não existe loop contínuo operacional de percepção → Self-Model → metabolismo → decisão autorizada → execução → avaliação → feedback.
- **Desenvolvimento:** NeuralDNA, NeuralStem e BACKBONE continuam referências de especificação nesta versão; não declarar implementação nem hereditariedade.
- **Plasticidade:** não há promoção automática, rewiring estrutural ou seleção autônoma de especialistas.

## Incremento proposto — Freshness Coverage e Journal Reopen Recovery v0.2

**Branch:** `feat/temporal-memory-recovery-freshness-v0.2`. Este incremento está em revisão e ainda não é baseline integrada.

- O probe Shadow passa a declarar políticas de frescor para todas as métricas emitidas pelos providers Linux usados neste ciclo: CPU, RAM (used/capacity/available/free), I/O de armazenamento, RSS de processo, métricas de memória/swap cgroup e pressão PSI de sistema/cgroup.
- O recibo do ciclo integrado passa a persistir e imprimir, separadamente, alvo defendido antes, alvo desejado, alvo defendido depois, variação efetiva e memória de persistência Allostasis. Isso evita comparar o ciclo temporal de recursos com o ciclo integrado como se fossem a mesma atualização.
- O developmental probe fecha e reabre o SQLite Ledger, verifica novamente as cadeias de integridade e procura o evento do episódio recuperado por paginação. A saída identifica explicitamente esse escopo como close/reopen, não como crash/power-loss injection.
- O Journal continua armazenando metadados e proveniência; o estado integral de `DevelopmentalMemory`, do Connectome e dos fenótipos não é serializado por este incremento.
- Recuperação após crash abrupto, reconciliação Journal ↔ Execution Ledger e replay prevention continuam pendentes. Não habilitar executor nem mutação de hardware.

Critérios de revisão: Rust 1.75 e stable, fmt, Clippy, testes BA Core/K.BA/Bridge, validação de limites de metadados, e CI GPL-3.0-only. A validação no Zyphon deve confirmar que as observações Linux com política declarada deixam de retornar `MissingFreshnessPolicy` e que o recibo Allostasis é internamente correlacionável.

## Próxima sequência técnica

1. Repetir no Zyphon a validação Shadow integrada e o developmental probe conforme os gates acima.
2. Desenvolver coletas reais repetidas no mesmo ciclo temporal, preservando relógios, sequências, frescor, histerese e proveniência.
3. Reconciliar Journal ↔ Execution Ledger com recuperação após crash e sem replay automático.
4. Implementar autoridade criptográfica concreta e aprovação humana operacional antes de qualquer executor adaptativo.
5. Avaliar seletivamente as linhas upstream do Durable Feedback Ledger e do executor físico delimitado; não importá-las como cadeias cumulativas sem reconciliação arquitetural.
6. Avançar NeuralDNA, NeuralStem e BACKBONE por gates independentes de identidade, memória, adaptação local, homeostase, recuperação e avaliação de linhagem.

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


## Snapshot atual — 2026-12-03

- **main:** `0c93d37a525e82c93556d92d5e7b5a0ca28b58f2`.
- **PR #14:** merged por squash. Freshness coverage ampliada; recibo Allostasis mais auditável; Journal close/reopen e recuperação do episódio verificados pelo probe. Isso não comprova crash/power-loss recovery.
- **CI pré-merge do HEAD `03b750efccd8d9dc1c124bd7721d434f525fe5aa`:** GPL-3.0-only PASS; K.BA Rust 1.75/stable PASS; Python client/cognitive memory PASS; Bridge Rust 1.75 fmt/Clippy/testes e safety contracts PASS.
- **CI pós-merge no commit `0c93d37`:** PASS — License Policy, K.BA Runtime (Rust 1.75/stable e Python) e BA Core ↔ K.BA Bridge (fmt, Clippy, testes e safety contracts).
- **Zyphon:** execução física do novo snapshot NOT RUN; será realizada depois dos incrementos de software.

### Próxima arquitetura — persistência integrada do estado do organismo

Proposta registrada em [BA_PERSISTENT_ORGANISM_STATE_V0.1.md](BA_PERSISTENT_ORGANISM_STATE_V0.1.md). A lacuna central é que o Journal registra eventos e proveniência, mas não persiste o estado integral de DevelopmentalMemory, Connectome e fenótipos. A proposta define quatro responsabilidades: BA Core (semântica do estado), K.BA Execution Ledger (ciclo operacional), Decision Journal (eventos/governança) e Developmental Snapshot Archive (snapshots versionados e endereçados por conteúdo).

A primeira implementação deverá preservar a independência das crates e oferecer uma operação transacional única para snapshot + lote de eventos Journal, com SHA-256, schema explícito, idempotência e falha fechada. A restauração será inicialmente read-only; não haverá promoção de fenótipo, hereditariedade, rewiring, executor ou mutação do host. A maturidade de NeuralDNA, NeuralStem e BACKBONE permanece independente e `SpecificationOnly` nos fixtures.


## P1 — Developmental Snapshot Archive (branch de implementação)

- **Branch:** `feat/ba-developmental-snapshot-archive-v0.1-impl`.
- **Escopo:** K.BA schema v3 (migração v1/v2→v3), armazenamento append-only de snapshots opacos, digest SHA-256, hash-chain, idempotência e escrita atômica de snapshot + eventos Journal correlacionados.
- **Testes adicionados:** round-trip/reopen, idempotência sem duplicar Journal, conflito de ID, identidade do pai, falha injetada entre append Journal e insert do snapshot, correlação obrigatória, adulteração do payload, triggers append-only e migração v1/v2→v3.
- **CI:** pendente no momento deste registro. Não declarar P1 validado até todos os workflows passarem no HEAD exato.
- **Limites:** Bridge ainda não persiste DTOs BA; não há restore de DevelopmentalMemory/Connectome, reconciliação global nem validação física no Zyphon.


## P2 — Bridge tipado do estado do organismo (branch de implementação)

- **Branch:** `feat/ba-organism-state-bridge-v0.1`.
- **API:** `persist_organism_state` valida identidade, episódios, Connectome, candidato e fenótipos; serializa DTOs JSON determinísticos; grava identidade, memória, Connectome ativo/candidato e fenótipos no Archive; publica o manifesto por último.
- **Proveniência:** exige os eventos de Shadow aceito, ciclo integrado, avaliação de candidato e episódio registrado, em ordem de sequência, antes de persistir a memória.
- **Ancestralidade:** o manifesto pode apontar para manifesto pai compatível do mesmo organismo. O candidato é comparado ao snapshot-base exato, não apenas ao número de revisão.
- **Limites:** 8 MiB por artefato, 32 MiB por captura. Body topology, environment, metabolismo e temporal evidence ainda são refs nulas. Restore permanece P3.
- **Segurança:** nenhum fenótipo promovido, nenhuma hereditariedade/rewiring, executor ou mutação do host. Falhas parciais devolvem receipts dos snapshots já gravados; nada é apagado automaticamente.
- **CI:** pendente no HEAD desta branch; não declarar P2 validado até os workflows passarem.


## Conformidade de fronteira — P2

O snapshot adapter é interno ao Bridge BA Core ↔ K.BA e não expõe operação de escrita no Browser–Repository Bridge Protocol v0. O broker externo permanece read-only conforme ADR-0003. CI, quando aprovado, comprova somente os jobs/testes executados; AIVP independente, sandbox, runner atestado e Completion Gate permanecem não integrados.
