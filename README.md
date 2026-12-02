# BA — Brain Artificial by Kaio

> **Um organismo matemático computacional em desenvolvimento: adaptativo, evolutivo e orientado pelo ambiente físico em que opera.**

A **Brain Artificial (BA)** é uma arquitetura computacional desenvolvimental. Ela não é definida como uma IA convencional nem como um único modelo de linguagem. O objetivo de pesquisa é construir um sistema cuja organização interna possa observar o ambiente computacional, desenvolver especializações, adaptar estratégias e evoluir de forma mensurável, segura e reversível.

**Estado do repositório (baseline do fork):** este repositório é um fork de desenvolvimento independente de [K410Sh4/BA-Brain-Artificial-by-Kaio](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio), criado para reconciliar e validar a evolução da BA sem alterar a origem. O baseline inicial preserva integralmente a árvore e o commit de origem `a48c38292626304a2587ad3a1e07b7cf6b2a398c`, incluindo `LICENSE`, `NOTICE.md` e `THIRD_PARTY_NOTICES.md`. A autoria original e a licença GPL-3.0-only permanecem preservadas.

**Estado de integração:** a branch `main` deste fork começa no snapshot da origem e ainda não recebeu a fila histórica de branches/PRs. PRs citadas em documentos históricos pertencem ao repositório de origem, a menos que sejam explicitamente identificadas como PRs deste fork. O trabalho de reconciliação será promovido por branches e PRs próprias, com testes e evidências associados ao SHA exato.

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

- `main`: baseline documental/governança e BA Core standalone integrado.
- [PR #14 — integração unificada](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/14): consolidação ampla de aplicação, K.BA e subsistemas; aberta e em Draft no snapshot documental.
- [PR #52 — calibração RAPL multi-escala](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/52): experimento BA Core; aberta e em Draft. Preflight local foi reportado como aprovado; sweep completo e análise independente permanecem pendentes.

PR #61 foi integrado à `main`, incorporando a fundação standalone do BA Core. PR #64 foi integrado à `main`, adotando GPL-3.0-only para materiais originais sob controle do titular. Os demais estados acima são snapshots de desenvolvimento, não afirmações de merge na `main`. Consulte [IMPLEMENTATION_STATUS](docs/IMPLEMENTATION_STATUS.md) e [ROADMAP](docs/ROADMAP.md).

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
- [Roadmap](docs/ROADMAP.md)
- [Princípios evolutivos](docs/EVOLUTIONARY_PRINCIPLES.md)
- [Pesquisa e validação](docs/RESEARCH_AND_VALIDATION.md)
- [Licenciamento](docs/LICENSING.md)

**Diretriz:** construir uma BA que aprenda a adaptar sua organização ao ambiente, mas que só transforme hipóteses em capacidades após validação técnica, matemática, experimental e de segurança.
