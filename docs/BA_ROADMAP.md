# BA — Roadmap Evolutivo

**Status:** roadmap arquitetural; fases futuras são objetivos, não funcionalidades concluídas.  
**Documento complementar:** [Diretriz Mestra e Visão do Organismo](BA_MASTER_VISION.md).

## Princípio de execução

Priorizar fundamentos integrados, observáveis e reversíveis. Cada fase precisa de contratos, testes determinísticos, evidências, documentação e critérios de saída. Fases podem se sobrepor quando isso não comprometer a integridade dos contratos.

## Estado integrado e sequência ativa (2026-12-03)

**Baseline atual da `main`:** `6bdba28662e108f3e6b72871a09951681b1acae0`. As PRs #18, #19 e #20 foram integradas depois da base P2 `2cf18c2adddb879cf128c563548e9f6fcacba0a4`. A integração anterior das três frentes cognitivas continua ancorada na PR #12 (`00a3b446a3023f6e6d3be77b8ccfe9d89be38358`).

### PR #18 — P3: restauração read-only do estado desenvolvimental

**Merge:** `6bdba28662e108f3e6b72871a09951681b1acae0`.

- Adiciona `restore_organism_state` no Bridge. A API verifica integridade do Ledger, resolve manifesto e snapshots por referência exata e valida identidade, domínio, artifact kind, schema, sequência, digest e hash.
- Reconstrói semanticamente identidade/pilares, DevelopmentalMemory, Connectome ativo/candidato e fenótipos.
- Revalida proveniência Journal dos episódios na ordem Shadow aceito → ciclo integrado → candidato avaliado → episódio registrado.
- O candidato reconstruído precisa derivar do Connectome-base arquivado, preservando topologia, identidade das arestas e limites.
- O teste round-trip usa comparação exata para identidade, referências, sequências, revisões, grafos e decisões; campos `f64` usam tolerância restrita a 8 × `f64::EPSILON` relativa à escala do valor.
- O probe desenvolvimental persiste e restaura no mesmo Ledger após close/reopen. Os dados de desenvolvimento e Connectome continuam fixtures controladas; o Shadow ID de origem é real, mas a série baseline/pressão/recuperação não é telemetria física.

**Limites:** restauração é read-only e não ativa estados, não promove candidatos, não altera fenótipo ativo, não cria hereditariedade, não realiza rewiring nem executa componentes. `body_topology`, `environment_state`, `metabolic_state` e `temporal_evidence` continuam explicitamente ausentes/null no schema v1.

**CI pós-merge:** BA Core #62, Bridge #430 e License Policy #596 concluíram com sucesso. No Bridge, os oito testes unitários de persistência/restauração passaram; os testes de integração do Bridge e os contratos de segurança também passaram.

### PR #19 — séries temporais ambientais limitadas

**Merge:** `ebe10a1a7e614114ee452d783ae0fd9e9ec4a981`.

- Adiciona `EnvironmentalSeries` ao BA Core.
- Só ingere observações previamente avaliadas como Fresh e sequence Qualified, válidas, finitas e Measured/Estimated.
- Mantém streams separados por provider, métrica, scope, device e clock domain/epoch; nunca combina domínios temporais diferentes.
- Retenção FIFO limitada a 1–4096 amostras por stream, com recibo de rejeições/evicções.
- Tendência endpoint (delta/taxa) só é emitida com pelo menos duas amostras e elapsed monotônico positivo no mesmo clock domain.

**Limites:** o módulo não coleta sensores por conta própria, não interpola lacunas, não presume cadência, não aciona Allostasis/phenotype, não muda orçamento e não altera o host. Ainda falta um probe de coletas reais repetidas e a avaliação da qualidade das séries no Zyphon antes de conectar tendências aos controladores.

**CI pós-merge:** BA Core #60, Bridge #426 e License Policy #592 concluíram com sucesso.

### PR #20 — reconciliação read-only e Journal do ciclo de vida dos leases

**Merge:** `68df940fc2ad7763339dc0f5316aaa288606ceab`.

- `reconcile_domain_snapshots` compara Archive e Journal em páginas limitadas e relata snapshots consistentes, eventos sem snapshot, órfãos, commits duplicados, correlação/metadados divergentes, pai ausente/incompatível e falhas de integridade/leitura.
- O relatório é read-only. Falha de leitura ou integridade impede classificar os artefatos como Consistent; não há reparo, exclusão ou replay.
- `LeaseLifecycleJournal` registra grant, renew, release, cancel e expire com metadata mínima e correlation ID opcional.
- Após restart, leases sem evento terminal são classificados como `InterruptedAfterRestart`. Reservas/handles não são reconstruídos e nenhuma operação é repetida.

**Limites:** `ExecutionLeaseManager` permanece process-local. O adaptador persiste metadados de lifecycle, não um scheduler/gerenciador de reservas durável. A integração dos recibos nos pontos de admissão/execução e os testes de crash em cada fronteira ainda são necessários. `record_expired` depende de evidência temporal fornecida pelo chamador; TTL relativo não é convertido em `Instant` após restart.

**CI pós-merge:** K.BA Runtime #308, Bridge #427 e License Policy #593 concluíram com sucesso.

### Evidência física Zyphon — escopo e lacunas

O log `ba-three-front-zyphon-20261203-075551.log` registra execução em Zyphon sobre o SHA `2cf18c2adddb879cf128c563548e9f6fcacba0a4`, antes dos merges #18–#20. Ele confirma:
- 5/5 testes P2 no host;
- compilação dos probes Release;
- leitura real de procfs/cgroup com 29 observações qualificadas;
- um ciclo Shadow aceito e ciclo integrado gravado;
- episódio desenvolvimental ligado ao mesmo Shadow ID;
- integridade Journal após close/reopen;
- ausência de mutação do host.

**NOT RUN no SHA atual `6bdba28`:** restauração P3 e round-trip P2→P3 no Zyphon, ingestão multi-coleta da nova `EnvironmentalSeries` e relatório de reconciliação da base integrada. A validação física anterior não deve ser promovida retroativamente para esses incrementos. A série desenvolvimental de baseline/pressão/recuperação continua sintética/controlada.

### Próxima sequência técnica

1. Atualizar o runner e executar no Zyphon o snapshot `6bdba28`: Shadow real, captura P2 no mesmo Ledger, close/reopen, restore P3, verificação de referências e reconciliação read-only. Manter fixtures desenvolvimentais identificadas separadamente da telemetria física.
2. Criar um probe de coletas ambientais repetidas que alimente `EnvironmentalSeries` com amostras Fresh/Qualified no mesmo clock domain, preserve boot epoch e registre rejeições, lacunas e custo.
3. Completar P4: crash injection antes/durante/após commits, WAL/reopen, reconciliação Archive↔Journal e correlação com Execution Ledger, recuperação de leases interrompidos e prova de ausência de replay.
4. Adicionar DTOs/contratos próprios para body topology, environment, metabolism e temporal evidence. Não fundir domínios no Journal nem usar campos opacos sem schema.
5. Implementar autoridade criptográfica concreta, key store, rotação/revogação e aprovação humana operacional antes de qualquer executor mutável.
6. Avançar NeuralDNA, NeuralStem e BACKBONE em gates independentes; os fixtures atuais continuam `SpecificationOnly`.

**Fronteiras inalteradas:** BA Core continua autoridade semântica do organismo; K.BA é autoridade operacional; Journal mantém eventos/proveniência metadata-only; Archive mantém snapshots append-only; Bridge é a fronteira interna tipada. Browser–Repository Bridge Protocol v0 continua read-only conforme ADR-0003. AIVP independente, runner atestado e Completion Gate ainda não estão integrados.
 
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
6. **Concluído no software:** Guardian, Decision Journal e Lease Lifecycle v0.1 pela PR #10; Evidence & Approval + Shadow Mode pela PR #11; primeira integração vertical de ciclo adaptativo, identidade desenvolvimental e connectome pela PR #12. Permanecem pendentes autoridade criptográfica concreta, key store, aprovação humana operacional, reconciliação Journal ↔ Execution Ledger, leases persistentes e validação física do novo tick no Zyphon.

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

Sequência atual: Gate C Runner 0.1 e Execution Ledger 0.1/0.2 estão integrados pelas PRs #5, #6 e #9; Guardian/Journal/leases e Shadow Mode foram integrados pelas PRs #10 e #11; a primeira fatia vertical das três frentes foi integrada pela PR #12. O próximo gate é executar no Zyphon o novo Shadow tick integrado e o developmental probe no mesmo Journal. Depois: série temporal real multi-coleta, reconciliação Journal ↔ Execution Ledger, persistência/recuperação de leases, autoridade criptográfica/aprovação humana.


## Snapshot histórico — Gate C e Ledger 0.1/0.2 (2026-12-02, antes das PRs #10–#12)

**Base de código da `main` após PR #9:** `2429018c3d221a15ad28798b180ecd94d1fa48cc`.

A PR #5 integrou o Gate C Runner 0.1. O ensaio físico no Zyphon foi executado no SHA `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, com escopo systemd transitório, `MemoryHigh=3G`, `MemoryMax=4G`, `MemorySwapMax=0`, mmap de 16 MiB, confirmação de cobrança/liberação e ausência de incremento dos contadores OOM. A aprovação vale para esse ensaio delimitado, não para enforcement geral.

A PR #6 integrou Execution Ledger 0.1 ao caminho Rust `CognitiveRuntime::execute_with_ledger`. A PR #9 integrou o Ledger 0.2 ao Host JSONL/cliente Python: consultas read-only por operação, fila, eventos e integridade; paginação limitada; lock exclusivo; recovery conservador no startup. A CI pré-merge passou em Rust 1.75, Rust stable, Python, Bridge e GPL-3.0-only no HEAD `55dbe18f3937ddbec06cf782cf7e62ca20288709`.

Diretórios existentes não são alterados automaticamente; o diretório final ausente é criado em modo privado. Symlinks e hard links preexistentes nos caminhos de banco/lock são recusados. Não há replay, execução de adaptadores pelo Host nem comandos de reconciliação externa.

**Próxima implementação:** validar fisicamente no Zyphon a ligação Shadow → IntegratedAdaptiveLoop → Journal; depois desenvolver séries multi-coleta e fechar reconciliação/persistência entre Journal, Execution Ledger e leases. Autoridade criptográfica, key store e aprovação humana operacional precedem qualquer executor adaptativo. NeuralDNA, NeuralStem e BACKBONE permanecem independentes da memória operacional SQLite e do Execution Ledger; nesta integração estão referenciados como SpecificationOnly.


## Atualização integrada — 2026-12-03

**Baseline atual:** `main` = `0c93d37a525e82c93556d92d5e7b5a0ca28b58f2` (PR #14 merged).

**PR #14 — Freshness Coverage e Journal Reopen Recovery v0.2 — integrada:**
- políticas de frescor ampliadas para métricas procfs/cgroup emitidas pelo Shadow probe;
- recibo Allostasis passa a distinguir alvo anterior, desejado, posterior, delta e memória de persistência;
- developmental probe fecha/reabre SQLite, verifica integridade e recupera episódio por paginação;
- ID de episódio incorpora o Shadow de origem para evitar colisões entre execuções.

**CI pré-merge do HEAD `03b750efccd8d9dc1c124bd7721d434f525fe5aa`:** License Policy, K.BA Runtime (Rust 1.75/stable e Python) e Bridge (Rust 1.75, fmt, Clippy, testes e safety contracts) passaram. A validação close/reopen não é crash injection. **CI pós-merge no commit `0c93d37`: PASS** — License Policy, K.BA Runtime (Rust 1.75/stable e Python) e BA Core ↔ K.BA Bridge (fmt, Clippy, testes e safety contracts).

**Próximo incremento arquitetural:** [BA Persistent Organism State v0.1](BA_PERSISTENT_ORGANISM_STATE_V0.1.md). A proposta separa BA Core como autoridade semântica do estado do organismo, K.BA como autoridade operacional, Journal como trilha de eventos e Developmental Snapshot Archive como persistência de snapshots. O próximo trabalho deve implementar a menor fatia vertical: armazenamento append-only de snapshots + eventos Journal na mesma transação SQLite, com digest, schema, idempotência e testes de falha. Não transformar o Journal em armazenamento de blobs nem fazer BA Core depender de K.BA.

**Gate Zyphon:** permanece planejado para depois dos incrementos de software. Nenhuma validação física nova foi executada nesta atualização.


## Próxima implementação em curso — Developmental Snapshot Archive P1

A PR de implementação adiciona ao K.BA schema v3 (migração v1/v2→v3) um Archive append-only de payloads de estado opacos, com SHA-256, hash-chain, idempotência, relação pai/filho e escrita transacional conjunta com lote de eventos do Journal. O limite inicial é 8 MiB por snapshot e ainda requer benchmark representativo. O Bridge não está integrado ao Archive nesta fatia; BA Core continua independente de K.BA. Restore, reconciliação e crash injection permanecem próximos gates. O Zyphon continua adiado até a conclusão das etapas de software.


## P2 em curso — Bridge tipado do estado do organismo

A próxima fatia conecta o Archive ao domínio real da BA sem dependência BA Core → K.BA: snapshots separados de identidade, DevelopmentalMemory, Connectome ativo/candidato e fenótipos; manifesto composto publicado por último; proveniência Journal validada antes da persistência. O manifesto deixa ausentes (null) body topology, ambiente, metabolismo e temporal evidence até seus DTOs serem implementados. Restore read-only e reconciliação permanecem P3. A branch `feat/ba-organism-state-bridge-v0.1` passou CI no commit de código `76d8e4f` e aguarda revisão/merge.


**Fronteira de segurança:** o adaptador P2 é interno à persistência BA Core ↔ K.BA. O Browser–Repository Bridge Protocol v0 permanece read-only (ADR-0003); não há escrita/execução externa. AIVP independente e runner confiável ainda não estão integrados.
