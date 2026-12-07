# BA — Roadmap Evolutivo

**Status:** roadmap arquitetural; fases futuras são objetivos, não funcionalidades concluídas.  
**Documento complementar:** [Diretriz Mestra e Visão do Organismo](BA_MASTER_VISION.md).

## Princípio de execução

Priorizar fundamentos integrados, observáveis e reversíveis. Cada fase precisa de contratos, testes determinísticos, evidências, documentação e critérios de saída. Fases podem se sobrepor quando isso não comprometer a integridade dos contratos.

## Trilha de plataforma: BA BACKBONE

O BACKBONE é a infraestrutura basal de sustentação, autoridade e continuidade da plataforma, e não apenas um bootloader. A especificação define três modos:

- **Hosted (H):** o SO hospedeiro retém autoridade física; BA consulta inventário e utiliza apenas interfaces autorizadas.
- **Sovereign (S):** um supervisor BACKBONE controla domínios isolados, condicionado a provas de IOMMU/DMA, interrupt isolation e ownership.
- **Native (N):** BACKBONE inicia um ambiente operacional nativo ou selecionado, com kernel, ABI e stack de drivers compatíveis.

**Squash merge do último incremento funcional do BACKBONE:** `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`; commits documentais posteriores atualizaram a `main`, cujo HEAD deve ser lido dinamicamente do Git. A arquitetura H/S/N está especificada; PR #43 integrou UEFI Foundation, Hosted inventory H0.1 e Platform Discovery H0.2; PR #44 integrou H0.3/H0.4; PR #45 integrou H0.5 (parsers bounded MADT/SRAT/SLIT/MCFG) e o mapa arquitetural mestre. H0.5 processa buffers fornecidos e não lê tabelas físicas vivas. O contrato H0.4.1 foi integrado pela PR #46 no squash `8178803af1c7872b020d1556a83134907e185805`. A PR #47 integrou H0.6 no squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`: code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974`, 160 testes UEFI e CI UEFI/License PASS; o smoke OVMF exige leitura PCI real via Root Bridge I/O. Nenhum mapper físico, driver control ou inicialização de dispositivo está implementado. Os workflows pós-merge [UEFI](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791744) e [License Policy](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/47743791702) também passaram no commit `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`.

| Gate | Objetivo | Condição de saída |
|---|---|---|
| A — UEFI Foundation | Build EFI e lançamento BA Setup sob OVMF | artefato PE/COFF correto; CI exata e QEMU/OVMF smoke |
| B — Platform Discovery | memória/firmware, Block I/O, Device Path/GPT read-only; CPUID corrente; parsers ACPI/SMBIOS H0.3; cobertura UEFI H0.4; topologia ACPI parser-only H0.5; H0.6 PCI config discovery read-only | H0.1–H0.6 integrados; H0.6 limitado a 8 root bridges, 32 descritores/root, 8 bus windows/root, 512 funções/root e 32.768 config reads/root. Faltam mapping físico, leitura ACPI/SMBIOS live, BAR/MMIO, PCIe resources/interrupts, dedupe global e identidade persistente |
| C — Install | instalação somente em mídia descartável após seleção explícita do alvo | revalidação imediatamente antes da escrita, integridade, autorização e rollback demonstrado |
| D — Bootstrap | loader, kernel image contract, boot-information ABI e handoff | memory map estável, política/retry limitado de `ExitBootServices()`, recuperação após falha |
| E — Boot Manager & Recovery | entradas versionadas, last-known-good e recuperação | atualização atômica, recuperação offline e retorno testado |
| F — End-to-end | boot frio em VM e hardware real | logs ligados ao SHA, matriz de hardware e validação física no Zyphon |

O H0.1 Linux inventory é um adapter de descoberta do modo Hosted; não é telemetria, não resolve drivers e não concede autoridade de instalação. HCIS coordena evidência e compatibilidade; o SO, guest, service domain ou kernel nativo continua sendo a autoridade de execução do driver.

**Dependências não satisfeitas:** provider físico de mapping/lifecycle após H0.4.1; leitura e checksum de payloads ACPI/SMBIOS vivos; reconciliação multi-CPU/NUMA/PCIe com identidade e escopo compatíveis; BAR sizing, alocação de recursos PCIe, configuração de MMIO/interrupts, IOMMU/DMA e driver binding; deduplicação global e identidade persistente entre root bridges/boots; Secure Boot/trust chain própria; installer/rollback, Bootstrap/kernel handoff, Boot Manager/Recovery e supervisor de plataforma. H0.5 continua parser-only sobre buffers fornecidos e H0.6 continua read-only no PCI Configuration Space.

**Referências:** [BACKBONE Platform Architecture](BA_BACKBONE_PLATFORM_ARCHITECTURE.md), [UEFI Foundation](BA_BACKBONE_UEFI_FOUNDATION.md), [HCIS](BA_HARDWARE_COMPATIBILITY_AND_INITIALIZATION.md), [integration audit](BA_BACKBONE_INTEGRATION_AUDIT_2026-12-06.md).

## Estado do roadmap e próximas entregas (2026-12-07)

**Fonte única do estado atual:** [BA_IMPLEMENTATION_STATUS.md](BA_IMPLEMENTATION_STATUS.md). **Baseline funcional histórica Stage 0:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`. **Último incremento funcional do BACKBONE:** PR #47, merge `ddd21b3d59682df1716ecd5ccf029b14b00ccb64` (H0.6 PCI configuration discovery read-only), após PR #46 (H0.4.1 mapping lifecycle contract), PR #45 (H0.5 ACPI topology parsers), PR #44 (H0.3/H0.4) e PR #43 (UEFI Foundation/H0.1/H0.2). O HEAD corrente deve ser lido do Git.

**Verificação Stage 0 e continuidade:** a PR #36 consolidou baseline/documentação; a PR #39 acrescentou reconciliação persistente de leases no RuntimeHost e referência ambiental opcional em manifesto v2, mantendo restore v1. PR #39 passou CI pré e pós-merge 3/3 nos workflows acionados. O Gate 2 continua **INCONCLUSIVE**, não PASS, e a Etapa 1 permanece bloqueada até revisão independente. Gate 3 (overhead/RSS) e Gate 4 (coleta física EnvironmentalSeries no Zyphon) permanecem NOT RUN.

**Integração atual:** PR #34 e #35 foram supersedidas e encerradas sem merge; PR #36 consolidou seus diffs; PR #39 fechou duas lacunas de continuidade operacional e foi merged em `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6`. A PR #39 não altera o veredicto inconclusivo do Gate 2 e não libera a Etapa 1. Gate 3 e Gate 4 continuam NOT RUN. Evidências exatas e limites constam no [Claims Ledger](BA_CLAIMS_LEDGER.md).

### Entregas integradas depois da base P3

As PRs #25–#28 adicionaram crash injection limitado ao processo, persistência bounded de EnvironmentalSeries, grant durável antes da execução e DevelopmentProgram com revisão/rollback. PR #29 adicionou o probe sequencial; #30 sincronizou documentos e #31 corrigiu o runner. PR #32 estabeleceu a baseline Stage 0 e PR #33 reconciliou proveniência e evidências. As PRs #32–#33 são documentais; não ampliam o código executável. Todos os incrementos de código citados estão integrados na baseline funcional `b9842715`; evidências e limites por entrega constam em [BA_IMPLEMENTATION_STATUS.md](BA_IMPLEMENTATION_STATUS.md) e [BA_CLAIMS_LEDGER.md](BA_CLAIMS_LEDGER.md).

### Continuidade operacional integrada — PR #39

- **Leases:** no startup com Execution Ledger, RuntimeHost grava `LeaseInterrupted` para cada lease sem evento terminal, expõe o relatório em health/protocolo e permite consulta read-only pelo cliente Python. A operação é idempotente; não reconstitui reservas/handles, não renova leases e não repete operações.
- **EnvironmentalSeries:** o manifesto de organismo v2 pode referenciar um snapshot EnvironmentalSeries v1 já validado do mesmo organismo. Artefatos identity/memory/connectome/phenotype continuam v1; restore mantém v1 e v2, retornando a série detached/read-only.
- **Fronteira que permanece:** essa referência não atualiza `environment_state`, `body_topology`, `metabolic_state` ou `temporal_evidence`, nem conecta a série ao controlador adaptativo. Ollama e o ciclo completo de observação→execução→feedback continuam pendentes.
- **Evidência:** PR #39 merge `ae3be53`; CI pré e pós-merge 3/3 nos workflows acionados. Nenhuma captura física no Zyphon foi realizada.

### Quatro frentes integradas em paralelo (registro histórico)

| PR | Incremento | Estado e evidência | Limite que permanece |
|---|---|---|---|
| #25 | Crash injection Archive + Journal | Merged em `6094b72f6edfb442264acb0ccd73e149a733e966`; subprocesso aborta entre as escritas e antes do COMMIT; reabertura confirma ausência dos dois registros não confirmados | Prova crash de processo antes do COMMIT, não power loss, falha física do disco ou corrupção |
| #26 | EnvironmentalSeries persistente | Merged em `cd2d09a6a5ca20f9ebc9b1c9222aad8a4dd6c7ef`; checkpoint v1, validação de restore e adaptador Archive/Journal com idempotência | PR #39 liga opcionalmente a referência do snapshot ao manifesto v2 e restaura a série detached; ainda não alimenta o controlador |
| #27 | Lease admission durável | Merged em `1670f7dfc61a911df3780f26c9f6e522fbfdabfd`; `LeaseGranted` é persistido antes do executor e falha de persistência bloqueia a execução | Reservas/handles permanecem process-local; falha ao registrar release após a ação gera aviso de reconciliação |
| #28 | DevelopmentProgram v0.1 | Merged em `3b25684d4052221519e89183eb2355403514edc8`; DAG de estágios, avaliação regional, aprovação explícita e rollback | Não implementa genoma, hereditariedade, diferenciação ou promoção do fenótipo ativo; NeuralDNA/NeuralStem/BACKBONE ainda exigem evolução independente |

### Validação automatizada

Os HEADs exatos das quatro PRs passaram CI antes do merge:

- PR #25, HEAD `351a2ae57630b54450eddabae7a32fedb855da6e`: K.BA Rust 1.75/stable, Bridge, safety contracts e License Policy.
- PR #26, HEAD `317c6aafcd2705d8aac28825711d5c644fe6e358`: BA Core Rust 1.75/stable, Bridge/Clippy/testes e License Policy. Round-trip, idempotência, limites de stream, schema e replay de sequência foram testados.
- PR #27, HEAD `e39950759f818297993685ec2e4a733bcacdd05b`: K.BA Rust 1.75/stable, Bridge e License Policy. O teste de falha forçada do grant confirmou zero chamadas ao executor.
- PR #28, HEAD `19a3d447a350c9e7ff68562f8a3e9b7204aa9a1b`: BA Core Rust 1.75/stable, Bridge e License Policy. Os testes cobrem dependências, ciclos, pior região, baseline desatualizado, revisão e rollback.

A CI pós-merge do baseline `cd2d09a` também passou: BA Core, Bridge e License Policy (Bridge run `47110865960`; BA Core run `47110865989`; License Policy run `47110866101`). Isso comprova os contratos automatizados; não substitui uma execução no Zyphon.

### Próximo gate físico do marco

A captura ambiental multi-amostra no host ainda está pendente no baseline auditado `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`. As PRs #29 e #31 integraram o probe e o runner corrigido à `main`; o CI de sintaxe e help não é coleta física. A ligação da série ao manifesto/controlador também permanece fora do escopo implementado.

Documento do ensaio: [BA EnvironmentalSeries — validação sequencial no Zyphon v0.1](BA_ENVIRONMENTAL_SERIES_ZYPHON_V0.1.md).  
Continuidade anterior: [BA Continuidade Integrada v0.1](BA_CONTINUITY_INTEGRATED_V0.1.md).


## Histórico — integração anterior à linha de persistência (snapshot de 0c93d37)

**Baseline histórica da integração de três frentes:** `00a3b446a3023f6e6d3be77b8ccfe9d89be38358` (PR #12). Snapshot histórico após PR #14: `0c93d37a525e82c93556d92d5e7b5a0ca28b58f2`. As PRs #2–#6, #9–#12 estão merged. A PR #1 permanece separada como proveniência documental; PR #8 foi fechada sem merge.

**PR #12 — Three-Front Integration v0.1 — integrada:** conecta:
1. BA Core `IntegratedAdaptiveLoop`: SignalEcology → SignalReceptor → plasticidade fenotípica → Homeostasis → Allostasis. Alvo defendido de propriedade única, candidatos clonados, feedback metabólico e tick temporal com commit integral.
2. Desenvolvimento/memória: referências versionadas independentes NeuralDNA, NeuralStem e BACKBONE; episódios vinculados ao Shadow de origem; Journal registra proveniência em lote atômico.
3. Connectome/plasticidade funcional: grafo dirigido, candidato versionado, treino/validação separados, erro médio e pior caso. Candidato vinculado ao snapshot de origem; `AcceptedForReview` não promove o connectome.

**Correções adicionais da auditoria:** metadados de episódio separados dos metadados do candidato para respeitar o limite de 32 campos; digest SHA-256 persistido sob chave permitida pela política de minimização; valores do recibo integrado codificados de forma compatível com o Ledger; Connectome rejeita vazamento de estímulos entre treino/validação e candidatos oriundos de grafos diferentes com mesma revisão.

**Validação de software no HEAD exato pré-merge `d75797a60627a0d0971a020724b9b8872a1dea70`:**
- BA Core — Rust stable/1.75, format, Clippy e testes: success (303 testes de biblioteca + 4 de exemplo por toolchain).
- K.BA Runtime — Rust stable/1.75, format, Clippy e testes: success.
- Cliente Python/cognitive memory: success.
- Bridge — Rust 1.75, format, Clippy, testes, shell syntax e Gate C safety contracts: success.
- GPL-3.0-only License Policy: success.
- Merge: `00a3b446a3023f6e6d3be77b8ccfe9d89be38358`.

**Gate físico Zyphon — NOT RUN para o novo tick integrado:** a execução Shadow anterior precede esta integração. Reexecutar `temporal_shadow_cycle_probe`, confirmar `integrated_cycle_recorded=true` e executar `developmental_validation_probe` com o novo `shadow_cycle_id` no mesmo Journal. O developmental probe usa baseline/pressão/recuperação sintética; não classificar essa série como telemetria física. O workflow BA Core pulou o probe Linux; CI de software não substitui o ensaio no host-alvo.

**Estado científico/operacional:** NeuralDNA, NeuralStem e BACKBONE permanecem `SpecificationOnly` nos fixtures. Não há genoma/hereditariedade, persistência desenvolvimental completa, promoção automática, rewiring, executor físico, daemon, cgroup writes ou adaptação aplicada.

**Próxima sequência técnica:**
1. Repetir o Shadow integrado e o developmental probe no Zyphon.
2. Construir uma série temporal real de coletas sequenciais no mesmo ciclo, sem simular pressão por execuções isoladas.
3. Reconciliar Journal ↔ Execution Ledger, leases persistentes e recuperação após restart sem replay.
4. Implementar autoridade criptográfica, gestão de chaves e aprovação humana operacional antes de qualquer executor.
5. Auditar e portar seletivamente as linhas upstream de Durable Feedback Ledger e executor físico delimitado; não importar cadeias cumulativas sem reconciliação.
6. Avançar NeuralDNA/NeuralStem/BACKBONE somente por gates independentes reproduzíveis.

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


## Registro histórico de atualização integrada — snapshot 0c93d37 (2026-12-03)

**Baseline histórica neste registro:** `main` = `0c93d37a525e82c93556d92d5e7b5a0ca28b58f2` (PR #14 merged).

**PR #14 — Freshness Coverage e Journal Reopen Recovery v0.2 — integrada:**
- políticas de frescor ampliadas para métricas procfs/cgroup emitidas pelo Shadow probe;
- recibo Allostasis passa a distinguir alvo anterior, desejado, posterior, delta e memória de persistência;
- developmental probe fecha/reabre SQLite, verifica integridade e recupera episódio por paginação;
- ID de episódio incorpora o Shadow de origem para evitar colisões entre execuções.

**CI pré-merge do HEAD `03b750efccd8d9dc1c124bd7721d434f525fe5aa`:** License Policy, K.BA Runtime (Rust 1.75/stable e Python) e Bridge (Rust 1.75, fmt, Clippy, testes e safety contracts) passaram. A validação close/reopen não é crash injection. **CI pós-merge no commit `0c93d37`: PASS** — License Policy, K.BA Runtime (Rust 1.75/stable e Python) e BA Core ↔ K.BA Bridge (fmt, Clippy, testes e safety contracts).

**Próximo incremento arquitetural:** [BA Persistent Organism State v0.1](BA_PERSISTENT_ORGANISM_STATE_V0.1.md). A proposta separa BA Core como autoridade semântica do estado do organismo, K.BA como autoridade operacional, Journal como trilha de eventos e Developmental Snapshot Archive como persistência de snapshots. O próximo trabalho deve implementar a menor fatia vertical: armazenamento append-only de snapshots + eventos Journal na mesma transação SQLite, com digest, schema, idempotência e testes de falha. Não transformar o Journal em armazenamento de blobs nem fazer BA Core depender de K.BA.

**Gate Zyphon:** permanece planejado para depois dos incrementos de software. Nenhuma validação física nova foi executada nesta atualização.


## Histórico — proposta anterior à implementação do Developmental Snapshot Archive P1

A PR de implementação adiciona ao K.BA schema v3 (migração v1/v2→v3) um Archive append-only de payloads de estado opacos, com SHA-256, hash-chain, idempotência, relação pai/filho e escrita transacional conjunta com lote de eventos do Journal. O limite inicial é 8 MiB por snapshot e ainda requer benchmark representativo. O Bridge não está integrado ao Archive nesta fatia; BA Core continua independente de K.BA. Restore, reconciliação e crash injection permanecem próximos gates. O Zyphon continua adiado até a conclusão das etapas de software.


## Histórico — proposta anterior à integração do Bridge tipado P2

A próxima fatia conecta o Archive ao domínio real da BA sem dependência BA Core → K.BA: snapshots separados de identidade, DevelopmentalMemory, Connectome ativo/candidato e fenótipos; manifesto composto publicado por último; proveniência Journal validada antes da persistência. O manifesto deixa ausentes (null) body topology, ambiente, metabolismo e temporal evidence até seus DTOs serem implementados. Restore read-only e reconciliação permanecem P3. A integração P2 foi concluída pela PR #17; a branch e o commit citados aqui são apenas o registro histórico do desenvolvimento.


**Fronteira de segurança:** o adaptador P2 é interno à persistência BA Core ↔ K.BA. O Browser–Repository Bridge Protocol v0 permanece read-only (ADR-0003); não há escrita/execução externa. AIVP independente e runner confiável ainda não estão integrados.

 
## Incremento em validação — feedback durável e replanejamento após restart

A PR #41 (`feature/kba-durable-feedback-ledger-v0.1`) porta seletivamente upstream #135/#137/#126. Ela fecha uma etapa da continuidade de memória operacional que a PR #39 do fork não cobria: a identidade de feedback pendente deixa de depender apenas da memória de processo do cliente.

**Critérios de saída desta fatia:**
1. DB v1→v2 preserva snapshots/eventos v1 e namespaces existentes.
2. Intenção é commitada antes da mutação e reaberta de forma idempotente.
3. Crash injection cobre as fronteiras entre prepare, host mutation, export e commit SQLite.
4. Conflito de versão/fingerprint, payload corrompido e múltiplas pendências falham fechados.
5. Replanejamento após reinicialização é testado com o host real JSONL, declarando que as fixtures de avaliação são sintéticas.
6. CI e revisão são ligados ao HEAD exato; resultados upstream não substituem a CI do fork.

**Estado:** Draft, não merged. Esta fatia não fecha o ciclo adaptativo completo. A próxima integração, depois de revisão e aceitação, será ligar feedback comprovado de uma execução governada ao mesmo fluxo de avaliação/estratégia do BA Core, mantendo Shadow Mode e baseline congelada.

 
## Ciclo adaptativo v1 — consolidação antes de novas verticais

Branch de integração: `integration/ba-adaptive-cycle-v1` (baseada na PR #41). Esta fatia combina a cadeia Phase 5.4 → 5.5 → primeiro vertical probe com a persistência K.BA, preservando os limites Shadow.

### Critérios de saída do ciclo v1
1. Temporal/provider evidence e budgets qualificados alimentam o mesmo ciclo alostático; o gate cgroup permanece separado e fail-closed.
2. Allostasis, Homeostasis e phenotype/plasticity do World são persistidos/restaurados atomicamente, sem restaurar relógios ou ambiente antigo.
3. Falhas antes do rename preservam o checkpoint anterior; falha pós-rename informa `CommittedButDurabilityUnconfirmed`; child-process e concorrência observam apenas snapshots completos.
4. Engine Shadow produz candidatos tipados apenas para perfis declarados e se abstém para Unknown/stale/mismatch; `action_applied=false`.
5. K.BA mantém intenção de feedback durável, replay idempotente condicionado a versão/fingerprint e replanejamento após restart.
6. CI Rust 1.75/stable, crash/restart e license passam no mesmo HEAD e o diff recebe revisão independente.

### Limites do ciclo v1
A integração é completa em **Shadow Mode** e em persistência/replanejamento K.BA, não em atuação autônoma. A decisão Shadow ainda não é conectada automaticamente ao ledger K.BA: é necessário um contrato explícito de evento/validação para evitar registrar proposta como sucesso. Não existe Guardian/Actuation Helper, lease de intervenção, rollback externo ou escrita em cgroup.

### Próximas dependências — sem saltar gates
- Especificar e testar o adapter BA Core Decision → evidence-backed K.BA feedback, com distinção entre proposal, execution receipt e independently validated outcome.
- Fechar Phase 5.6: Guardian separado, journal durável de intervenção, leases BOOTTIME-qualified e compare-before-restore.
- Repetir provider/Shadow probes no Zyphon com cgroup delegado finito e instrumentação real do workload, em modo read-only.
- Medir overhead CPU/RSS/I/O/wakeups e comportamento sustentado.
- Somente após esses gates, especificar Phase 5.7: um único controller file allowlisted (memory.high) em cgroup descartável, com rollback independente validado.
- Depois expandir CPU/I/O e, mais tarde, térmico/energia/GPU.

Não abrir nova vertical enquanto a revisão/CI deste incremento e o contrato de ponte acima permanecerem pendentes.


## Adaptive Cycle v1 — exact-HEAD software evidence

Fork PR #42 passed all applicable workflows on code/test HEAD `0f3dd0eae4629d1c72f917a6717524fd3c674423`: BA Core Rust 1.75/stable, deterministic vertical cycle, checkpoint cross-process capture/restore, K.BA durable feedback/crash recovery, restart/re-planning, Bridge, RAPL tests and GPL policy.

Evidence register: [BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md](BA_ADAPTIVE_CYCLE_VALIDATION_RECORD_2026-12-06.md).

**Remaining acceptance gates:** independent source review; repeated read-only live-provider validation on Zyphon with a finite delegated cgroup and real workload instrumentation; measured overhead; explicit BA Core outcome → K.BA evidence-backed feedback contract. Phase 5.6 Guardian/journal/leases and Phase 5.7 limited actuation remain future phases. The v1 candidate remains Shadow-only and unmerged.
