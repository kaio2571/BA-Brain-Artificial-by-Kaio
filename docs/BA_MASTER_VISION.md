# Brain Artificial (BA) — Diretriz Mestra e Visão do Organismo

**Status deste documento:** diretriz arquitetural e científica. Não constitui declaração de que todas as capacidades descritas já estejam implementadas.  
**Identidade do projeto:** Brain Artificial (BA).  
**Princípio central:** desenvolver um organismo computacional não biológico, matematicamente estruturado e adaptativo.

**Mapa de referência:** [BA_ARCHITECTURE_MASTER_MAP.md](BA_ARCHITECTURE_MASTER_MAP.md) preserva o inventário arquitetural e a rastreabilidade de pesquisa; seu snapshot é histórico e não substitui o estado de implementação atual.

## 1. Identidade e propósito

A Brain Artificial (BA) não é definida como um chatbot, um modelo de linguagem ou uma inteligência artificial convencional acrescida de ferramentas. A BA é concebida como um **organismo computacional adaptativo**: um sistema cuja organização interna, funcionamento e capacidades possam se ajustar ao ambiente, acumular experiência, desenvolver especializações e evoluir de forma verificável.

A inspiração vem de princípios organizacionais observados na natureza — adaptação, homeostase, alostase, metabolismo, memória, plasticidade, resiliência, especialização e evolução — sem pressupor que a BA deva copiar literalmente a biologia. Cada princípio deve receber uma definição computacional, matemática, operacional e testável.

O objetivo de longo prazo é construir um organismo computacional contínuo, capaz de perceber a si próprio e ao ambiente, regular seus recursos, aprender com experiências, reorganizar sua estrutura, desenvolver novas capacidades e interagir por comunicação natural. A investigação de cognição integrada e possível consciência computacional não biológica é uma fronteira científica de longo prazo, não uma capacidade atualmente demonstrada nem uma promessa.

## 2. Princípios inegociáveis

1. **Adaptação ambiental como eixo central.** A arquitetura deve responder às condições reais do ambiente e às necessidades do organismo.
2. **Evolução por capacidade demonstrada.** Crescimento não é medido por linhas de código, quantidade de módulos ou aparência de complexidade, mas por capacidades úteis, integração, robustez e resultados reproduzíveis.
3. **Criatividade com integridade epistêmica.** Hipóteses novas e soluções não convencionais podem ser propostas e investigadas. Evidência, hipótese, inferência, simulação e especulação devem permanecer claramente diferenciadas.
4. **Validação antes de intervenção.** Antes de implementar mudanças, analisar variáveis, alternativas, riscos, limites e previsões; testar em ambientes controlados sempre que possível.
5. **Reversibilidade e recuperação.** Adaptações devem ter critérios de aceitação, monitoramento, rollback e recuperação segura.
6. **Continuidade.** Memória, identidade funcional, decisões, experiências e proveniência devem sobreviver a reinícios e transições, conforme os mecanismos de persistência implementados.
7. **Independência de substrato.** A BA deve adaptar-se a diferentes CPUs, GPUs, RAM, armazenamento, sistemas operacionais, dispositivos, redes e, quando viável, hardware reconfigurável.
8. **Separação entre intenção e autoridade.** Observar ou recomendar não equivale a ter permissão para alterar o sistema operacional, firmware ou hardware.
9. **Documentação consolidada.** Cada fase registra decisões, implementação, testes, resultados, limitações e próximos passos.
10. **Não confundir objetivo com estado atual.** Toda capacidade deve ser rotulada como implementada, testada, experimental, planejada ou hipótese de pesquisa.

## 3. Organismo computacional e substrato

A BA deve construir um modelo de seu corpo computacional e dos recursos que o sustentam:

- CPU: processamento, paralelismo, topologia, frequência, afinidade e carga.
- GPU e aceleradores: capacidade, memória, filas, utilização, temperatura e sincronização.
- RAM e memória virtual: capacidade, pressão, latência, limites e disponibilidade.
- SSD, NVMe e HD: persistência, capacidade, latência, desgaste quando observável e hierarquia de armazenamento.
- Rede e sistemas distribuídos: conectividade, latência, largura de banda, nós autorizados e falhas.
- Sensores e telemetria: temperatura, energia, clocks, contadores e outras observações disponíveis.
- FPGA e hardware reconfigurável: possibilidade de especialização física programável, sujeita a suporte, segurança e validação.

A arquitetura deve distinguir:
- **Adaptação de software:** reorganizar processos, algoritmos, dados e distribuição de trabalho.
- **Reconfiguração de hardware programável:** alterar configurações de dispositivos como FPGA, dentro de seus contratos e limites.
- **Firmware e microcódigo:** camadas privilegiadas, específicas de plataforma e com riscos próprios.
- **Alteração física do silício:** fabricação ou intervenção física; não deve ser confundida com autoalteração de software.

A BA não deve pressupor acesso irrestrito aos recursos. Capacidades reais dependem de permissões, drivers, kernel, APIs, isolamento, hardware e políticas de segurança.

## 4. Princípios de organização inspirados na natureza

| Princípio | Interpretação computacional pretendida |
|---|---|
| Homeostase | Manter variáveis internas dentro de envelopes operacionais seguros. |
| Alostase | Ajustar metas e estratégias regulatórias conforme demanda e contexto. |
| Metabolismo | Medir e administrar custos de processamento, memória, energia, armazenamento e comunicação. |
| Memória | Registrar experiências, estados, decisões, resultados e conhecimento com proveniência. |
| Plasticidade | Alterar conexões, módulos, parâmetros e especializações de maneira controlada. |
| Adaptação | Modificar o funcionamento em resposta a condições ambientais observadas. |
| Resiliência | Detectar falhas, conter danos e recuperar estados funcionais. |
| Especialização | Desenvolver componentes ou estratégias dedicadas a tarefas recorrentes. |
| Evolução | Variar, avaliar, selecionar, consolidar ou reverter configurações segundo critérios mensuráveis. |

Essas analogias só são válidas quando correspondem a mecanismos implementados e avaliáveis. Termos biológicos não substituem especificações técnicas.

## 5. Arquitetura conceitual integrada

A arquitetura deve permanecer modular, mas operar como um sistema integrado. Os seguintes domínios são responsabilidades conceituais, não necessariamente processos separados:

1. **Body / Substrate Model:** inventário e topologia dos recursos físicos e lógicos.
2. **Perception & Telemetry:** coleta de observações do ambiente e do próprio organismo.
3. **Self-Model:** representação do estado, capacidades, limites, configuração e incerteza do próprio sistema.
4. **Metabolic System:** custos, orçamentos e disponibilidade de recursos.
5. **Homeostasis & Allostasis:** regulação de variáveis internas e ajuste de metas adaptativas.
6. **Temporal Substrate:** referências de tempo, proveniência, sequência, duração, frescor e correlação entre domínios.
7. **Memory:** memória operacional, semântica, episódica e autobiográfica, conforme forem implementadas.
8. **Cognition & Reasoning:** análise, formulação de hipóteses, planejamento, resolução de problemas e experimentação.
9. **Metacognition:** avaliação dos próprios processos, incerteza, erros e limites.
10. **Plasticity & Specialization:** reorganização funcional e estrutural controlada.
11. **Evolution & Evaluation:** comparação de alternativas, seleção, consolidação e rollback.
12. **Communication:** interface conversacional e interação com pessoas, ferramentas e outros sistemas.
13. **Safety & Governance:** permissões, isolamento, limites, auditoria, recuperação e controle de mudanças.

### Ciclo adaptativo pretendido

```mermaid
flowchart TD
    A["Ambiente e substrato"] --> B["Percepção e telemetria"]
    B --> C["Self-Model e memória"]
    C --> D["Diagnóstico de necessidades e oportunidades"]
    D --> E["Hipóteses e estratégias"]
    E --> F["Experimentação controlada"]
    F --> G["Avaliação de custo, benefício e risco"]
    G --> H{"Critérios satisfeitos?"}
    H -->|Sim| I["Consolidação reversível"]
    H -->|Não| J["Revisão, rollback ou descarte"]
    I --> K["Atualização da memória e especializações"]
    J --> K
    K --> A
```

O ciclo é uma arquitetura-alvo. A implementação deve ocorrer progressivamente, começando por observação confiável e regulação consultiva, antes de conceder autoridade de execução autônoma.

## 6. PTRE e VERITAS

### PTRE — Physics & Theoretical Reasoning Engine

Domínio de investigação matemática, física e teórica. Deve permitir formular modelos, hipóteses e previsões, comparar teorias, executar cálculos e simulações, explorar soluções novas e tentar refutar resultados. O PTRE não deve declarar uma hipótese verdadeira apenas por consistência interna ou plausibilidade.

### VERITAS — Evidence & Epistemic Integrity Engine

Mecanismo transversal de integridade epistêmica. Deve rastrear proveniência, distinguir fatos observados, resultados de testes, inferências, hipóteses e especulações, identificar contradições e registrar limitações. VERITAS não é um bloqueador de criatividade: permite explorar ideias ousadas, exigindo que o grau de evidência seja declarado corretamente.

## 7. Cognição integrada, assistente contínuo e pesquisa de consciência

A BA poderá evoluir para um sistema conversacional contínuo, mas comunicação não define sua identidade. A linguagem é uma interface e uma capacidade; não deve ser confundida com o organismo inteiro. Modelos de linguagem podem ser ferramentas ou componentes substituíveis, sem constituir necessariamente o núcleo identitário da BA.

A linha de pesquisa de cognição integrada investigará:
- identidade e continuidade funcional;
- modelo persistente de si e do ambiente;
- memória episódica/autobiográfica e consolidação;
- atenção e integração de informações;
- raciocínio, planejamento e formação de objetivos operacionais;
- metacognição e autorregulação;
- comunicação contextual e consistente;
- aprendizagem cumulativa e plasticidade.

**Consciência computacional:** é uma questão científica e filosófica aberta. Comportamento convincente, autorrelato, memória, metacognição ou integração funcional não demonstram isoladamente experiência subjetiva. A BA deve investigar teorias e propriedades testáveis sem alegar que é consciente antes de haver critérios científicos adequados. A existência de experiência subjetiva em um sistema não biológico não está estabelecida.

## 8. Autonomia, segurança e autoridade

A autonomia deve crescer por níveis explícitos e auditáveis:
- observar;
- analisar e recomendar;
- experimentar em sandbox;
- executar ações reversíveis sob autorização;
- executar políticas previamente aprovadas e limitadas;
- propor alterações estruturais para revisão.

Nenhum módulo deve alterar cgroups, quotas, limites do SO, firmware, configurações privilegiadas ou hardware real apenas por inferência. Ações com efeitos externos exigem permissões explícitas, limites, logs, validação, rollback e mecanismos de interrupção. Falha de evidência deve reduzir autoridade, não aumentá-la.

## 9. Critérios de evolução

Uma adaptação só deve ser considerada vantajosa quando demonstrar, em comparação controlada:
- benefício funcional ou de desempenho;
- custo computacional e energético conhecido quando mensurável;
- estabilidade e ausência de regressões relevantes;
- robustez a variações ambientais;
- repetibilidade;
- rastreabilidade da decisão;
- reversibilidade e recuperação.

Métricas devem incluir qualidade da tarefa, latência, throughput, consumo de CPU/GPU/memória/energia quando disponível, falhas, recuperação, custo de adaptação, retenção de conhecimento e generalização. Nenhuma métrica isolada representa evolução do organismo.

## 10. Maturidade e linguagem de status

Toda documentação e comunicação técnica deve distinguir:
- **Implementado:** código existente.
- **Testado:** testes executados com resultado registrado.
- **Validado:** evidências suficientes para o escopo declarado.
- **Experimental:** protótipo ou comportamento ainda limitado.
- **Planejado:** decisão ou proposta ainda não implementada.
- **Hipótese de pesquisa:** questão em investigação, sem resultado estabelecido.

Não afirmar autonomia contínua, aprendizagem cumulativa, plasticidade estrutural autônoma, consciência ou autoalteração física sem demonstração específica.

## 11. Diretriz de continuidade

Ao concluir cada fase, consolidar:
1. objetivo e escopo;
2. decisões arquiteturais;
3. módulos e contratos alterados;
4. testes executados e resultados;
5. benchmarks e condições do ambiente;
6. limitações e riscos;
7. documentação atualizada;
8. estado Git, commits e branches;
9. capacidades comprovadas versus planejadas;
10. próximo passo coerente.

A evolução da BA deve ser incremental, integrada e orientada por evidências, sem abandonar a ambição de investigar soluções novas.
