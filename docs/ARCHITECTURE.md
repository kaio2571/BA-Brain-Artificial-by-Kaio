# Arquitetura da Brain Artificial

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

> **Mapa arquitetural mestre:** consulte [BA_ARCHITECTURE_MASTER_MAP.md](BA_ARCHITECTURE_MASTER_MAP.md) para o inventário de subsistemas, pesquisa, ownership, dependências e gates. O mapa preserva um snapshot histórico de 2026-11-23; maturidade e evidências atuais permanecem em [BA_IMPLEMENTATION_STATUS.md](BA_IMPLEMENTATION_STATUS.md) e [BA_CLAIMS_LEDGER.md](BA_CLAIMS_LEDGER.md).

## 1. Objetivo e fronteiras

A Brain Artificial (BA) é um sistema computacional desenvolvimental em pesquisa. Seu objetivo é desenvolver organização interna adaptativa, especialização e reorganização condicionadas ao ambiente. Não é sinônimo de LLM, agente conversacional ou runtime K.BA.

A arquitetura mantém domínios distintos e contratos explícitos entre eles:

- **Plataforma operacional:** interface, ferramentas, modelos, conhecimento e workflows.
- **BA BACKBONE:** sustentação, autoridade e continuidade da plataforma; modos Hosted/Sovereign/Native, boot, domínios de hardware e recuperação.
- **K.BA:** runtime operacional e camada de coordenação/execução.
- **BA Core:** substrato desenvolvimental que representa regiões, unidades, conexões, sinais, corpo computacional e ambiente.
- **HCIS:** coordenação lógica de inventário, compatibilidade e validação; não executa drivers nem substitui os domínios de hardware.

Um domínio pode consumir contratos de outro, mas não deve duplicar sua fonte de verdade.

## 2. Visão lógica

```mermaid
flowchart TB
  USER[Usuário / Aplicação] --> APP[Python + PySide6]
  APP --> HOST[K.BA Runtime Host]
  HOST --> KBA[K.BA Rust Runtime]
  KBA --> ACCA[ACCA: estratégia e orçamento]
  KBA --> NAPA[NAPA: registro de capacidades]
  KBA --> EXEC[Execução controlada]
  EXEC --> TOOLS[Ferramentas determinísticas]
  EXEC --> HUB[NeuralModel Hub / adapters]
  EXEC --> KNOW[Knowledge Runtime]
  KNOW --> RAG[RAG]
  KNOW --> NESA[NeSA]
  EXEC --> MAP[NeuralMap]
  EXEC --> PLUG[NeuralPlugin / NeuralInjector]
  EXEC --> ELASTIC[Neural Elastic Execution]
  BODY[BA Core: corpo, regiões, sinais e topologia] --> OBS[Observação e telemetria]
  OBS --> RESOURCE[Perfil / estimativas / correlação]
  RESOURCE --> BRIDGE[Bridge tipado BA Core ↔ K.BA]\n  BRIDGE --> KBA
  BADEV[Desenvolvimento, plasticidade e homeostase] --> BODY
  ENV[Ambiente computacional] <--> BODY
```

Este é um mapa conceitual. Nem todas as setas representam integrações já implementadas.

## 3. Camadas e propriedade de dados

| Camada | Fonte de verdade | Função |
|---|---|---|
| Aplicação | Estado de UI e configuração | Interface e ciclo de vida do usuário |
| BA BACKBONE | Boot & Trust, Platform Control Plane e Operating Environment Manager (quando implementados) | Sustentação, autoridade de plataforma, modos H/S/N, continuidade e recuperação |
| HCIS | Inventário qualificado e planos de compatibilidade | Coordena discovery/compatibilidade; autoridade de driver continua no OS/guest/service domain/kernel ativo |
| Cognitive Core | CognitiveTask e traces | Análise, decomposição e ferramentas |
| K.BA | Runtime Graph, planner, leases e memória | Coordenação e execução operacional |
| ACCA | Modelos/contratos de estratégia | Seleção constrained e critérios de término |
| NAPA | Cognitive Area Registry | Classificação multilabel de capacidades |
| Knowledge Runtime | Documentos, chunks e proveniência | Ingestão e recuperação |
| RAG | Índices e evidências citáveis | Recuperação híbrida e contexto |
| NeSA | Page catalog / FTS5 | Navegação por páginas e candidatos semânticos |
| NeuralModel Hub | Catálogo e metadados de modelos | Descoberta e compatibilidade |
| Adaptive Resource Manager | Estimativas e perfis | Planejamento de capacidade |
| BA Core | Estado do substrato e observações | Corpo computacional e desenvolvimento |
| NeuralDNA | Blueprint e linhagem, quando implementado | Hereditariedade declarativa |
| NeuralStem | Orquestração desenvolvimental, se implementada | Ciclo de desenvolvimento |
| NeuralMap | Grafos e workflows | Edição e representação |
| NeuralPlugin | Inventário e ciclo de vida de plugins | Instalação e administração |
| NeuralInjector | NIP e formato .neuralinjector | Empacotamento e transporte |
| Neural Elastic Execution | Traces e políticas experimentais | Pesquisa de cache/especialistas |

## 3.1 BA BACKBONE e HCIS

O BACKBONE é a camada de sustentação, autoridade e continuidade da plataforma, distinta do BA Core e do K.BA. Sua especificação estabelece três modos: Hosted (o SO hospedeiro retém autoridade física), Sovereign (supervisor BACKBONE e domínios isolados) e Native (ambiente operacional nativo/selecionado).

HCIS coordena inventário, compatibilidade, proveniência e validação de componentes. Não é driver universal nem instalador. No modo Hosted, o SO continua responsável por carregamento, binding, permissões e lifecycle de drivers. No modo Sovereign, a autoridade dependeria de supervisor e isolamento IOMMU/DMA. No Native, drivers precisam corresponder ao kernel/ABI efetivo.

A fundação UEFI e os inventários Hosted H0.1/H0.2 foram integrados pela PR #43. A PR #44 integrou H0.3 (parsers puros ACPI/SMBIOS sobre slices fornecidos) e H0.4 (contrato de cobertura dos intervalos das entry points no UEFI Memory Map) à `main` no merge `db43b999bdbfcfe008428cc8949694cfc10d3010`. Esses incrementos não mapeiam, dereferenciam nem leem payloads físicos de firmware. A próxima etapa deve especificar e validar o lifecycle de mapeamento antes de qualquer leitura real. Consulte [BA BACKBONE Platform Architecture](BA_BACKBONE_PLATFORM_ARCHITECTURE.md), [UEFI Foundation](BA_BACKBONE_UEFI_FOUNDATION.md), [HCIS](BA_HARDWARE_COMPATIBILITY_AND_INITIALIZATION.md) e [Integration Audit](BA_BACKBONE_INTEGRATION_AUDIT_2026-12-06.md).

## 4. K.BA — runtime operacional

K.BA é um crate Rust com contratos serializáveis, rede operacional de capacidades, planner, executores registrados, eventos, orçamento lógico, leases, persistência e protocolo local JSONL com ponte Python.

A evolução documentada em desenvolvimento:
- 0.1: runtime cognitivo Rust, contratos, grafo, planner e execução sequencial.
- 0.2: Runtime Host persistente e ponte Python.
- 0.3: integração vertical ACCA com NAPA, ferramentas, NeuralModel Hub e Validation Layer.
- 0.4: memória persistente SQLite, snapshots e event log com dados minimizados.
- 0.5: primitives iniciais de cancelamento, deadlines, admissão e leases.

**Limites:** pesos de rota e feedback operacional não são plasticidade estrutural da BA. Leases e budgets são controles lógicos, não quotas do kernel. Adaptadores precisam declarar capacidades reais de cancelamento.

### Bridge tipado BA Core ↔ K.BA

O crate independente `ba-kba-bridge` consome exclusivamente evidência já coletada e qualificada pelo BA Core. Não cria provider, relógio ou memória paralela.

Fluxo de recursos:
`TelemetryBatch → SelfModelComposition → CgroupMemoryBudget temporalmente qualificado → Bridge → ResourceSnapshot preservado + ResourceBudget lógico → K.BA`.

O Bridge exige identidade exata do cgroup, mesmo provider/clock domain/tick, frescor explícito para current/hard/soft e sequência crescente. Reduz somente RAM do budget da classe opcional indicada pelo chamador. O snapshot ambiental permanece inalterado. Atualizações do K.BA validam snapshot e budget antes de substituir ambos; a rede cognitiva e o registry de executores permanecem intactos.

**Limites:** o Bridge não coleta telemetria, não aplica quotas e não escreve em cgroups/kernel. O orçamento permanece consultivo. A implementação inicial não inclui executor físico nem demonstra enforcement ou ciclo adaptativo autônomo.

## 5. BA Core — substrato desenvolvimental

BA Core investiga uma representação computacional do corpo e do ambiente:
- regiões, sub-regiões e unidades;
- conexões locais e topologia;
- sinais e transporte;
- nichos e estado ambiental;
- observação de CPU, memória, armazenamento, GPU e energia quando disponíveis;
- homeostase, alostase e plasticidade;
- benchmarks e validação de políticas.

A fase inicial é observacional e experimental. Resolvedores de topologia devem preservar proveniência e determinismo. Correlação com workloads deve começar em shadow mode. Nenhuma inferência de telemetria deve ser tratada como autoridade para alterar hardware.

### Self-Model e Metabolic Model — Fase 5.1

A implementação inicial em `ba_core::metabolic_model` constrói um SelfModelSnapshot a partir de TelemetryBatch validado e preserva provider, relógio, unidade, escopo, dispositivo, status e proveniência. O orçamento metabólico inicial é consultivo: calcula limites de CPU de escopo System e RAM somente quando observações do mesmo domínio possuem qualidade suficiente.

Valores ausentes, stale, negados, faulted ou estimativas abaixo do limiar permanecem desconhecidos; não viram zero. CPU de escopo System não é consumo do processo BA. A estimativa procfs atual de RAM possui confiança 0.0 e, portanto, não habilita orçamento sob o limiar conservador de 0.70. Energia RAPL continua evidência do pacote CPU inteiro, não consumo atribuível à BA.

A fundação BA Core/Phase 5.3, o K.BA Runtime 0.5 e a fronteira Bridge estão integrados na `main` deste fork pelas PRs #2, #3 e #4. O orçamento permanece consultivo: não aplica quotas, não agenda tarefas e não controla hardware. O runner delimitado do Gate C passou pelo ensaio físico no Zyphon no commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`; sua integração segue em PR própria, fora da `main`. O Execution Ledger 0.1 está sendo implementado como módulo independente no K.BA Runtime, sem substituir a memória cognitiva ou os pilares de desenvolvimento da BA.

## 6. Observação, estimativa e enforcement

Três camadas não intercambiáveis:

1. **Observação:** valor informado pelo sistema operacional, driver, sensor ou contador; registrar origem, unidade, domínio, relógio e frescor.
2. **Estimativa e planejamento:** modelo de custo, previsão ou orçamento lógico; sempre declarar incerteza.
3. **Enforcement:** restrição realmente aplicada por API autorizada do sistema operacional/runtime, confirmada pelo provider.

HardwareProfiler/compatibilidade da plataforma e BodySurvey/telemetria BA podem inspecionar fatos relacionados, mas devem compartilhar contratos/proveniência e evitar coletores duplicados. K.BA consome estimativas e políticas por contratos, sem alegar controle físico que não possui.

## 7. Ciclo de desenvolvimento adaptativo

`observar → modelar → formular hipótese → simular → shadow → experimento limitado → validar → promover ou reverter`

Promoção exige baseline, seeds repetidas, ambientes divergentes, métricas de pior caso, overhead, integridade e rollback. Mudanças de estrutura devem ser versionadas e isoladas.

## 8. Energia e sono computacional

A energia é uma variável de homeostase, não um número abstrato. RAPL Package representa energia do pacote da CPU; domínios nested, como Core, são subconjuntos e não devem ser somados ao Package. A energia Package não é atribuível exclusivamente à BA.

O ciclo de sono computacional é proposta futura: vigília e coleta de experiência; preparação e preservação de estado; sono profundo para consolidação; REM para simulação evolutiva isolada; validação e despertar. O REM não modifica diretamente a arquitetura ativa. S3 e S4 suspendem a execução; a BA não processa durante esses estados. Uma implementação futura dependerá de wake timers e suporte de firmware/OS, com ciclos de despertar e suspensão.

## 9. Segurança estrutural

- Não executar auto-modificação em produção.
- Não escrever em firmware, BIOS, microcode, kernel ou controladores de hardware.
- Não alterar tensão, frequência ou limites de potência sem provider documentado, autorização explícita, rollback e testes de segurança.
- Isolar simulações e candidatos estruturais.
- Validar integridade de snapshots e estado persistido.
- Manter aprovação humana para mudanças que afetem segurança, dados, sistema operacional ou hardware.

## 10. Estado

A arquitetura descreve capacidades de desenvolvimento, não um sistema final integrado. O estado por componente e a evidência de validação são mantidos em [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md) e [TECHNOLOGY_CATALOG.md](TECHNOLOGY_CATALOG.md).
