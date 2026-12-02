# BA — Brain Artificial by Kaio

> **Um organismo matemático computacional em desenvolvimento: adaptativo, evolutivo e orientado pelo ambiente físico em que opera.**

A **Brain Artificial (BA)** é uma arquitetura computacional desenvolvimental. Ela não é definida como uma IA convencional nem como um único modelo de linguagem. O objetivo de pesquisa é construir um sistema cuja organização interna possa observar o ambiente computacional, desenvolver especializações, adaptar estratégias e evoluir de forma mensurável, segura e reversível.

**Estado do repositório (fork, 2026-12-02):** a `main` integra BA Core/Phase 5.3 (PR #2), K.BA Runtime 0.5 (PR #3), Bridge BA Core ↔ K.BA (PR #4), Gate C Runner 0.1 (PR #5) e K.BA Execution Ledger 0.1 (PR #6). HEAD: `489311318032904a9a9150bd7ff2b41206e2e154` (merge da PR #6). Os três workflows pós-merge nesse SHA — Bridge/BA Core, K.BA Runtime e License Policy — concluíram com sucesso ([Bridge](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46869063362), [K.BA](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46869063596), [License Policy](https://github.com/kaio2571/BA-Brain-Artificial-by-Kaio/actions/runs/46869063564)). A prova física Gate C no Zyphon permanece limitada ao ensaio de 16 MiB em cgroup v2 executado no SHA `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`; não comprova enforcement geral nem substitui validação do snapshot composto. O Ledger 0.1 está integrado ao caminho Rust `CognitiveRuntime::execute_with_ledger`, mas ainda não é exposto pelo Host JSONL nem pelo cliente Python. NeuralDNA, NeuralStem e BACKBONE continuam pilares independentes da memória operacional e do Ledger.

## 1. Princípios fundamentais

- **Adaptação ambiental:** a organização e as estratégias devem responder ao ambiente e às necessidades reais.
- **Evolução estrutural:** investigar diferenciação, especialização, reorganização e desenvolvimento de componentes.
- **Homeostase computacional:** manter operação dentro de limites seguros de energia, memória, temperatura, processamento e estabilidade.
- **Evidência antes de promoção:** uma hipótese só avança após comparação com baselines, testes reproduzíveis e análise de incerteza.
- **Plasticidade reversível:** mudanças experimentais precisam de isolamento, versionamento, rollback e avaliação independente.
- **Separação de responsabilidades:** observação física, estimativa, planejamento, execução e enforcement não são a mesma coisa.
- **Respeito à física:** software pode controlar e reorganizar recursos expostos por interfaces autorizadas; não altera arbitrariamente o silício nem elimina limites físicos.

## 2. Arquitetura em níveis

| Nível | Tecnologia | Papel |
|---|---|---|
| Aplicação | Python + PySide6 | Interface, integração e experiência operacional |
| Runtime operacional | K.BA (Rust) | Planejamento, contratos, coordenação, memória operacional e segurança de execução |
| Coordenação cognitiva | ACCA / NAPA | Seleção adaptativa, classificação de capacidades e estratégia |
| Conhecimento | RAG / NeSA | Recuperação documental, proveniência e navegação semântica |
| Especialistas | NeuralModel Hub / adapters | Catálogo, compatibilidade e integração de motores externos |
| Recursos | Adaptive Resource Manager | Estimativas, seleção e gestão lógica de recursos |
| Execução especializada | Neural Elastic Execution | Pesquisa e simulação de políticas de cache e especialistas |
| Desenvolvimento BA | BA Core | Corpo computacional, regiões, sinais, topologia, homeostase e plasticidade em pesquisa |
| Especialização portátil | NeuralPlugin / NeuralInjector | Gerenciamento de plugins e pacotes `.neuralinjector` |
| Visualização e workflows | NeuralMap | Representação e edição de grafos e fluxos |
| Cooperação | Swarm | Arquitetura futura de múltiplos nós autorizados |

As relações entre esses níveis são uma arquitetura-alvo. Nem todas as integrações estão concluídas, e a existência de um contrato ou simulador não prova operação física equivalente.

## 3. Tecnologias em desenvolvimento

### K.BA — runtime operacional
Núcleo Rust que mantém contratos tipados, rede operacional de capacidades, planner, execução por componentes, leases lógicos, persistência e protocolo local com a aplicação Python. É a infraestrutura operacional da BA, não a BA desenvolvimental completa.

**Fase inicial:** K.BA 0.1–0.5 cobre runtime Rust, host persistente e ponte Python, fluxo ACCA, memória persistente e primitives iniciais de segurança de execução. Integração completa com workers e adaptadores adicionais ainda exige validação.

### BA Core — substrato desenvolvimental
Núcleo experimental que representa o corpo computacional: regiões, sub-regiões, unidades, conexões, sinais, ambiente e propriedades observáveis do hardware. A pesquisa inclui topologia, transporte de sinais, homeostase, alostase, telemetria e custo de execução.

**Fase inicial:** estabelecer identidade e invariantes do substrato, observar o host, validar topologia e medir workloads em modo observacional. Medições não autorizam por si só alteração de clocks, tensão, firmware, kernel ou hardware.

### ACCA — Adaptive Cognitive Computation Architecture
Formaliza seleção de estratégias, orçamento, dependências, relevância, evidências e critérios de término. Deve comparar rotas com qualidade equivalente e custo medido.

**Fase inicial:** regras e modelos matemáticos explícitos; parâmetros heurísticos não calibrados não são probabilidades.

### NAPA — Neural Adaptive Plasticity Architecture
Registro e classificação multilabel de áreas/capacidades cognitivas. A versão inicial reaproveita análise semântica e vetor de capacidades; classificação não comprova capacidade e não concede autoridade de execução.

### RAG e NeSA — conhecimento e atlas semântico
RAG ingere e recupera documentos com proveniência. NeSA 0.1 cria fichas por página com resumo extrativo, candidatos lexicais e índice FTS5; as fichas orientam navegação, mas não substituem trechos-fonte como evidência.

### NeuralModel Hub e Adaptive Resource Manager
Catálogo de modelos, descoberta local, compatibilidade, estimativa de memória e seleção condicionada aos recursos. Estimativas e reservas lógicas não equivalem a quotas físicas nem garantem placement em GPU.

### Neural Elastic Execution
Laboratório de políticas de cache e execução de especialistas. A fase inicial é simulação com traces sintéticos e políticas de referência; desempenho real exige traces de runtime e medições físicas.

### NeuralMap, NeuralPlugin e NeuralInjector
NeuralMap representa grafos e workflows. NeuralPlugin gerencia especializações instaláveis. NeuralInjector define e implementa o formato portátil `.neuralinjector` e a especificação NIP. O formato do pacote não transfere direitos sobre os conteúdos empacotados.

### Pesquisa de desenvolvimento: NeuralDNA, NeuralStem e sono computacional
São linhas conceituais para hereditariedade/blueprints, orquestração do desenvolvimento e ciclos de consolidação, simulação e reorganização. O ciclo de sono computacional ainda é proposta: não executa durante S3/S4; pode futuramente usar janelas de atividade e despertares programados se o sistema operacional e o hardware oferecerem suporte.

## 4. Arquitetura de adaptação e segurança

A BA deve separar cinco operações:

1. **Observar:** coletar fatos com fonte, unidade, escopo, timestamp e estado de confiança.
2. **Estimar:** inferir custo, capacidade e incerteza sem confundir estimativa com medição.
3. **Planejar:** comparar estratégias sob limites e objetivos definidos.
4. **Experimentar:** executar primeiro em simulação ou shadow mode; depois em sandbox com limites.
5. **Promover:** aceitar somente resultados reproduzíveis, com rollback e autorização apropriada.

A telemetria RAPL mede energia do domínio exposto pelo processador (por exemplo, Package ou Core), não energia exclusiva da BA. Domínios aninhados não devem ser somados. Os resultados são condicionados ao host, workload, versão, duração e protocolo.

## 5. Estado de desenvolvimento e fonte de verdade

- `main`: BA Core com Phase 5.3, K.BA Runtime 0.5 e Bridge tipado integrados.
- PR #2: integração da regulação temporal do BA Core — merged.
- PR #3: fundação operacional K.BA Runtime 0.5 — merged.
- PR #4: fronteira tipada BA Core ↔ K.BA — merged.
- HEAD da `main`: `941b837fa5a6859c9f1a171c4edf451e459d568d`.
- CI pós-merge no HEAD atual: Bridge/BA Core, K.BA Runtime e License Policy — 3/3 success.
- Branch `phase/gate-c-runner-v0.1`, commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`: runner, suíte de validação e testes auxiliares; Gate C físico aprovado no Zyphon nesse SHA. A branch segue em PR #5, fora da `main`.
- Evidência física: preflight PASS; escopo systemd com MemoryHigh=3 GiB, MemoryMax=4 GiB e MemorySwapMax=0; mmap de 16 MiB contabilizado integralmente; memory.current retornou ao baseline; contadores OOM sem incremento.
- Próxima dependência: Execution Ledger durável, recuperação após encerramento abrupto e integração com Guardian/Journal/leases.

PRs históricas de outros repositórios ou branches não devem ser interpretadas como integradas neste fork. A fonte de verdade é sempre a branch `main`, o SHA atual e as evidências associadas a esse SHA.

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
- [Tecnologias e funcionamento inicial](docs/TECHNOLOGY_CATALOG.md)
- [Estado de implementação](docs/IMPLEMENTATION_STATUS.md)
- [Suíte automatizada de validação BA](docs/BA_AUTOMATED_VALIDATION.md)
- [Padrão de erros e continuidade](docs/BA_ERROR_HANDLING_STANDARD.md)
- [K.BA Execution Ledger 0.1](docs/KBA_EXECUTION_LEDGER_V0.1.md)
- [Roadmap](docs/ROADMAP.md)
- [Princípios evolutivos](docs/EVOLUTIONARY_PRINCIPLES.md)
- [Pesquisa e validação](docs/RESEARCH_AND_VALIDATION.md)
- [Licenciamento](docs/LICENSING.md)

**Diretriz:** construir uma BA que aprenda a adaptar sua organização ao ambiente, mas que só transforme hipóteses em capacidades após validação técnica, matemática, experimental e de segurança.
