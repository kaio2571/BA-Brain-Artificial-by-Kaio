# BA — Brain Artificial by Kaio

> **Um organismo matemático computacional em desenvolvimento: adaptativo, evolutivo e orientado pelo ambiente físico em que opera.**

A **Brain Artificial (BA)** é uma arquitetura computacional desenvolvimental. Ela não é definida como uma IA convencional nem como um único modelo de linguagem. O objetivo de pesquisa é construir um sistema cuja organização interna possa observar o ambiente computacional, desenvolver especializações, adaptar estratégias e evoluir de forma mensurável, segura e reversível.

**Proveniência do repositório:** este repositório é um fork de desenvolvimento independente de [K410Sh4/BA-Brain-Artificial-by-Kaio](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio). O snapshot inicial está vinculado ao commit de origem `a48c38292626304a2587ad3a1e07b7cf6b2a398c`; a proveniência foi confirmada no repositório de origem. Os avisos `LICENSE`, `NOTICE.md` e `THIRD_PARTY_NOTICES.md` são preservados. A evolução deste fork é controlada por suas próprias branches, PRs e evidências; branches históricas do repositório de origem não são presumidas como integradas.

**Arquitetura mestre:** [BA_ARCHITECTURE_MASTER_MAP.md](docs/BA_ARCHITECTURE_MASTER_MAP.md) preserva o mapa integral da BA e suas linhas de pesquisa; ele contém o snapshot histórico upstream de 2026-11-23 e deve ser lido junto da fonte atual de maturidade [BA_IMPLEMENTATION_STATUS.md](docs/BA_IMPLEMENTATION_STATUS.md), da matriz promessa↔código [BA_PROMISE_VS_CODE.md](docs/BA_PROMISE_VS_CODE.md) e dos claims vinculados a SHA [BA_CLAIMS_LEDGER.md](docs/BA_CLAIMS_LEDGER.md). A baseline funcional auditada continua sendo `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`. As PRs #36 e #39 permanecem marcos anteriores de consolidação e continuidade. A PR #42 (`3f1b129a90e81ad4c0426c22c6325e4ebe294056`) consolidou o ciclo adaptativo e o feedback durável. A integração funcional mais recente do BACKBONE é a PR #44, squash merge `db43b999bdbfcfe008428cc8949694cfc10d3010`, baseada na `main` `e55407fd2b1ef33acc8aa05285784c9a783667d3`. Ela acrescenta H0.3 (parsers puros e bounded de ACPI/SMBIOS) e H0.4 (validação de cobertura de intervalos no UEFI Memory Map). O code/test SHA `e24a7523e6251b8d33f21e630e5593b6dd0eeb81` passou 6/6 workflows; o HEAD documental/PR foi `888c1a469caa5274d41e29b132889995edc77559`, com os seis workflows repetidos em sucesso. A revisão independente foi dispensada por autorização explícita do mantenedor; não houve parecer independente. A PR #43 permanece como integração da fundação UEFI, H0.1 e H0.2. O HEAD corrente de `main` é dinâmico e deve ser obtido do Git no checkout (`git rev-parse HEAD` ou `scripts/generate_ba_status_header.py`), não inferido deste texto. A PR #36 foi integrada por autorização explícita do mantenedor enquanto o Gate 2 permanecia INCONCLUSIVE; essa exceção não constitui PASS independente nem libera a Etapa 1. A PR #39 foi integrada após CI pré e pós-merge 3/3 PASS nos workflows acionados por seus caminhos (K.BA Runtime, Bridge e License Policy); RAPL não foi acionado por filtro de caminhos. Evidências por SHA e limites estão no Claims Ledger. Gate 3 (overhead/RSS) e Gate 4 (captura física no Zyphon) continuam NOT RUN. A tabela arquitetural abaixo descreve objetivos, não afirma que cada componente já exista.

**Validação física:** os resultados de host são sempre limitados ao SHA fixado no respectivo log. A campanha anterior de continuidade permanece histórica e não é transferida para o snapshot atual. A captura EnvironmentalSeries multi-amostra pelo runner `scripts/ba_environmental_series_zyphon.sh` está **NOT RUN** no SHA auditado. CI e `--help` não equivalem à coleta no Zyphon.

## 1. Princípios fundamentais

- **Adaptação ambiental:** a organização e as estratégias devem responder ao ambiente e às necessidades reais.
- **Evolução estrutural:** investigar diferenciação, especialização, reorganização e desenvolvimento de componentes.
- **Homeostase computacional:** manter operação dentro de limites seguros de energia, memória, temperatura, processamento e estabilidade.
- **Evidência antes de promoção:** uma hipótese só avança após comparação com baselines, testes reproduzíveis e análise de incerteza.
- **Plasticidade reversível:** mudanças experimentais precisam de isolamento, versionamento, rollback e avaliação independente.
- **Separação de responsabilidades:** observação física, estimativa, planejamento, execução e enforcement não são a mesma coisa.
- **Respeito à física:** software pode controlar e reorganizar recursos expostos por interfaces autorizadas; não altera arbitrariamente o silício nem elimina limites físicos.

## 2. Arquitetura-alvo — componentes previstos, não status de implementação

| Nível | Tecnologia | Papel |
|---|---|---|
| Aplicação | Python + PySide6 | Interface, integração e experiência operacional |
| Runtime operacional | K.BA (Rust) | Planejamento, contratos, coordenação, memória operacional e segurança de execução |
| Plataforma e autoridade | BA BACKBONE | Sustentação, ciclo de vida, boot, domínios de hardware, modos Hosted/Sovereign/Native e recuperação; implementação ainda parcial |
| Coordenação cognitiva | ACCA / NAPA | Seleção adaptativa, classificação de capacidades e estratégia |
| Conhecimento | RAG / NeSA | Recuperação documental, proveniência e navegação semântica |
| Especialistas | NeuralModel Hub / adapters | Catálogo, compatibilidade e integração de motores externos |
| Recursos | Adaptive Resource Manager | Estimativas, seleção e gestão lógica de recursos |
| Execução especializada | Neural Elastic Execution | Pesquisa e simulação de políticas de cache e especialistas |
| Desenvolvimento BA | BA Core | Corpo computacional, regiões, sinais, topologia, homeostase e plasticidade em pesquisa |
| Especialização portátil | NeuralPlugin / NeuralInjector | Gerenciamento de plugins e pacotes `.neuralinjector` |
| Visualização e workflows | NeuralMap | Representação e edição de grafos e fluxos |
| Cooperação | Swarm | Arquitetura futura de múltiplos nós autorizados |

**Nota de baseline:** esta tabela descreve a arquitetura proposta. Não afirma que os componentes estejam implementados no snapshot `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`. A classificação comprovável por código e teste está em [BA_PROMISE_VS_CODE.md](docs/BA_PROMISE_VS_CODE.md). Para esse snapshot, PySide6, ACCA, NAPA, RAG, NeSA, NeuralModel Hub, Neural Elastic Execution, NeuralPlugin, NeuralInjector, NeuralMap e Swarm estão ausentes ou ainda são especificações, conforme a matriz.

## 3. Tecnologias previstas e linhas de pesquisa

**Todas as descrições desta seção são objetivos arquiteturais ou propostas de desenvolvimento.** Não devem ser interpretadas como funcionalidades disponíveis na baseline `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`. Consulte [BA_PROMISE_VS_CODE.md](docs/BA_PROMISE_VS_CODE.md) para o estado por componente, arquivos e testes.

### K.BA — runtime operacional (implementado parcialmente; ver matriz)
Objetivo: runtime Rust com contratos tipados, rede operacional de capacidades, planner, execução governada por componentes, leases lógicos, persistência e protocolo local com a aplicação Python. A infraestrutura existente não equivale à BA desenvolvimental completa.

### BA Core — substrato desenvolvimental (implementado parcialmente; ver matriz)
Objetivo: representar o corpo computacional — regiões, sub-regiões, unidades, conexões, sinais, ambiente e propriedades observáveis do hardware. A pesquisa abrange topologia, transporte de sinais, homeostase, alostase, telemetria e custo de execução.

### ACCA — Adaptive Cognitive Computation Architecture (previsto; não implementado na baseline)
Objetivo arquitetural: formalizar seleção de estratégias, orçamento, dependências, relevância, evidências e critérios de término. Deve comparar rotas com qualidade equivalente e custo medido.

### NAPA — Neural Adaptive Plasticity Architecture (previsto; não implementado na baseline)
Objetivo arquitetural: registro e classificação multilabel de áreas/capacidades cognitivas. Classificação futura não deverá comprovar capacidade nem conceder autoridade de execução.

### RAG e NeSA — conhecimento e atlas semântico (previstos; não implementados na baseline)
Objetivo arquitetural: RAG deverá ingerir e recuperar documentos com proveniência. NeSA 0.1 é proposta para fichas por página com resumo extrativo, candidatos lexicais e índice FTS5; fichas futuras orientarão navegação, sem substituir trechos-fonte como evidência.

### NeuralModel Hub e Adaptive Resource Manager (Hub não implementado; gestão de recursos limitada — ver matriz)
Objetivo arquitetural: catálogo de modelos, descoberta local, compatibilidade, estimativa de memória e seleção condicionada aos recursos. Estimativas e reservas lógicas não equivalem a quotas físicas nem garantem placement em GPU.

### Neural Elastic Execution (prevista; não implementada na baseline)
Objetivo de pesquisa: laboratório de políticas de cache e execução de especialistas. Simulação futura exigirá implementação; desempenho real exigirá traces de runtime e medições físicas.

### NeuralMap, NeuralPlugin e NeuralInjector (previstos; não implementados na baseline)
Objetivos arquiteturais: NeuralMap deverá representar grafos e workflows; NeuralPlugin deverá gerenciar especializações instaláveis; NeuralInjector deverá definir um formato portátil `.neuralinjector` e a especificação NIP. A existência desses nomes ou contratos não indica implementação. O formato futuro do pacote não transfere direitos sobre os conteúdos empacotados.

### Pesquisa de desenvolvimento: NeuralDNA, NeuralStem e sono computacional (SpecificationOnly)
Linhas conceituais para hereditariedade/blueprints, orquestração do desenvolvimento e ciclos de consolidação, simulação e reorganização. O ciclo de sono computacional ainda é proposta: não executa durante S3/S4; pode futuramente usar janelas de atividade e despertares programados se o sistema operacional e o hardware oferecerem suporte.

## 4. Arquitetura de adaptação e segurança

A BA deve separar cinco operações:

1. **Observar:** coletar fatos com fonte, unidade, escopo, timestamp e estado de confiança.
2. **Estimar:** inferir custo, capacidade e incerteza sem confundir estimativa com medição.
3. **Planejar:** comparar estratégias sob limites e objetivos definidos.
4. **Experimentar:** executar primeiro em simulação ou shadow mode; depois em sandbox com limites.
5. **Promover:** aceitar somente resultados reproduzíveis, com rollback e autorização apropriada.

A telemetria RAPL mede energia do domínio exposto pelo processador (por exemplo, Package ou Core), não energia exclusiva da BA. Domínios aninhados não devem ser somados. Os resultados são condicionados ao host, workload, versão, duração e protocolo.

## 5. Estado de desenvolvimento e fonte de verdade

**Baseline histórica P3 (#18):** `6bdba28662e108f3e6b72871a09951681b1acae0`. Para o estado atual, consultar a fonte única indicada no início deste README.

- PR #16 — P1 Developmental Snapshot Archive: merged (`928e947ebd16453f332e0f523138887bd480be04`).
- PR #17 — P2 Bridge tipado e persistência do estado do organismo: merged (`2cf18c2adddb879cf128c563548e9f6fcacba0a4`).
- PR #18 — P3 restauração desenvolvimental read-only: merged (`6bdba28662e108f3e6b72871a09951681b1acae0`).
- PR #19 — EnvironmentalSeries v0.1: merged (`ebe10a1a7e614114ee452d783ae0fd9e9ec4a981`).
- PR #20 — reconciliação Archive/Journal e LeaseLifecycleJournal: merged (`68df940fc2ad7763339dc0f5316aaa288606ceab`).
- PR #25 — crash injection Archive/Journal: merged (`6094b72f6edfb442264acb0ccd73e149a733e966`).
- PR #26 — checkpoint e persistência EnvironmentalSeries: merged (`cd2d09a6a5ca20f9ebc9b1c9222aad8a4dd6c7ef`).
- PR #27 — admission com grant de lease durável: merged (`1670f7dfc61a911df3780f26c9f6e522fbfdabfd`).
- PR #28 — DevelopmentProgram v0.1: merged (`3b25684d4052221519e89183eb2355403514edc8`).
- PR #29 — probe sequencial EnvironmentalSeries: merged (`aaf29912285674ed8a39d487e3ecc67908ccfbe3`).
- PR #30 — sincronização documental: merged (`2fc694232c9a4bd480d89d21882f357b165704de`).
- PR #31 — correção gate-safe do runner: merged (`b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`).
- PR #32 — Stage 0, baseline verificável e Claims Ledger: merged (`161309009e5f8eadf59c457859d83933ec80b75a`).
- PR #33 — proveniência do fork e reconciliação das evidências Stage 0: merged (`f9cd1281a9f4e5c17f9e39b64b7d1015b9172cb7`); alteração documental, sem mudança de crates Rust ou manifestos Cargo.

**Estado das capacidades:** a persistência e restauração do núcleo do organismo, as séries ambientais bounded e a reconciliação read-only estão disponíveis na `main`. A restauração usa verificação de identidade, schema, digest, hash-chain, sequência e proveniência Journal. Os testes P3 exigem round-trip bit a bit dos campos `f64`.

**Limites ainda ativos:** a PR #39 permite anexar ao manifesto do organismo uma referência validada a um snapshot EnvironmentalSeries v1, por meio do manifesto opcional v2, e restaurá-la como valor detached/read-only; isso não alimenta o controlador e não preenche `environment_state`, `body_topology`, `metabolic_state` ou `temporal_evidence`, que continuam ausentes/null. Leases ativas na última gravação recebem `LeaseInterrupted` durável na inicialização; ExecutionLeaseManager, reservas e handles continuam process-local e não são reconstituídos, nem ocorre replay. A reconciliação de efeitos externos parcialmente concluídos e o caminho Ollama ainda exigem integração. NeuralDNA e NeuralStem permanecem `SpecificationOnly`; genoma executável, hereditariedade e diferenciação ainda não foram demonstrados. O BA BACKBONE possui arquitetura H/S/N especificada e, na `main`, integra UEFI Foundation e descoberta H0.1–H0.4: H0.1 inventário Linux PCI/USB Hosted read-only; H0.2 CPUID do processador atual e presença de GUIDs ACPI/SMBIOS; H0.3 parsers ACPI/SMBIOS puros sobre slices; H0.4 contrato de cobertura de intervalos contra o UEFI Memory Map. PR #44 integrou H0.3/H0.4 no merge `db43b999bdbfcfe008428cc8949694cfc10d3010`, com 94 testes UEFI e 6/6 workflows nos HEADs verificados. A revisão independente foi dispensada por autorização explícita do mantenedor; não houve parecer independente. Isso permanece uma fundação de discovery pré-boot: não há leitura física de payloads, supervisor Sovereign, kernel Native, installer, Bootstrap, kernel handoff, Boot Manager ou Recovery. H0.4 não cria mapping nem autoriza dereferência.

**Validação física:** a evidência de continuidade no SHA `392b425307ce0591e53f4d6d63792597405ebec6` é histórica e vale somente para aquele SHA. A validação do runner EnvironmentalSeries no HEAD atual ainda não foi executada.

O Gate C físico anterior no Zyphon continua limitado ao ensaio de 16 MiB em cgroup v2 no commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`; não comprova enforcement geral. A fonte de verdade é sempre `main`, o SHA usado e as evidências vinculadas a esse SHA.

## 6. Licenciamento

**Materiais originais da BA sob controle do titular:** GNU General Public License, versão 3 somente (**GPL-3.0-only**). A licença permite uso, estudo, modificação, redistribuição e exploração comercial, observadas as obrigações de copyleft aplicáveis, incluindo disponibilização do código-fonte correspondente quando exigida. A GPL não é uma licença não comercial e não transfere a titularidade do copyright.

Essa concessão cobre somente materiais originais cujos direitos o respectivo titular pode licenciar. Python, Rust, PySide6/Qt, bibliotecas, ferramentas, Ollama, modelos, pesos, tokenizers, datasets, fontes, ícones, plugins externos e conteúdo de usuários permanecem sob seus próprios termos. Um modelo baixado pelo Ollama não passa a ser licenciado pelo Ollama nem pela BA.

- [LICENSE](LICENSE)
- [NOTICE](NOTICE.md)
- [Licenciamento detalhado](docs/LICENSING.md)
- [Inventário de terceiros](THIRD_PARTY_NOTICES.md)
- [Registro de ativos originais](docs/PROJECT_IP_REGISTER.md)

Antes de qualquer distribuição, é necessário conferir versões exatas, licenças de dependências transitivas, módulos Qt usados, termos de modelos e conteúdo de cada pacote/plugin. A documentação atual não constitui parecer jurídico nem certificação de conformidade.

## 7. Documentação

- [Arquitetura](docs/ARCHITECTURE.md)
- [Arquitetura da plataforma BA BACKBONE](docs/BA_BACKBONE_PLATFORM_ARCHITECTURE.md)
- [Fundação UEFI do BACKBONE](docs/BA_BACKBONE_UEFI_FOUNDATION.md)
- [Auditoria de integração BACKBONE 2026-12-06](docs/BA_BACKBONE_INTEGRATION_AUDIT_2026-12-06.md)
- [HCIS — compatibilidade e inicialização de hardware](docs/BA_HARDWARE_COMPATIBILITY_AND_INITIALIZATION.md)
- [Tecnologias e funcionamento inicial](docs/TECHNOLOGY_CATALOG.md)
- [Estado de implementação — fonte única](docs/BA_IMPLEMENTATION_STATUS.md)
- [Matriz promessa↔código](docs/BA_PROMISE_VS_CODE.md)
- [Claims Ledger por SHA](docs/BA_CLAIMS_LEDGER.md)
- [Suíte automatizada de validação BA](docs/BA_AUTOMATED_VALIDATION.md)
- [Padrão de erros e continuidade](docs/BA_ERROR_HANDLING_STANDARD.md)
- [K.BA Execution Ledger 0.1](docs/KBA_EXECUTION_LEDGER_V0.1.md)
- [Roadmap BA](docs/BA_ROADMAP.md)
- [Princípios evolutivos](docs/EVOLUTIONARY_PRINCIPLES.md)
- [Pesquisa e validação](docs/RESEARCH_AND_VALIDATION.md)
- [Continuidade integrada P1/P2/P3, ambiente e Ledger](docs/BA_CONTINUITY_INTEGRATED_V0.1.md)
- [Validação de continuidade no Zyphon](scripts/ba_continuity_35_validation.sh)
- [Licenciamento](docs/LICENSING.md)

**Diretriz:** construir uma BA que aprenda a adaptar sua organização ao ambiente, mas que só transforme hipóteses em capacidades após validação técnica, matemática, experimental e de segurança.
