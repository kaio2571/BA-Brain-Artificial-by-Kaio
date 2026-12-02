# BA — Roadmap Evolutivo

**Status:** roadmap arquitetural; fases futuras são objetivos, não funcionalidades concluídas.  
**Documento complementar:** [Diretriz Mestra e Visão do Organismo](BA_MASTER_VISION.md).

## Princípio de execução

Priorizar fundamentos integrados, observáveis e reversíveis. Cada fase precisa de contratos, testes determinísticos, evidências, documentação e critérios de saída. Fases podem se sobrepor quando isso não comprometer a integridade dos contratos.

## Estado integrado e próxima sequência (2026-12-02)

**Base confirmada:** `main` em `da3bee6be14eed954daf8fc0cb1149d414ae7b65`, merge commit da PR #10. PRs #2–#6, #9 e #10 estão merged; a PR #7 entregou a sincronização documental anterior. A PR #1 de proveniência permanece separada e não deve ser confundida com integrações de código.

**Gate C:** código do runner integrado pela PR #5; prova física no Zyphon limitada ao SHA `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, ensaio 16 MiB em cgroup v2, `MemoryHigh=3 GiB`, `MemoryMax=4 GiB`, swap zero, memória retornou ao baseline e contadores OOM sem incremento. Não comprova enforcement geral nem valida o HEAD atual.

**Execution Ledger 0.2:** integrado pela PR #9. Host JSONL e cliente Python expõem consulta por operação, fila de recuperação, eventos e integridade, com paginação limitada a 100. Startup transforma operações `executing` remanescentes em `reconciliation_required`, sem replay. Não existem comandos Host para executar adaptadores ou resolver reconciliação externa. Banco deve ficar em diretório dedicado e privado; diretórios existentes não são chmodados automaticamente, e symlinks/hard links são recusados.

**Middleware Adaptativo v0.1 — PR #10 merged:** HEAD auditado `868b94e96308496ccbb24aa7b425ecaca79367ba`; merge commit `da3bee6be14eed954daf8fc0cb1149d414ae7b65`. Integra Guardian, Decision Journal e Lease Lifecycle ao caminho `CognitiveRuntime::execute_governed_with_ledger`. CI de Rust 1.75/stable, cliente Python, Bridge e License Policy passou no HEAD exato. Guardian mantém decisão fail-closed; Journal tem sequência/hash-chain independente e eventos append-only; leases TTL isolam o deadline por handle e retêm a reserva até liberação. A entrega não incluiu autoridade criptográfica de produção, UI de aprovação humana, persistência de leases, enforcement físico ou prova no Zyphon. Ver [K.BA Adaptive Middleware v0.1](KBA_ADAPTIVE_MIDDLEWARE_V0.1.md).

**Candidata seguinte — Adaptive Evidence & Approval + Shadow Mode v0.1:** branch `feat/phase-5-7-governed-shadow-cycle-v0.1`, baseada no merge commit da PR #10. O objetivo é fechar a ligação `TemporalAdaptiveCycleProviderReport` → Bridge → Guardian → Journal sem executar adaptadores nem aplicar alterações de recursos. A branch também inclui um probe Linux somente leitura no crate Bridge que coleta procfs/cgroup, executa o ciclo e persiste o recibo Shadow no Journal privado; a execução física desse probe no Zyphon ainda não foi realizada. O escopo inclui risco mínimo derivado dos componentes selecionados, contratos tipados para evidência/aprovação, append atômico de lotes do Journal e registro do resultado do ciclo em Shadow Mode. O gate de evidência exige as seis entradas essenciais de CPU/RAM/cgroup exatamente uma vez e qualificadas; telemetria complementar mantém sua avaliação própria sem bloquear indevidamente o ciclo. A autoridade concreta de assinatura/chaves, persistência/reconciliação de leases e validação física continuam gates posteriores. Validação automatizada: CI aprovada no HEAD `2450668b874a4333e8c8c47ad1284112cf807832` (Rust stable/1.75, Python, BA Core, Bridge, License Policy e Gate C safety contracts); testes paralelos do Journal usam diretórios de fixture exclusivos. Validação física no Zyphon e revisão para eventual merge continuam pendentes.

**Próxima sequência técnica:**
1. Validar o ciclo governado em Shadow Mode com evidência temporal sequenciada, CPU/RAM exigidos pela política, orçamento cgroup fresco e Journal íntegro.
2. Implementar autoridade concreta para assinatura/emissor/validade/revogação e armazenamento seguro de chaves, além do fluxo operacional de aprovação humana.
3. Implementar reconciliação de Journal e Ledger após falhas entre transações e preservar explicitamente os resultados de efeitos externos.
4. Implementar eventos completos de renovação/expiração/cancelamento e política persistente de recuperação de leases, sem replay automático.
5. Após Shadow Mode e critérios independentes de saída, planejar um experimento reversível com baseline, limites reais, rollback e validação no Zyphon.
6. Continuar NeuralDNA, NeuralStem e BACKBONE como pilares independentes, com contratos, proveniência, versionamento e validação próprios.

## Linha de desenvolvimento

| Etapa | Objetivo | Critério de saída |
|---|---|---|
| Fundação do substrato | Telemetria, topologia, Self-Model e proveniência | Observações validadas, limites e incertezas explícitos |
| Metabolismo computacional | Orçamentos consultivos e custos de recursos | Cálculos reproduzíveis e sem intervenção implícita no SO |
| Regulação alostática | Feedback de recursos integrado ao controlador alostático | Escalas e estados validados, atomicidade e regressões cobertas |
| Regulação temporal | Frescor, sequência, persistência, histerese e recuperação gradual | Testes determinísticos de relógios, replay e transições |
| Ciclo adaptativo operacional | Percepção → modelo interno → decisão → ação autorizada → avaliação | Ciclo integrado, observável, limitado e reversível |
| Memória e aprendizagem | Memória episódica, semântica e consolidação | Retenção, recuperação, proveniência e avaliação de aprendizagem |
| Plasticidade funcional | Criação e especialização controlada de estratégias/componentes | Benefício demonstrado, rollback e isolamento |
| Plasticidade estrutural | Reorganização de estruturas internas | Migração segura, compatibilidade, recuperação e avaliação |
| Cognição integrada | Atenção, planejamento, metacognição e integração global | Avaliações reproduzíveis de capacidades integradas |
| Assistente contínuo | Comunicação natural, continuidade e interação contextual | Persistência e qualidade conversacional demonstradas sem confundir interface com organismo |
| Expansão do substrato | CPU/GPU/storage/rede/FPGA e múltiplos nós | Adaptadores validados por plataforma e políticas de segurança |
| Pesquisa de consciência computacional | Investigar teorias e critérios de consciência não biológica | Hipóteses, protocolos e resultados publicados internamente sem alegações não demonstradas |

## Fase técnica integrada: regulação temporal e integridade do feedback — Phase 5.3

**Estado verificável no fork em 2026-12-02:** a implementação da Phase 5.3 foi incorporada à `main` no commit `8d25a5946f09c4cb55f043ace7e3d157d6ac7c2b` por meio do PR #2. A CI pós-merge do próprio fork passou em Rust 1.75, Rust stable e License Policy ([BA Core run 46784364813](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46784364813); [License Policy run 46784364739](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46784364739)). O passo de probe Linux foi pulado nesse evento `push`; a validação física/temporal no host-alvo ainda precisa ser repetida no snapshot composto do fork. Evidências do repositório de origem não substituem essa execução.


### Objetivo

Garantir que a BA só utilize observações temporalmente válidas, que calcule intervalos de adaptação a partir de relógios com semântica conhecida e que preserve a origem temporal das decisões.

Esta etapa é uma dependência do ciclo adaptativo integrado. Não é um novo benchmark independente nem um subsistema de gerenciamento de hardware.

### Auditoria do estado atual

O código atual já preserva `clock_domain`, `monotonic_ticks`, `resolution_ns` e `freshness_limit_ms`, mas ainda há lacunas:

- Providers Linux usam `Instant` com origem local por provider e nomes de clock domain constantes.
- `monotonic_ticks` é preenchido com `Duration::as_nanos()`, mas a unidade não está formalizada no contrato.
- Alguns providers fixam `resolution_ns = Some(1)` sem consultar a resolução real; outros não informam resolução.
- Os providers Linux atuais deixam `freshness_limit_ms = None`.
- A validação rejeita campos inválidos e reconhece o status explícito `Stale`, mas não calcula a idade da observação em relação a um instante atual compatível.
- `AllostasisSystem` recebe `dt` do chamador; ainda não deriva nem valida o intervalo a partir de uma fonte temporal.

Essas limitações impedem tratar a telemetria atual como um fluxo temporal contínuo confiável sem uma camada adicional.

### Decisão de clocks para Linux

A BA deve utilizar relógios conforme a semântica exigida, não escolher um único relógio para todos os propósitos.

| Fonte | Uso pretendido | Semântica relevante |
|---|---|---|
| `CLOCK_BOOTTIME` | Frescor de observações e idade de dados | Monotônico e inclui tempo de suspensão |
| `CLOCK_MONOTONIC` | Intervalos do ciclo de controle ativo | Monotônico, não inclui suspensão |
| `CLOCK_MONOTONIC_RAW` | Benchmarks e medições que precisem evitar ajustes de frequência | Tempo bruto, não ajustado por NTP; não inclui suspensão |
| `CLOCK_REALTIME` / RTC | Horário civil e registro humano | Pode sofrer saltos; não usar para duração ou frescor |

Referência: [Linux clock_gettime(2)](https://www.man7.org/linux/man-pages/man2/clock_gettime.2.html).

Decisões de implementação:

1. Usar `CLOCK_BOOTTIME` para idade de telemetria quando disponível, para que uma suspensão do computador conte como tempo decorrido e possa tornar amostras antigas.
2. Usar `CLOCK_MONOTONIC` para calcular `dt` de um passo ativo do controlador. Após retomada, não aplicar de uma só vez um intervalo acumulado durante suspensão.
3. Reservar `CLOCK_MONOTONIC_RAW` para medições específicas em que a ausência de ajustes de frequência seja relevante; não torná-lo o relógio geral da BA.
4. Consultar a resolução real com `clock_getres`; não assumir resolução de 1 ns.
5. Formalizar `monotonic_ticks` em nanossegundos. `resolution_ns` descreve a resolução medida, não o fator de conversão dos ticks.
6. Identificar o domínio por fonte e época de boot, por exemplo incluindo o Linux boot ID. Não reutilizar um identificador constante se a origem dos ticks reinicia com o processo.
7. Providers que não compartilhem uma fonte temporal comparável devem manter domínios distintos. Nunca comparar ticks de domínios diferentes sem uma correlação validada.
8. Em plataformas sem equivalente a `CLOCK_BOOTTIME`, declarar a semântica de suspensão e falhar conservadoramente quando a idade não puder ser determinada.

### Contratos a desenvolver

**TemporalReference**
- clock domain e época;
- tick atual em nanossegundos;
- resolução medida;
- fonte e semântica de suspensão.

**TemporalAssessment**
- Fresh;
- Stale;
- Unknown;
- ClockDomainMismatch;
- FutureSample;
- ClockRegression;
- ReplayOrEpochMismatch;
- MissingFreshnessPolicy.

**FreshnessPolicy**
- limite máximo por métrica/provider;
- exigência de limite explícito para métricas críticas;
- comportamento fail-closed quando o limite ou a referência temporal estiverem ausentes.

**TemporalStep**
- `dt` calculado em domínio compatível;
- detecção de passo nulo, regressão e intervalo excessivo;
- rejeição de catch-up abrupto após suspensão;
- limite máximo por passo, sem ocultar lacunas temporais.

### Regulação, persistência e recuperação

A regulação de recursos deverá considerar:
- persistência da pressão antes de mudar de estado;
- limiares diferentes para entrar e sair de Pressure/Scarcity;
- histerese para evitar oscilação por ruído;
- redução imediata e conservadora diante de evidência inválida;
- recuperação gradual quando a evidência voltar a ser confiável;
- histórico do estado anterior, estado candidato e duração da condição;
- preservação de proveniência, política e avaliação temporal no relatório alostático.

A camada temporal não deve converter bytes em energia nem misturar unidades incompatíveis. Ela qualifica o tempo e a validade das evidências utilizadas pelos reguladores.

### Matriz mínima de testes

- amostra fresca e amostra expirada no mesmo domínio;
- timestamp futuro;
- regressão de contador monotônico;
- ticks iguais e resolução insuficiente;
- clock domain incompatível;
- mudança de boot ID/época e replay de snapshot antigo;
- limite de frescor ausente para métrica crítica;
- overflow na conversão de milissegundos para nanossegundos;
- suspensão/retomada e intervalo excessivo;
- pressão intermitente que não deve ativar adaptação;
- pressão persistente que deve ativar adaptação;
- recuperação com histerese e rampa gradual;
- Unknown/Stale bloqueando a adaptação opcional;
- falha em região posterior preservando atomicidade do sistema;
- relatório preservando a origem e o instante do feedback utilizado.

### Critérios de saída

A Phase 5.3 só estará validada quando:

1. a semântica de ticks, resolução e época estiver formalizada;
2. a idade real das observações for calculada em domínio compatível;
3. providers críticos tiverem política explícita de frescor;
4. suspensão, retomada, replay e regressão forem testados;
5. histerese, persistência e recuperação gradual forem reproduzíveis;
6. o relatório alostático preservar proveniência e decisão temporal;
7. CI e testes Linux no ambiente-alvo passarem;
8. nenhuma alteração de SO, cgroup, scheduler, firmware ou hardware ocorrer implicitamente.

### Integração após a regulação temporal

Validar um ciclo controlado e observável:

`Telemetria → Self-Model → Orçamento → Feedback → Regulador Temporal → Allostasis → Relatório → Memória de Experiência`

Inicialmente, o ciclo será explícito e acionado pelo chamador, sem daemon autônomo ou enforcement. A promoção para execução contínua exigirá critérios próprios de segurança, observabilidade e recuperação.

O benchmark será implementado como cenários, fixtures, replay e testes dentro da infraestrutura BA Core existente. Não criar um laboratório paralelo que duplique a arquitetura do organismo.


## Fundação integrada: K.BA Runtime 0.5 — integração operacional controlada

**Estado no fork:** integrada à `main` pela PR #3. Esta seção registra o escopo e os limites da fundação já incorporada; não representa uma fase ainda pendente.

### Objetivo

Integrar o runtime operacional K.BA como componente independente do BA Core. A BA Core permanece responsável pelo substrato desenvolvimental, percepção ambiental, metabolismo, Self-Model e regulação. O K.BA Runtime fornece contratos operacionais, planejamento, admissão, execução local por adaptadores registrados e persistência cognitiva delimitada. A comunicação entre as duas camadas será responsabilidade do Bridge tipado.

### Escopo da fundação

- Crate Rust independente `kba/`, compilável em Rust 1.75 e stable.
- Rede cognitiva adaptativa, capacidades e componentes tipados, planejamento heurístico explicitamente não probabilístico e orçamento lógico por vetor de recursos.
- Controle cooperativo de cancelamento/deadline e leases RAII para admissão concorrente limitada.
- Host local JSONL v2 com limite de 4 MiB por solicitação e protocolo isolado do stdout operacional.
- Cliente Python para ciclo de vida do host, correlação request/response e sincronização de estado.
- Memória SQLite local para snapshots da rede cognitiva e eventos de metadados, com transações, validação de hashes e permissões privadas.

### Limites explícitos desta etapa

- O host JSONL expõe saúde, sincronização/restauração, planejamento, feedback, inspeção e encerramento; não registra adaptadores de aplicação nem executa componentes por conta própria. A execução real via `ComponentExecutor` exige que o processo da aplicação registre o adaptador apropriado.
- O runtime não coleta telemetria física. `ResourceSnapshot` e `ResourceBudget` são fornecidos pelo chamador; até a integração Bridge, os valores não são prova do estado atual do host.
- Orçamentos e leases são reservas lógicas do runtime, não cgroups, quotas de kernel, limites físicos ou enforcement de CPU/GPU/NPU.
- A memória K.BA persiste a rede cognitiva e metadados de feedback; não substitui NeuralDNA, NeuralStem, BACKBONE ou o ledger de confiabilidade de execução.
- A recuperação de falhas de persistência cobre retry idempotente na mesma sessão, mas ainda existe uma janela de crash entre mutação no host e commit SQLite. A identificação idempotente também é limitada aos últimos 4096 registros e `validation_ref` não é autenticado pelo host. Novos `validation_ref` ficam limitados a 256 bytes e `notes` a 1.024 bytes para conter crescimento de memória. A durabilidade transacional independente deve ser tratada na etapa do Ledger.
- Adaptadores legados dependentes da aplicação maior, NAPA, NeuralMap, NeuralInjector e fluxos de aplicação não são importados nesta fundação.

### Ordem de dependências

1. **Concluído:** K.BA Runtime 0.5 integrado pela PR #3.
2. **Concluído:** Bridge tipado BA Core ↔ K.BA integrado pela PR #4, preservando proveniência, frescor, clock domain, sequência e atualização atômica do estado lógico.
3. **Concluído no software / validado fisicamente em escopo limitado:** Gate C Runner 0.1 integrado pela PR #5; o ensaio físico documentado no SHA `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4` não deve ser generalizado.
4. **Concluído:** Execution Ledger 0.1 integrado pela PR #6, com recuperação conservadora e testes após crash.
5. **Concluído:** K.BA Execution Ledger 0.2 integrado ao Host JSONL e cliente Python pela PR #9, com consultas read-only, paginação, verificação de integridade e recovery conservador no startup.
6. **Pendente:** Guardian/Journal/leases integrados e política de reconciliação externa; primeiro ciclo adaptativo controlado somente após esses contratos, sem promover reservas lógicas a enforcement físico.

### Critérios de saída

- CI exata do fork: Rust 1.75, Rust stable, Clippy, rustfmt, testes Rust, testes Python e License Policy.
- Revisão independente do diff e dos limites de confiança.
- Contratos BA Core/K.BA/Bridge sem duplicar relógios, provedores, orçamentos, controladores ou memórias.
- Testes Bridge para identidade do provider/cgroup, frescor, sequência monotônica, replay, atomicidade e redução/recuperação de orçamento.
- Ledger durável com falhas injetadas que demonstrem recuperação também após encerramento do processo.
- Gate C executado no host-alvo no SHA exato do runner; qualquer alteração relevante posterior no runner/contrato exige nova validação física.
- Nenhuma escrita implícita em cgroups/kernel, alteração de firmware/hardware ou execução privilegiada.

NeuralDNA, NeuralStem e BACKBONE permanecem partes centrais da arquitetura maior e não são absorvidos nem substituídos pelo armazenamento SQLite inicial da K.BA.


## Critérios de saída para cada fase

- especificação matemática e contratos antes de implementação;
- análise de variáveis, casos extremos e alternativas;
- testes unitários e integrados determinísticos;
- benchmarks quando houver alegação de desempenho;
- Clippy/format/lints e verificações de regressão pertinentes;
- nenhum efeito externo sem autorização;
- documentação e status sincronizados;
- commit e revisão identificáveis.

## Regra transversal — automação, simplicidade e tratamento de erros

Toda fase da BA deve nascer com testes automatizados e fluxos operacionais simples. Erros devem ser impressos com componente/etapa e causa, registrados no log e retornados ao chamador; componentes reutilizáveis não podem encerrar abruptamente o processo. Operações recuperáveis devem liberar recursos, marcar a tarefa como falha e permitir continuidade segura. A fronteira de CLI/CI preserva status não zero para que testes com falha nunca sejam classificados como sucesso.

Critérios obrigatórios:
- testes automatizados de sucesso, falha, regressão, mensagem e recuperação;
- reporter de erro consistente, sem duplicação ou stack trace por padrão;
- retorno de erro tipado em vez de encerramento interno do processo;
- status de falha propagado à automação no limite do comando;
- logs com SHA, etapa e evidência, sem conteúdo sensível.

Padrão detalhado: [BA_ERROR_HANDLING_STANDARD.md](BA_ERROR_HANDLING_STANDARD.md).

## Não objetivos implícitos

O roadmap não autoriza:
- escrita automática em cgroups ou outros controles do SO;
- execução privilegiada sem consentimento;
- alteração física de silício por software convencional;
- alegações de consciência subjetiva;
- autonomia irrestrita;
- promoção de protótipos a capacidades estáveis sem validação.


## Bridge tipado BA Core ↔ K.BA

**Estado:** integrado na `main` pela PR #4, merge commit `941b837fa5a6859c9f1a171c4edf451e459d568d`. CI pós-merge Bridge/K.BA/License Policy: 3/3 success. O Bridge permanece consultivo e não executa enforcement físico.

### Objetivo
Conectar o Self-Model/orçamento cgroup temporal do BA Core ao orçamento lógico do K.BA sem fundir propriedade de estado ou duplicar sensores, relógios, providers e controladores.

### Contrato implementado
- BA Core é a autoridade de observações, composição, clock domain, frescor, sequência e CgroupMemoryBudget.
- Bridge só aceita current/hard/soft temporalmente Fresh, sequenciadas e coerentes em identidade/provider/domain/tick.
- O coordenador possui o guard de sequência e o epoch; um refresh rejeitado não consome a sequência.
- A API pública agrupa os dados em ResourceRefreshInput; os helpers de admissão permanecem privados.
- Só reduz RAM do budget de trabalho opcional; não altera o snapshot ambiental nem infere CPU/GPU/NPU.
- Atualização do K.BA é atômica; falhas não alteram snapshot, budget, rede cognitiva ou guards.
- Lease manager cuja capacidade exceda o budget recém-instalado é rejeitada antes do planejamento.

### Validação de software
- Bridge/K.BA/BA Core: Rust 1.75, format, Clippy -D warnings e testes — success, PR run 46791161916.
- K.BA Runtime: Rust 1.75, stable e Python — success, PR run 46791161833.
- License Policy GPL-3.0-only — success, PR run 46791161822.
- Nove testes específicos do Bridge passaram.
- CI com fixtures sintéticas não é validação física no Zyphon.

### Não objetivos e sequência seguinte
Não inclui executor físico, mmap, Gate C, daemon, scheduler, cgroup write, kernel write ou enforcement. Não substitui NeuralDNA, NeuralStem, BACKBONE nem Execution Ledger.

Sequência atual: Gate C Runner 0.1 e Execution Ledger 0.1/0.2 já estão integrados pelas PRs #5, #6 e #9. O Host JSONL/cliente Python oferecem consultas read-only e recovery conservador no startup. O próximo gap arquitetural é integrar Guardian/Journal/leases e formalizar autoridade de reconciliação externa antes do primeiro ciclo adaptativo controlado.


## Continuidade de execução — Gate C e Ledger 0.1/0.2 integrados (2026-12-02)

**Base de código da `main` após PR #9:** `2429018c3d221a15ad28798b180ecd94d1fa48cc`.

A PR #5 integrou o Gate C Runner 0.1. O ensaio físico no Zyphon foi executado no SHA `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, com escopo systemd transitório, `MemoryHigh=3G`, `MemoryMax=4G`, `MemorySwapMax=0`, mmap de 16 MiB, confirmação de cobrança/liberação e ausência de incremento dos contadores OOM. A aprovação vale para esse ensaio delimitado, não para enforcement geral.

A PR #6 integrou Execution Ledger 0.1 ao caminho Rust `CognitiveRuntime::execute_with_ledger`. A PR #9 integrou o Ledger 0.2 ao Host JSONL/cliente Python: consultas read-only por operação, fila, eventos e integridade; paginação limitada; lock exclusivo; recovery conservador no startup. A CI pré-merge passou em Rust 1.75, Rust stable, Python, Bridge e GPL-3.0-only no HEAD `55dbe18f3937ddbec06cf782cf7e62ca20288709`.

Diretórios existentes não são alterados automaticamente; o diretório final ausente é criado em modo privado. Symlinks e hard links preexistentes nos caminhos de banco/lock são recusados. Não há replay, execução de adaptadores pelo Host nem comandos de reconciliação externa.

**Próxima implementação:** Guardian, Journal e leases com contratos e autoridades separados; depois, ciclo adaptativo controlado. NeuralDNA, NeuralStem e BACKBONE permanecem independentes da memória operacional SQLite e do Execution Ledger.
