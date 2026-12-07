# BA — Mapa Arquitetural Mestre, Registro de Pesquisa e Plano de Consolidação

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

> **Port documental seletivo para o fork (2026-12-07):** fonte upstream [PR #68](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/68), branch `docs/ba-complete-architecture-map-v1`, HEAD `e7dcf9070c66e7853b7519c7689edcb2c10d780a`. A PR upstream estava aberta e não merged no momento da auditoria; este arquivo foi portado seletivamente sob a licença declarada, sem importar sua branch ou histórico de commits. **O conteúdo preserva o snapshot histórico de 2026-11-23.** Use [BA_IMPLEMENTATION_STATUS.md](BA_IMPLEMENTATION_STATUS.md) e [BA_CLAIMS_LEDGER.md](BA_CLAIMS_LEDGER.md) como fontes atuais de maturidade/evidência; o estado do BACKBONE foi atualizado após PR #47 e merge `ddd21b3d59682df1716ecd5ccf029b14b00ccb64` (H0.6 PCI configuration discovery read-only). H0.5 foi integrado pela PR #45; H0.4.1 foi integrado pela PR #46. H0.6 passou 160 testes, Clippy default/QEMU, PE/COFF e QEMU/OVMF com marcador emitido após config read no code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974`. A capacidade é bounded e não inclui writes, BAR/MMIO/I/O/DMA, interrupts, driver binding ou identidade física persistente. Propostas, branches e PRs históricas neste mapa não devem ser interpretadas como capacidades integradas atuais.


**Tipo:** documento normativo de arquitetura e rastreabilidade.  
**Snapshot de auditoria:** 2026-11-23.  
**Base examinada:** `main` em `a48c38292626304a2587ad3a1e07b7cf6b2a398c`, PRs abertas/fechadas relacionadas e documentação das branches de arquitetura.  
**Regra de leitura:** este mapa consolida a pesquisa e os contratos pretendidos; não transforma código de branches em código integrado nem converte hipóteses em capacidades comprovadas.

## 0. Propósito e regra de completude

Este documento é o inventário de referência para evitar que decisões, módulos, experimentos ou dependências arquiteturais desapareçam durante a consolidação. Ele reúne:

1. identidade da BA e fronteiras entre organismo, runtime e plataforma;
2. subsistemas já integrados, em branches/PRs e em pesquisa;
3. resultados experimentais e limites conhecidos;
4. ownership dos dados e contratos entre módulos;
5. arquitetura imunológica, segurança, proveniência e evolução;
6. sequência de integração, gates e registro de decisões abertas.

**“Consolidar toda a arquitetura” significa preservar e reconciliar toda a pesquisa em uma arquitetura coerente e rastreável. Não significa mesclar todas as branches em um único commit, declarar todas as propostas implementadas ou integrar código sem revisão.** A main é a linha de integração; branches são unidades de desenvolvimento e evidência. Cada integração deve ser seletiva, testável, reversível e baseada em dependências.

### Vocabulário de maturidade

| Estado | Significado |
|---|---|
| Integrado | O código/documento está na main no SHA auditado. |
| Implementado em branch | Existe implementação identificável, mas não está na main. |
| Experimental | Existe protótipo, benchmark ou simulador isolado; não prova integração nem benefício geral. |
| Especificado | Contratos e desenho documentados, sem implementação validada. |
| Proposto | Direção de pesquisa sem contrato ou implementação suficiente. |
| Validado no escopo | Testes/experimentos passaram dentro do escopo declarado; não implica validação física ou generalização. |
| Pendente/inconclusivo | Evidência insuficiente, conflito, revisão ou teste ainda necessário. |

Nenhum estado deve ser promovido por inferência a partir do nome de uma branch, título de PR, quantidade de arquivos ou CI de uma dependência diferente.

### 0.1 Snapshot de integração GitHub — 2026-11-23

A fotografia abaixo é o estado das PRs consultado nesta auditoria. Ela não altera a regra de que somente a main contém código integrado.

| PR | Escopo | Estado observado | Base |
|---|---|---|---|
| #14 | Integração K.BA / Cognitive Core / plataforma | Aberta, Draft; 225 arquivos | main |
| #51 | Identidade de benchmark | Aberta, pronta para revisão | main |
| #52 | Campanha RAPL multi-escala | Aberta, Draft | #51 |
| #61 | BA Core standalone | Merged | main |
| #63 | BACKBONE UEFI Foundation | Aberta, Draft | main |
| #64–#66 | Licença, CI de licença e hardening RAPL | Merged | main |
| #67 | Consolidação documental de organismo/recursos/segurança | Aberta, Draft | main |
| #68 | Mapa arquitetural mestre e rastreabilidade | Aberta, pronta para revisão | main |
| #69 | Auditoria estatística da campanha RAPL | Aberta, Draft | #52 |
| #70 | Phase 5.3 — Temporal Resource Regulation | Aberta, Draft | main |
| #71 | Phase 5.4 — Adaptive Checkpoint | Aberta, Draft | #70 |
| #72 | Phase 5.5 — Adaptive Remediation / Shadow | Aberta, Draft | #71 |
| #74 | First Vertical Cycle — integração determinística BA Core | Aberta, Draft | #72 |

As cadeias empilhadas não devem ser tratadas como PRs independentes: #51 → #52 → #69 e #70 → #71 → #72 → #74. A #74 adiciona a primeira fatia vertical determinística dos subsistemas do BA Core e permanece Draft sobre #72. A PR #14 exige decomposição e revisão seletiva; sua quantidade de arquivos não é evidência de integração completa.

No HEAD consultado, os workflows associados a #14, #51, #52, #63 e #70–#72 concluíram com sucesso. A PR #74 também passou License Policy e BA Core nos toolchains stable e 1.75; cada um aprovou 295 testes da biblioteca, 4 testes de exemplo e execução explícita do probe vertical sintético. Para #67 e #68, os workflows consultados foram os de política de licença. CI verde prova somente os checks executados no commit correspondente; não substitui revisão do diff, validação física nem integração na main.

HEADs consultados para a cadeia adaptativa:
- #70: 57d53659a887f98a8e3aa61623182c76517078cf
- #71: 8340f88e57aa3d58b98f8dbe02eef88f6cb5c64c
- #72: c86d0408508e276841893a1c249a0bd14510bf8c

A validação física 5.5.3 no Zyphon ocorreu em commit anterior da #72 (698771a1abd2d325856cf13cb3d79a4f6cac0602). A atualização documental posterior passou CI, mas não deve ser descrita como uma nova execução física.

## 1. Identidade da Brain Artificial

A **Brain Artificial (BA)** é concebida como um organismo computacional não biológico, matematicamente estruturado, adaptativo e desenvolvimental. Seu eixo é a adaptação da organização interna ao ambiente em que opera: recursos físicos, carga, disponibilidade, topologia, sinais, tarefas, falhas, histórico e incerteza.

A BA não é definida como uma IA convencional, chatbot, LLM, Transformer ou coleção de ferramentas. Modelos externos podem fornecer capacidades especializadas, mas não definem a identidade do organismo.

### 1.1 Três entidades que não devem ser confundidas

- **BA — organismo:** estado desenvolvimental, corpo computacional, regiões, nichos, unidades, sinais, topologia, metabolismo, regulação, memória, plasticidade e evolução.
- **K.BA — runtime operacional:** coordenação, contratos, planejamento, execução, persistência operacional, leases, controle de tarefas e interfaces com provedores.
- **AILocal Universal — plataforma:** aplicação, interface, instalação, configuração, gerenciamento de modelos, conhecimento, ferramentas, plugins e experiência de uso.

K.BA hospeda e coordena capacidades da BA, mas não deve se apropriar da fonte de verdade do estado desenvolvimental do organismo. A plataforma pode administrar K.BA e componentes, mas não é o organismo. Um LLM é um provedor substituível, não o núcleo identitário.

### 1.2 Princípios invariantes

1. Adaptação ambiental precede otimização abstrata.
2. Observação, estimativa, previsão, decisão, execução e enforcement são estágios diferentes.
3. Estado adquirido, estado epigenético/desenvolvimental e genótipo herdável são domínios distintos.
4. Mudanças estruturais são versionadas, testadas em isolamento e reversíveis.
5. Diversidade e funções raras são preservadas até que sua remoção seja demonstravelmente segura.
6. Nenhuma capacidade é inferida apenas de score heurístico, nome de modelo ou presença de hardware.
7. Falha de evidência reduz a autoridade disponível; nunca a aumenta.
8. Limites físicos, de permissão, firmware, driver e sistema operacional são respeitados.
9. Cada afirmação de desempenho ou eficiência exige baseline, protocolo, incerteza e proveniência.
10. A arquitetura pode ser ousada; a classificação da evidência deve ser conservadora.

## 2. Arquitetura integrada por planos

A arquitetura é organizada em planos lógicos. Eles podem compartilhar processo quando isso for mais eficiente, mas mantêm ownership e contratos distintos.

### 2.1 Plano de corpo, percepção e metabolismo — BA Core

Responsável por representar o organismo e o substrato em que ele existe:

- **Body Topology:** regiões, sub-regiões, unidades, relações, adjacência, hierarquia e conectividade.
- **Body Awareness / Body Survey:** inventário observacional de dispositivos e capacidades expostas pelo host.
- **Signal Ecology:** sinais locais, transporte, propagação, custo e estado ambiental.
- **Homeostasis:** limites internos de viabilidade e proteção de invariantes.
- **Allostasis:** ajuste antecipatório de metas e taxas dentro dos limites homeostáticos.
- **Hardware Telemetry:** observações tipadas com provider, unidade, escopo, dispositivo, relógio, frescor, status e proveniência.
- **Self-Model:** composição de observações sem apagar origem ou misturar domínios temporais.
- **Metabolic Model:** orçamentos consultivos condicionados à qualidade e compatibilidade das evidências.
- **Execution Cost / Shadow Bridge:** correlação experimental de workload com custo observado, sem atribuição indevida de energia do host à BA.
- **Temporal Substrate:** sequência, relógio, duração, frescor, domínio temporal e correlação válida entre amostras.

Estado integrado: a fundação standalone do BA Core foi integrada pela PR #61; a cadeia de custo/proveniência RAPL foi integrada pelas PRs #45–#50 e hardening #66. O caminho de feedback permanece consultivo. A identidade estável de benchmark (#51) e a calibração multi-escala (#52) permanecem em branches. A regulação temporal da PR histórica #62 foi portada seletivamente para a linha principal pela PR #70; checkpoint (#71) e remediação Shadow (#72) continuam empilhados sobre ela, abertos e não integrados.

### 2.2 Plano operacional — K.BA

Responsável por transformar solicitações em trabalho executável sob contratos e limites:

- Rust Cognitive Runtime e Runtime Host;
- grafo operacional de capacidades e componentes;
- planner e seleção constrained;
- execução sequencial/paralela conforme contrato e leases;
- deadlines, cancelamento, admissão, filas, back-pressure e fairness;
- eventos, traces, persistência, snapshots e recuperação;
- adaptadores para ferramentas e modelos;
- ponte Python/JSONL com a aplicação.

K.BA não deve duplicar topologia corporal, inventário de sensores ou estado hereditário da BA. Ele consome snapshots/decisões por interfaces tipadas e mantém a autoridade operacional sobre execução de tarefas.

### 2.3 Plano de coordenação cognitiva

- **ACCA — Adaptive Cognitive Computation Architecture:** seleção de estratégia, decomposição, cobertura de requisitos, dependências, orçamento, custo, risco e critérios de término.
- **NAPA — Neural Adaptive Plasticity Architecture:** registro e classificação multilabel de áreas/capacidades e intenção.
- **Cognitive Core:** entrada, análise, decomposição de tarefas, ferramentas determinísticas, planner, execução e trace.
- **Validation Layer:** avaliação independente do resultado, evidência, critérios de aceitação e feedback limitado.

ACCA seleciona estratégias no grafo operacional; não substitui a arquitetura interna de um modelo neural. NAPA classifica/propõe áreas; não executa nem concede permissões. Scores heurísticos não são probabilidades calibradas.

### 2.4 Plano de conhecimento e memória

- **Knowledge Runtime / RAG:** ingestão explícita, parsing, chunking, indexação, recuperação híbrida, trechos citáveis e proveniência.
- **NeSA — Neural Semantic Atlas:** catálogo de páginas, resumos extrativos, conceitos lexicais candidatos e navegação FTS5.
- **Memória operacional K.BA:** estado de execução, eventos, snapshots e continuidade de tarefas.
- **Memória episódica/autobiográfica da BA:** experiências, decisões, contexto e resultados ao longo do tempo, ainda exigindo contrato canônico.
- **Memória semântica:** conhecimento consolidado com origem, data, relações, suporte e contradições.
- **Memória desenvolvimental:** linhagem, blueprint, estado epigenético e fenótipos; não deve ser misturada à memória operacional.

Recuperação de um trecho não comprova sua verdade. Hash e offset demonstram vínculo/integridade do trecho, não entailment, ausência de contradição ou correção da alegação. Conteúdo recuperado é dado não confiável e não recebe autoridade de instrução.

### 2.5 Plano de especialistas, modelos e recursos

- **NeuralModel Hub:** catálogo de modelos, motores, metadados, capacidades e compatibilidade.
- **Adaptive Resource Manager:** estimativa de memória/custo, elegibilidade e sugestão de placement.
- **HardwareProfiler:** compatibilidade e recursos expostos pelo host, separado do BodySurvey, mas com contratos de proveniência compartilháveis.
- **Neural Elastic Execution:** simulador e futura política de cache/execução elástica de especialistas.
- **Engine Adapters:** Ollama, llama.cpp e outros backends por interfaces substituíveis.
- **GPU/accelerator layer:** só considera placement real quando runtime/driver confirmar residência, VRAM e execução.

A estimativa de tamanho do modelo não é consumo medido. Parâmetros totais continuam relevantes para armazenamento dos pesos mesmo em MoE; número de parâmetros ativos não equivale a memória total residente. Estimativa de KV cache só é válida para arquiteturas e metadados suportados. `hybrid` é sugestão, não prova de offload. Leases são reservas lógicas, não quotas físicas.

### 2.6 Plano de desenvolvimento e evolução

- **NeuralDNA:** blueprint/genótipo versionado, parâmetros desenvolvimentais, reaction norms e hereditariedade.
- **NeuralStem:** orquestração de unidades progenitoras, diferenciação, linhagem e desenvolvimento regional.
- **Environmental Assessment:** calibração de pistas, confiabilidade, horizonte preditivo, volatilidade, previsibilidade e erro.
- **Regional Niches:** microambientes heterogêneos e políticas locais.
- **Spatial Communication:** topologia, atrasos, perda, custos e fronteiras de comunicação.
- **Morphogen-like Signal Fields:** campos contínuos com produção, transporte, difusão, degradação, uptake, sensibilidade e exposição.
- **Plasticity:** mudança funcional/estrutural adquirida, com reversibilidade declarada.
- **Evolution:** seleção, recombinação, mutação e mudança de meta-parâmetros somente com evidência acumulada e linhagem.
- **Neural Sleep / REM:** consolidação e laboratório isolado de hipóteses e variantes.

Não confundir plasticidade operacional (rotas, pesos de prioridade, cache), estado desenvolvimental adquirido (expressão/epigenética) e alteração hereditária do NeuralDNA. Experiência adquirida não altera genótipo automaticamente.

### 2.7 Plano de interface, visualização e distribuição

- **Desktop/UI:** configuração, inspeção, chat, conhecimento, modelos e observabilidade.
- **NeuralMap:** visualização/edição de grafos e workflows; não é fonte de verdade.
- **NeuralPlugin Manager:** ciclo de vida de plugins.
- **NeuralInjector Engine:** validação e aplicação de componentes compatíveis.
- **NIP — NeuralInjector Package Specification:** pacote portátil `.neuralinjector`; extensão oficial, não `.ailu`.
- **Workflow/Knowledge/Adapter/Optimization plugins:** componentes declarativos, com autores/licenças e compatibilidade explícitos.

NIP 0.1.0 é proposta inicial; o leitor/escritor parcial não equivale a instalador seguro completo. Arquivos desconhecidos não podem ser executados. Scripts arbitrários não são executados automaticamente. Pacotes devem ser inspecionados em dry-run, verificados, instalados transacionalmente e revertidos em caso de falha.

### 2.8 Plano de plataforma e sustentação — BA BACKBONE

O BA BACKBONE é a infraestrutura basal de sustentação, autoridade operacional e continuidade da plataforma computacional. Não é sinônimo de bootloader, hypervisor, kernel ou sistema operacional. Esses são mecanismos possíveis dentro de uma implementação, não a definição da arquitetura.

A hierarquia conceitual é: **Hardware físico → BA BACKBONE → Ambiente Operacional → Brain Artificial**. O **Neural Backbone** permanece como a infraestrutura de comunicação/coordenação interna dos órgãos do organismo e não deve ser confundido com o BA BACKBONE.

Três modalidades oficiais são preservadas:

1. **H — Hosted:** SO convencional hospeda o BACKBONE; o SO conserva autoridade física. O BACKBONE observa e administra somente seus serviços/processos e escopos explicitamente concedidos.
2. **S — Sovereign:** o BACKBONE inicia como supervisor de plataforma e administra domínios isolados, incluindo SOs convidados. Requer mecanismo de virtualização ou controle equivalente, isolamento de memória/interrupções/dispositivos e política de ownership.
3. **N — Native:** o BACKBONE sustenta um BA Operating Environment nativo, com kernel/base de kernel e serviços desenvolvidos ou adaptados para o organismo. Pode coexistir com ambientes convidados opcionais.

A decomposição lógica inclui Boot & Trust Infrastructure, Platform Supervisor, Platform Control Plane, Resource Authority, Hardware Service Domains, Integrity Supervisor, Fault Containment, Recovery & Continuity e Operating Environment Manager. A separação é de responsabilidades; não exige um processo/binário para cada componente.

**Fonte normativa:** [BA BACKBONE — Platform Architecture](BA_BACKBONE_PLATFORM_ARCHITECTURE.md), que especifica modos H/S/N, níveis A0–A4 de autoridade, contratos candidatos, integração BA Core/K.BA, lifecycle UEFI, gates e ADRs.

**Estado de implementação:** PR #63 contém pacote UEFI x86_64 isolado, aplicação no_std, inventário de firmware/memória/Device Path/Block I/O, parser de topologia, validação PMBR/GPT e probe read-only opt-in, com QEMU/OVMF e testes no escopo declarado. Não contém instalador completo, Bootstrap, Boot Manager, kernel loader, handoff, chamada a ExitBootServices(), Platform Supervisor, hypervisor, drivers operacionais, Recovery completo nem boot físico de ponta a ponta. Mantém Rust 1.91 separado; não deve elevar o MSRV Rust 1.75 do BA Core.

A modalidade H também não está completa como serviço de sustentação: os providers read-only do BA Core e a evidência de cgroup 5.5.3 são fundação observacional, não um BACKBONE hospedado completo. O cgroup Flatpak observado no Zyphon não é delegado nem um workload BA autorizado.

### 2.9 Plano de segurança e imunologia computacional

A arquitetura imunológica é uma defesa em profundidade, não uma promessa de imunidade universal:

- **BA-IIS:** identidade imunológica/integridade de componentes e processos.
- **BAAnticorpus:** corpus de assinaturas, comportamentos e indicadores de anomalia, com proveniência e atualização controlada.
- **ABM / ATM:** modelos de ameaça e mecanismos de defesa/mitigação (nomes e escopo devem ser normalizados em ADR antes de implementação).
- **BIM:** monitoramento de integridade e comportamento.
- **PSA:** autoridade/política de segurança protegida e separação de privilégios.
- **BBIM:** bootstrap/boot integrity monitoring.
- **BA-CMC:** contenção, recuperação e continuidade metabólica sob falhas.

Cada processo/componente pode receber identidade composta por ID estável, digest do artefato, versão, origem, permissões, dependências, estado e linhagem. A identidade não é apenas um nome ou hash isolado. Processos autorizados podem ser comprometidos; assinatura não prova comportamento benigno. Antivírus e EDR são camadas externas complementares. Compatibilidade significa coexistência por APIs e menor privilégio, não evasão, desativação ou imunidade a todos os produtos.

### 2.10 Plano de integração humana — NeuroBridge / BCI

NeuroBridge define interoperabilidade vendor-neutral com dispositivos BCI autorizados:
- adapter de fornecedor e interface documentada;
- evento de intenção normalizado;
- consentimento, privacidade e gateway de segurança;
- confirmação do usuário para ações de risco;
- calibração co-adaptativa e botão de interrupção/reset.

PR #21 é proposta arquitetural. Não existe integração de implante, aquisição neural, estimulação ou funcionalidade médica implementada. A documentação pública analisada não autoriza assumir API externa do Neuralink N1; adaptadores de fornecedor permanecem placeholders até interface oficial e autorização.

### 2.11 Pesquisa transversal — PTRE e VERITAS

- **PTRE — Physics & Theoretical Reasoning Engine:** formalização matemática/física, simulação, análise dimensional, consistência, previsões e tentativa de refutação.
- **VERITAS — Evidence & Epistemic Integrity:** proveniência, classificação do tipo de evidência, contradições, incerteza, validade temporal, linhagem e rastreabilidade de decisões.

VERITAS deve distinguir: observação direta, dado derivado, teste, simulação, inferência, hipótese, opinião e especulação. PTRE pode produzir resultados matematicamente consistentes que não correspondem ao mundo; VERITAS preserva essa distinção. Ambos são responsabilidades arquiteturais, não engines executáveis integradas no snapshot.

### 2.12 Plano distribuído — Swarm

Swarm é a futura coordenação entre nós autorizados:
- identidade e pareamento explícitos;
- Control Plane separado do Data Plane;
- autenticação e transporte criptografado;
- capacidades e políticas por nó;
- quotas, timeout, cancelamento e auditoria;
- tarefas independentes/Map-Reduce;
- integridade, retomada, reconciliação e tolerância a falhas.

Descoberta de peer não é autorização. Shell remoto arbitrário fica desabilitado por padrão. Conteúdo remoto é não confiável. Não há rede Swarm validada na main.

## 3. Fluxo integrado e contratos de autoridade

### 3.1 Ciclo adaptativo

```text
Ambiente + hardware
  -> Observadores/Providers
  -> TelemetryBatch com unidade, escopo, relógio, frescor e origem
  -> Self-Model / VERITAS
  -> estimadores de capacidade, custo, incerteza e risco
  -> Homeostase (limites invioláveis)
  -> Alostase (metas e taxas dentro dos limites)
  -> ACCA/K.BA (planejamento e seleção)
  -> execução por executor/adaptador autorizado
  -> traces, resultados e custos
  -> validação independente
  -> memória/experiência adquirida
  -> plasticidade operacional reversível
  -> laboratório de desenvolvimento isolado
  -> NeuralStem/NeuralDNA candidato
  -> avaliação comparativa, linhagem e rollback
  -> promoção autorizada
```

### 3.2 Contratos transversais obrigatórios

Cada observação deve declarar: `metric_id`, valor, unidade, escopo, dispositivo, provider, relógio/domínio, timestamp/tick, frescor, status (measured/estimated/unavailable/stale/faulted/permission-denied), confiança quando estimada, versão do schema e proveniência.

Para observações e ações de plataforma, acrescentar modalidade H/S/N, identidade da instância/boot, sujeito e alvo, escopo de recurso, nível de autoridade, referência da concessão, validade, executor e receipt. Uma declaração caller-owned não prova delegação do kernel; uma proposta Shadow não constitui autorização; uma métrica observada não implica capacidade de enforcement.

Cada estimativa deve declarar: entradas, método/versão, suposições, faixa de incerteza, validade, domínio de aplicação e critérios de invalidação.

Cada decisão deve declarar: objetivo, restrições, alternativas, evidência usada, política/versão, orçamento, riscos, motivo da escolha e condição de parada.

Cada ação deve declarar: executor, capacidade autorizada, escopo, limite, deadline, cancelamento, idempotência, efeitos colaterais, log e estratégia de recuperação.

Cada alteração desenvolvimental deve declarar: genótipo/blueprint pai, mudança, parâmetros, ambiente, seeds, métricas, baseline, testes, custo, incerteza, aprovação, snapshot e rollback.

### 3.3 Ownership — uma fonte de verdade por domínio

| Dado | Dono canônico | Consumidores |
|---|---|---|
| Topologia e estado desenvolvimental do corpo | BA Core | K.BA, NeuralMap, telemetria |
| Observações físicas tipadas | providers de telemetria / BA Core | Self-Model, estimadores, K.BA |
| Planejamento/execução operacional | K.BA | aplicação, ACCA, adaptadores |
| Catálogo/classificação de capacidades | NAPA/registries | ACCA, K.BA, UI |
| Evidências documentais | Knowledge/RAG + VERITAS | ACCA, Cognitive Core, PTRE |
| Memória de execução | K.BA | runtime host |
| Memória experiencial/desenvolvimental | domínio BA definido por contrato | NeuralDNA/NeuralStem, pesquisa |
| Genótipo e linhagem | NeuralDNA | NeuralStem, sandbox de evolução |
| Fenótipo e linhagem regional | NeuralStem | BA Core, avaliações |
| Plugins e artefatos portáteis | NeuralPlugin/NIP | plataforma, NeuralInjector |
| Identidade e autoridade de segurança | BA-IIS/PSA (propostos) | todos os planos por interfaces |
| Evidência e classe epistêmica | VERITAS (proposto) | todos os planos |

## 4. Regras de recursos, adaptação e sobrevivência

1. **Ordem de decisão:** medir/observar → estimar → planejar → reservar logicamente → executar com autorização → medir resultado.
2. **Orçamento:** RAM, VRAM, CPU, armazenamento, energia, temperatura, rede e interconexões são dimensões separadas; não somar métricas sobrepostas.
3. **Memória:** separar RSS, peak RSS, memória virtual, cgroup current/limits, RAM do sistema, page cache e VRAM. Cgroup hierárquico não é atribuição exclusiva do processo.
4. **CPU:** telemetria de sistema não é consumo do processo BA. Quota efetiva só existe quando o mecanismo de enforcement confirma a aplicação.
5. **Energia:** RAPL Package inclui o pacote CPU e Core é domínio aninhado; não somar os domínios. Energia do pacote não é energia exclusiva da BA.
6. **Incerteza:** desconhecido não é zero; stale, negado, não suportado e falha permanecem estados explícitos.
7. **Degradação graciosa:** quando GPU/VRAM/telemetria falhar, usar rota CPU/RAM somente se elegível; reduzir concorrência, contexto, frequência de observação e tarefas não essenciais; persistir checkpoints; interromper ações não seguras.
8. **Falha crítica:** perda de clock, inconsistência de armazenamento, temperatura fora do envelope ou perda de identidade deve suspender promoção e operações que dependem da evidência.
9. **Interrupção física:** remoção de CPU, falha elétrica ou superaquecimento severo não pode ser “sobrevivido” pelo software em execução. O requisito realista é preservar estado persistido, detectar falha no reinício e recuperar em outro substrato compatível.
10. **Hardware reconfigurável:** FPGA e dispositivos programáveis podem receber configurações assinadas e validadas quando interfaces e permissões existirem. Isso não equivale a reescrever o silício da CPU/GPU.
11. **Computador fraco/offline:** BA Core mínimo deve poder operar sem LLM, GPU ou rede; capacidades avançadas são módulos opcionais. “Offline” reduz dependências externas, não elimina dependência do firmware/OS para drivers e isolamento quando usados.
12. **Sono:** CPU não executa durante S3/S4. Sono profundo/REM é um ciclo de manutenção em janelas ativas ou wake timers suportados, com estado persistido e validação no despertar.

Os envelopes preliminares de RAM documentados em `BA_COMPUTATIONAL_RESOURCE_MODEL.md` são metas, não medições. Nenhum orçamento é promovido a default de produção sem perfil binário, peak RSS, workload e ambiente medidos.

## 5. Registro de pesquisa e linhagem das PRs

A tabela é um índice de rastreabilidade, não uma ordem automática de merge.

| Linha | PR/artefato | Conteúdo pesquisado | Estado no snapshot auditado | Gate/pendência |
|---|---|---|---|---|
| Governança/arquitetura | #53 | Arquitetura, catálogo, roadmap, princípios evolutivos, pesquisa e licenciamento | Integrada | Evoluir sem apagar histórico |
| BA Core | #25–#44 | contratos, substrato espacial, benchmarks, sinais, homeostase, alostase, body awareness, simulação, telemetria e topologia | Snapshot consolidado seletivamente em #61; nem todos os commits intermediários são merge separado | Manter documentos de versão e testes |
| Custo/energia | #45–#50, #66 | perfis de custo, validação, shadow bridge, proveniência e coletor RAPL read-only/hardening | Integradas | Identidade estável #51 e validação multi-campanha ainda pendentes |
| Identidade de benchmark | #51 | commit, tree ID de ba_core, fingerprint de host, schema CSV 4 e perfil de build | Aberta, pronta para revisão; não integrada | Cargo PROFILE não identifica nome customizado; target/flags/features efetivos devem entrar ou ser restringidos; igualdade das faixas RAPL package/core limita elegibilidade |
| Calibração multi-escala | #52 | sweep 5 workloads × 4 escalas × 5 pares = 100 pares; separação intercepto/marginal | Draft, não integrada | Dados brutos e campanha independente; reset-vs-stateful, incerteza e predição held-out |
| Self-Model/telemetria | #55–#60 | procfs, RSS/cgroup v2, fronteira mount-root, composição multi-provider, orçamento cgroup e feedback consultivo | PRs empilhadas fechadas sem merge individual; snapshot consolidado via #61 | CPU System não é BA; RAM estimada com confiança 0.0 não habilita budget; validar host Arch; feedback continua advisory |
| BA Core standalone | #61 | extração seletiva do crate e docs do substrato | Integrada | Fronteira BA Core/K.BA preservada |
| Regulação temporal | #62 | clock domains, BOOTTIME/monotonic, sequência, frescor, adaptive cycle e feedback alostático temporal | Draft, não integrável no snapshot anterior | Rebase/sync com main, auditar clock/suspend semantics, sequência e regressões |
| BACKBONE | #63 | UEFI x86_64, inventário, Device Path, GPT probe e QEMU/OVMF | Draft | Rebase, gates, revisar dependência Rust 1.91 separada e testar hardware físico antes de alegações |
| Aplicação + K.BA + Cognitive Core | #14 | 225 arquivos: UI PySide6, Rust runtime, bridge, RAG, NAPA, NeSA, Hub, ARM, NeuralMap, plugins e pipelines | Draft, 225 arquivos, divergente; não integrada | Não mesclar integralmente; decompor em pacotes autônomos com testes e ownership |
| NeuralStem / NeuralDNA | #15–#24 | diferenciação, linhagem, avaliação ambiental, reaction norms, antecipação, nichos, topologia, campos de sinal e acoplamento regional | PRs empilhadas em branches; nenhuma integrada na main | Preservar experimentos, corrigir métricas/contagens, validar CI e integrar primitivas por ordem |
| NeuroBridge / BCI | #21 | interoperabilidade vendor-neutral, consentimento, intents e limites de fornecedor | Draft, proposta | Sem implante/API proprietária presumida; autorização e validação regulatória fora do escopo |
| Pesquisa comparativa | #30 | comparação tecnológica, lacunas e posicionamento da BA | Draft | Atualizar snapshot datado e separar fatos de opinião/mercado |
| Consolidação documental adicional | #67 | mapa arquitetural, recursos, imunologia, segurança e VERITAS | Draft, não integrada no snapshot | Revisar coerência, links e status antes de integrar |

### 5.1 NeuralDNA/NeuralStem — progressão experimental a preservar

- **#15 NeuralStem 0.1:** diferenciação determinística de progenitores em classes abstratas (memória, associação, controle), guiada por genótipo, nicho e orçamento. Testes locais descritos; não há divisão, migração, morte, poda ou plasticidade sináptica.
- **#16 NeuralStem 0.2 / linhagem regional:** dinâmica regional limitada, potência e feedback; inclui correção de capacidade e protocolo de testes. Não assumir integração.
- **#17 Environmental Assessment 0.3:** Beta-Bernoulli com esquecimento para calibrar cues e reaction norm que separa especialização guiada por evidência de reserva de diversidade; CI remota ainda precisava ser confirmada no snapshot do PR.
- **#18 Design Gate 0.4:** separa genótipo, estado epigenético, avaliação ambiental, fenótipo e memória adquirida; especifica horizonte de previsão, latência, reversibilidade e incerteza.
- **#19 Anticipatory Benchmark 0.5:** testa cue contra ambiente no instante de expressão do fenótipo, distinguindo taxa de mudança de previsibilidade; inclui estratégias baseline/ablation.
- **#20 Regional Niche Benchmark 0.6:** regiões com nichos heterogêneos, sinais locais e globais, latência, custo e diversidade.
- **#22 Spatial Communication 0.7:** topologias line/ring/complete/clustered, atraso, perda, custo, fronteiras de nicho e risco de consenso global falso.
- **#23 Morphogen-like Fields 0.8:** campo contínuo com difusão em grafo, fontes, degradação, uptake saturável, resposta de receptor e exposição; inclui restrições numéricas e conservação.
- **#24 Field-Coupled Adaptation 0.9:** design gate para integrar sinais locais, histórico e campo, mantendo o futuro fora do caminho de decisão e medindo fronteiras/transportes. Não é controlador regional integrado.
- **Próximo gate:** combinar somente após reproduzir benchmarks; comparar com melhor baseline simples, ablações e seeds pareadas; validar invariantes de conservação, causalidade e custo. Não declarar vantagem universal.

### 5.2 Descobertas que alteram a arquitetura

1. **Volatilidade ≠ imprevisibilidade.** Ciclos frequentes podem ser altamente previsíveis; reserva de diversidade deve responder à incerteza residual e ao custo do erro, não à taxa bruta de mudança.
2. **Cue atual ≠ cue antecipatória.** Uma pista deve ser avaliada contra o estado no horizonte em que o fenótipo será usado.
3. **Sinal global pode destruir informação local.** Comunicação depende de topologia, fronteiras ecológicas, atraso, perda, custo e previsibilidade comum.
4. **Campos de sinal precisam de física numérica explícita.** Difusão, uptake, degradação, saturação, estabilidade do passo e conservação devem ser testados antes de conectar ao controlador.
5. **Plasticidade e bet-hedging são controles separados.** A reserva não é ruído e não deve ser eliminada automaticamente quando um cue parece confiável.
6. **Histórico adquirido não é hereditariedade.** Genótipo, estado epigenético, ambiente avaliado, fenótipo e memória devem ter schemas/ownership separados.
7. **Custo fixo e marginal devem ser estimados separadamente.** O modelo linear de energia é hipótese experimental; não lei universal. RAPL Package e Core são domínios sobrepostos.
8. **Identidade de benchmark exige configuração de build completa.** Cargo `PROFILE` é apenas família debug/release; `TARGET`, `OPT_LEVEL`, `DEBUG`, features, cfg e flags efetivas influenciam o artefato. O fingerprint deve ser canônico, versionado e testado.
9. **Relógios não são intercambiáveis.** Provedores diferentes podem ter domínios monotônicos distintos; composição não pode inventar timestamp global nem subtrair ticks sem relação definida.
10. **Recursos sobrepostos não são somáveis.** System, process, cgroup e page cache têm semânticas distintas; valores desconhecidos não viram zero.
11. **Assinatura/identidade não significa benignidade.** Integridade, autorização, comportamento e recuperação são controles complementares.
12. **QEMU não é hardware real.** Smoke test de firmware valida fluxo de emulação, não compatibilidade universal de placas, NVMe, TPM, Secure Boot ou firmware de fabricantes.

## 6. Modelo de confiança e imunidade operacional

A futura camada imunológica deve operar em camadas:

1. **Identidade:** ID, digest, versão, build provenance, autor, licença e linhagem.
2. **Autenticidade:** assinatura e cadeia de confiança verificável; ausência de assinatura significa estado não autenticado, não automaticamente malware.
3. **Autorização:** capacidades explícitas, menor privilégio, escopo e expiração.
4. **Integridade:** monitoramento de arquivos, memória/artefatos quando suportado, configuração e estado persistido.
5. **Comportamento:** anomalias e desvios em relação a baseline, sem tratar score heurístico como prova.
6. **Isolamento:** sandbox, limites, namespaces/cgroups/VM quando disponíveis.
7. **Contenção:** revogar lease, suspender componente, bloquear promoção, preservar evidências.
8. **Recuperação:** rollback, restauração de snapshot íntegro, modo degradado e reinicialização segura.
9. **Aprendizado defensivo:** atualizar corpus/indicadores com proveniência e revisão, sem autoautorizar novos privilégios.

A defesa não pode se transformar em mecanismo de evasão de antivírus/EDR. O objetivo é compatibilidade, integridade e resiliência, não ocultação ou neutralização de ferramentas externas.

## 7. Sono computacional e desenvolvimento contínuo

Ciclo proposto:
1. **Vigília:** operação, percepção, tarefas, homeostase/alostase e registro de experiência.
2. **Preparação:** verificar elegibilidade, finalizar/cancelar tarefas, validar integridade e persistir estado.
3. **Sono profundo:** consolidar memória, índices, estatísticas, proveniência e linhagens.
4. **REM computacional:** gerar hipóteses/variantes em sandbox, simular e comparar.
5. **Validação:** testar invariantes, regressões, custo, incerteza, segurança e generalização.
6. **Despertar:** restaurar, verificar integridade e retomar; promoção estrutural requer autorização.

S3/S4 não executam código. Wake timers são possibilidade dependente de hardware/firmware/OS. Falha de energia ou remoção de CPU exige recuperação a partir de estado persistido em outro boot/substrato; não há sobrevivência computacional em execução sem processador.

## 8. Ordem recomendada de consolidação

### Gate A — documentação e fonte de verdade
- Integrar o mapa mestre e a consolidação documental (#67) após revisão.
- Resolver divergências de README, estado e licenciamento documental.
- Estabelecer este mapa como índice normativo; manter documentos de versão como histórico e evidência.

### Gate B — proveniência de benchmark
- Resolver #51: identidade de build completa ou restrição formal e testada a um perfil/target/flags canônicos.
- Manter a regra de igualdade RAPL como limite de suporte explícito, ou evoluir schema para faixas independentes por domínio.
- Revisão independente e CI no HEAD exato.
- Só então revisar #52: dados brutos, protocolo, análise de incerteza, campanha independente reset/stateful e validação held-out.

### Gate C — temporalidade, persistência e Shadow
- Tratar a PR #62 como origem histórica da Phase 5.3; a portabilidade seletiva para main está na PR #70 (base main).
- Revisar e integrar seletivamente a cadeia na ordem #70 → #71 → #72, atualizando a base/HEAD de cada etapa após a integração de sua dependência.
- Confirmar clocks, sequência, replay, semântica de suspensão, identidade entre processos e restauração seletiva; preservar epochs e telemetria como estado efêmero que deve ser requalificado após restore.
- A validação física 5.5.3 no Zyphon demonstra captura read-only e composição; o alvo observado não era delegado e os limites memory.high/max eram Unbounded.
- Não liberar 5.7/atuação até existir workload real instrumentado, delegação provada pelo kernel, Guardian independente, journal durável, leases e rollback verificado.
- A PR #74 exercita o caminho vertical sintético: telemetria/Self-Model → TemporalAdaptiveCycle → Homeostasis/World → AdaptiveCheckpoint → Shadow positivo e abstention. Não substitui workload físico, identidade autenticada, prova de delegação ou registro longitudinal de experiência.

### Gate D — K.BA e plataforma
- Não integrar #14 como bloco.
- Separar PRs: runtime/contratos; host/protocolo; cancelamento/deadlines; persistência; Cognitive Core; ACCA/NAPA; RAG/NeSA; Hub/adapters; ARM; NeuralMap; plugins/NIP; UI.
- Cada pacote tem dono, schema, dependências, testes negativos, segurança, migração e rollback.
- Validar Arch Linux e runtime local, incluindo workers reais, cancelamento e concorrência.

### Gate E — desenvolvimento NeuralDNA
- Congelar APIs de genótipo, estado epigenético, avaliação ambiental, nicho e fenótipo.
- Reproduzir 0.1–0.9 em testes isolados e corrigir discrepâncias.
- Integrar primitives (não todo laboratório) em sequência: cue assessment → reaction norm → niche → communication → field → regional policy → NeuralStem.
- Manter comparação com generalista, plastic-only, history-only, hedge e ablações.
- Não ativar seleção/mutação populacional antes de validar desenvolvimento regional e custos.

### Gate F — BACKBONE
- Adotar e revisar BA_BACKBONE_PLATFORM_ARCHITECTURE.md como especificação geral da plataforma.
- Preservar as três modalidades H/S/N e a separação entre BA BACKBONE e Neural Backbone.
- Manter o pacote UEFI separado do BA Core; revisar descoberta, identidade GPT, CRC, limites, partições e comportamento em disco ambíguo.
- Definir contratos Platform Snapshot / Capability Catalog / Authority Grant antes de interfaces executáveis compartilhadas.
- Comparar supervisor existente, hypervisor mínimo, microkernel, kernel modular e alternativas híbridas com ADR e protótipos.
- Evoluir Setup → Boot Manager → Bootstrap → handoff → kernel mínimo → Recovery em gates independentes.
- Expandir QEMU com casos negativos e, depois, qualificar hardware físico dedicado.
- Não chamar a fundação UEFI atual de OS, supervisor ou BACKBONE completo.

### Gate G — segurança, BCI e distribuição
- Formalizar BA-IIS/BAAnticorpus/ABM/ATM/BIM/PSA/BBIM/BA-CMC com threat model e capacidades.
- Definir política de assinatura/atualização de corpus e plugins.
- NeuroBridge permanece interface opcional, com consentimento e autorização do fornecedor.
- NIP requer leitor completo seguro, assinatura, limites anti-zip-bomb/path traversal e transação de instalação.

### Gate H — evolução, sono e Swarm
- Só após persistência íntegra, memória e isolamento: Sleep Controller/REM sandbox.
- Só após baseline de desenvolvimento: plasticidade estrutural e evolução de linhagem.
- Só após identidade, auth, quotas e segurança de arquivos: Swarm.
- PTRE/VERITAS devem começar como contratos de pesquisa/proveniência integrados aos testes, antes de serem declarados engines autônomos.

## 9. Critérios de aceite universais

Uma capacidade só pode ser marcada como integrada/validada quando:
- código e especificação correspondem no mesmo SHA;
- CI passa no HEAD exato;
- testes positivos, negativos, propriedades e regressões cobrem invariantes;
- benchmark compara baseline e ablações com seeds/protocolo registrados;
- análise estatística reporta variabilidade, incerteza e limites;
- hardware claims foram testados no hardware relevante;
- segurança, permissões, ameaça e rollback foram revisados;
- dependências, SBOM e licenças estão inventariadas;
- revisão independente e integração ocorreram na ordem de dependência;
- estado e documentação foram atualizados na mesma entrega.

## 10. Decisões arquiteturais abertas — não apagar

| ID | Decisão | Estado atual | Evidência exigida |
|---|---|---|---|
| ADR-BA-001 | Contrato canônico BA Core ↔ K.BA | Fronteira definida conceitualmente | Schema versionado, owner e testes de integração |
| ADR-BA-002 | Identidade de build/benchmark | #51 precisa ampliar ou restringir fingerprint | Testes mudando target/flags/features/profile |
| ADR-BA-003 | RAPL por domínio | igualdade package/core limita elegibilidade | Schema por domínio e captura independente |
| ADR-BA-004 | Modelo de custo energético | intercepto+marginal é hipótese | campanhas independentes e held-out |
| ADR-BA-005 | Relógios multi-provider | não há relógio global presumido | temporal sequence contract e testes de suspend |
| ADR-BA-006 | Ownership de memória BA | memória operacional K.BA distinta da memória experiencial/desenvolvimental | schemas, persistência e migração |
| ADR-BA-007 | Hereditariedade | NeuralDNA separado de estado adquirido | linhagem, evento evolutivo e reprodução |
| ADR-BA-008 | Campos de sinal | primitives 0.8 e design 0.9 | invariantes numéricos e comparação regional |
| ADR-BA-009 | Imunologia | módulos propostos, não integrados | threat model, sandbox e recovery drills |
| ADR-BA-010 | BACKBONE e kernel | UEFI foundation separada | boot chain, drivers, hardware validation |
| ADR-BA-011 | BCI | interoperabilidade conceitual | interface oficial, consentimento e segurança |
| ADR-BA-012 | Sleep/REM | ciclo de manutenção proposto | persistência, crash recovery e energia |
| ADR-BA-013 | Swarm | arquitetura futura | autenticação, quotas, tolerância a falhas e auditoria |
| ADR-BA-014 | PTRE/VERITAS | responsabilidades transversais | contratos de evidência, teste e refutação |
| ADR-BA-015 | NIP/NeuralPlugin | NIP 0.1.0 proposta | parser seguro, assinatura e instalação transacional |
| ADR-BA-016 | Modalidades do BA BACKBONE | H (hosted), S (sovereign) e N (native) formalizadas em BA_BACKBONE_PLATFORM_ARCHITECTURE.md | Revisão arquitetural e protótipos separados por modalidade |
| ADR-BA-017 | Decomposição do BACKBONE | Supervisor, Control Plane, Resource Authority e Hardware Service Domains como responsabilidades lógicas | Provas de isolamento, IPC, falha e autoridade |
| ADR-BA-018 | Nível de autoridade da plataforma | A0 discovery, A1 hosted advisory, A2 delegated scope, A3 domain supervisor e A4 native platform | Evidência do mecanismo que impõe cada capacidade; grants autenticados e revogáveis |
| ADR-BA-019 | Contrato BACKBONE ↔ BA Core ↔ K.BA | Platform Snapshot, Capability Catalog, Authority Grant e Action Receipt como contratos candidatos | Schemas versionados, ownership, compatibilidade e testes de integração |
| ADR-BA-020 | Boot e handoff UEFI | Setup, Boot Manager, Bootstrap, Supervisor e Environment Manager separados por responsabilidade | ABI de boot, memory map, ExitBootServices retry, cold boot e recovery em QEMU/OVMF e hardware |

## 11. Fontes internas e documentos relacionados

- `BA_MASTER_VISION.md` — identidade, princípios e objetivo de longo prazo.
- `ARCHITECTURE.md` — fronteiras e mapa lógico de software.
- `BA_BACKBONE_PLATFORM_ARCHITECTURE.md` — especificação geral de autoridade, três modalidades H/S/N, contratos e evolução do BA BACKBONE.
- `TECHNOLOGY_CATALOG.md` — tecnologias, funcionamento inicial e limites.
- `IMPLEMENTATION_STATUS.md` — status histórico de implementação (deve ser sincronizado com o snapshot atual).
- `ROADMAP.md` — fases macro e critérios de conclusão.
- `EVOLUTIONARY_PRINCIPLES.md` — adaptação, plasticidade, sono e promoção evolutiva.
- `RESEARCH_AND_VALIDATION.md` — hipótese, falsificação, experimento e proveniência.
- `BA_CORE_INTEGRATION_MANIFEST.md` e documentos `BA_CORE_V0.x/V1.x` — histórico do substrato integrado.
- `BA_PHASE_5_1_SELF_MODEL_METABOLIC_ENGINE.md` — Self-Model e metabolismo.
- `BA_EXECUTION_COST_PROFILES.md`, `BA_EXECUTION_COST_SHADOW_BRIDGE.md` — custo e shadow evidence.
- PR #14 docs — ACCA, K.BA, NAPA, NeSA, RAG, NeuralModel Hub, ARM, NeuralMap, NeuralPlugin, NIP, segurança e Cognitive Core.
- PRs #15–#24 — NeuralStem/NeuralDNA, ambiente, nichos, topologia, campos e NeuroBridge.
- PR #30 — análise comparativa de tecnologia.
- PRs #51/#52/#69 — identidade, campanha RAPL e auditoria estatística.
- PR #62 — origem histórica da Phase 5.3; portabilidade mainline e sequência temporal estão em #70/#71/#72.
- PR #63 — UEFI Foundation; arquitetura geral de plataforma em BA_BACKBONE_PLATFORM_ARCHITECTURE.md.
- PR #67 — consolidação documental complementar de recursos, imunologia e segurança.

## 12. Regra de manutenção

Toda nova proposta, experimento, branch ou módulo deve atualizar este mapa ou adicionar uma entrada rastreável contendo: nome, objetivo, owner, estado, PR/commit, dependências, contratos, riscos, testes, limites e próxima decisão.

Quando duas propostas divergirem, não escolher silenciosamente. Registrar a divergência, comparar evidência e emitir uma decisão versionada. Documentos históricos permanecem preservados; o mapa mestre referencia a versão atual e aponta o que foi superado.

**Resultado esperado:** nenhuma linha de pesquisa desaparece; nenhuma proposta é confundida com implementação; a arquitetura evolui em direção à main por integrações pequenas, completas e verificáveis.
