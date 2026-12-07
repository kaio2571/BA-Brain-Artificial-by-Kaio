# Catálogo de tecnologias e funcionamento inicial

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

Este catálogo explica o propósito, o mecanismo inicial, os limites e o estado das tecnologias da BA. “Inicial” significa o primeiro escopo técnico definido ou implementado em branches de desenvolvimento; não significa integração na `main`.

## 1. Núcleo e arquitetura cognitiva

| Tecnologia | Para que serve | Funcionamento inicial | Estado / limite |
|---|---|---|---|
| **BA Core** | Substrato desenvolvimental e corpo computacional | Representa regiões, unidades, conexões, sinais, topologia e observações do ambiente | Integrado; ciclo adaptativo v1 e providers atuais têm limites documentados |
| **BA BACKBONE** | Sustentação, autoridade e continuidade da plataforma | Modos Hosted/Sovereign/Native; boot, discovery, descrição de capacidades, isolamento condicionado por autoridade e recuperação | UEFI Foundation e H0.1–H0.6 integrados; H0.4.1 mapping contract integrado pela PR #46; sem provider físico, installer, Bootstrap/kernel handoff, Boot Manager, Recovery completo, Platform Supervisor ou ambiente Native |
| **HCIS** | Coordenação de inventário e compatibilidade de hardware | Discovery por adapters, matriz OS/kernel/ABI/driver/firmware, proveniência e validação | SpecificationOnly; H0.1 PCI/USB read-only em branch; sem resolver ou instalador |
| **K.BA** | Runtime operacional | Rust: contratos, grafo de capacidades, planner, executores, leases, persistência e host JSONL | 0.1–0.5 descritos na integração; integração pendente |
| **ACCA** | Seleção adaptativa de estratégia | Modela relevância, orçamento, dependências, evidência e término | Especificação e integração inicial; calibração e benchmark pendentes |
| **NAPA** | Registro de áreas/capacidades | Classificação multilabel explicável usando análise semântica e vetores de capacidade | NAPA 1.0 implementada em branch de integração; não é executor |
| **NeSA** | Atlas semântico de documentos | Fichas por página, resumo extrativo, conceitos lexicais candidatos e FTS5 | NeSA 0.1 implementada em branch; sem grafo semântico/embeddings de página |
| **RAG** | Recuperação de evidências | Ingestão, chunking, índice lexical/vetorial e fusão híbrida | Base descrita na integração; evidência citável não prova verdade factual |
| **Cognitive Core** | Processamento de tarefas | Entrada, análise, decomposição, ferramentas, planejamento e traces | Componentes na integração; não presentes na main atual |

### BACKBONE — implementação integrada e próximos gates

O pacote `ba_backbone/` é independente e usa Rust 1.91 / target `x86_64-unknown-uefi`, preservando Rust 1.75 do BA Core/K.BA. A aplicação inicial `no_std` está integrada à `main` e faz discovery read-only de firmware, mapa de memória, Block I/O e probing GPT opt-in; H0.1 Hosted coleta PCI/USB por sysfs allowlisted. H0.3 adiciona parsers ACPI/SMBIOS sobre buffers fornecidos; H0.4 valida cobertura de intervalos no UEFI Memory Map; H0.5 adiciona parsers MADT/SRAT/SLIT/MCFG sobre slices. PR #45 foi integrada no commit `b0b76d1debc626bea00e65b0ca85bf81cca3b9e4`. A PR #46 integrou o contrato H0.4.1 de mapping read-only e lifecycle com lease RAII no squash `8178803af1c7872b020d1556a83134907e185805`. A PR #47 integrou H0.6 no squash `ddd21b3d59682df1716ecd5ccf029b14b00ccb64`: scanner bounded PCI config read-only por root bridge UEFI, com até 8 roots, 32 descriptors, 8 bus windows/root, 512 funções e 32.768 reads/root; 160 testes, Clippy, PE/COFF e QEMU/OVMF com marcador PCI passaram no code/test SHA `45b62e6f13b2beb7eb89faa4f614f011868a3974`. Os workflows UEFI e License Policy também passaram pós-merge. Nenhum componente atual implementa page mappings físicos, lê payloads ACPI/SMBIOS vivos, escreve configuração PCI, dimensiona BAR, acessa MMIO/DMA/I/O, configura interrupts ou instala drivers. Installer, Bootstrap/kernel handoff, `ExitBootServices()`, Boot Manager, Recovery completo, supervisor/hypervisor, Native e validação física do BACKBONE no Zyphon continuam pendentes.

## 2. Recursos, modelos e execução

| Tecnologia | Para que serve | Funcionamento inicial | Estado / limite |
|---|---|---|---|
| **NeuralModel Hub** | Catálogo e descoberta de modelos | Registra metadados locais e inventário do runtime | Implementação inicial em branch; validação no host pendente |
| **Adaptive Resource Manager** | Escolher modelos conforme recursos | Estima memória/capacidade, considera contexto, KV cache, residência e leases | Implementação inicial em branch; estimativas não são quotas físicas |
| **HardwareProfiler** | Descoberta de hardware para compatibilidade | Coleta propriedades expostas pelo OS/sysfs | Separado do BodySurvey; não prova suporte de backend |
| **BodySurvey / BA telemetry** | Observação do corpo computacional | Registros com fonte, unidade, escopo, relógio, frescor e estado | Linha BA em desenvolvimento; não confundir com enforcement |
| **Self-Model / Metabolic Model** | Representar estado observável e estimar orçamento metabólico | SelfModelSnapshot valida e preserva TelemetryBatch; orçamento consultivo de CPU/RAM condicionado à evidência | Implementação inicial na PR #55; CPU é escopo System, RAM estimada atual tem confiança 0.0; host validation pendente |
| **Neural Elastic Execution** | Pesquisa de políticas de cache/especialistas | Simulador com LRU/LFU, políticas estatísticas e Belady MIN como referência | Simulação inicial; traces reais e validação física pendentes |
| **Engine adapters** | Conectar motores de inferência | Contrato para disponibilidade, modelos, execução e cancelamento | Ollama é primeiro adapter; outros backends são planejados |
| **NeuralMap** | Visualizar/editar grafos e workflows | Graph model, editor, runtime e package I/O | Código na integração; não integrado à main |
| **Swarm** | Cooperar entre máquinas | Control Plane, Data Plane e Execution Plane separados | Arquitetura futura; sem rede distribuída validada |

## 3. Especialização e empacotamento

| Tecnologia | Para que serve | Funcionamento inicial | Estado / limite |
|---|---|---|---|
| **NeuralPlugin** | Administrar plugins e especializações | Registro, ciclo de vida, instalação e administração | Especificação/implementação em desenvolvimento |
| **NeuralInjector** | Criar/importar pacotes portáteis | Pacote ZIP com manifesto, checksums e grafo, limites de I/O e validação | NIP 0.1.0 e implementação em branches |
| **.neuralinjector** | Formato portátil de especialização | Transporta conteúdo e metadados declarados | Formato não concede licença sobre o conteúdo |
| **NeuralDNA** | Blueprint/hereditariedade declarativa | Identidade, linhagem e descrição herdável da organização | Pesquisa/proposta; não declarar como runtime completo |
| **NeuralStem** | Orquestração do desenvolvimento | Coordena diferenciação, maturação e feedback de linhagem | Pesquisa/proposta; depende de contratos canônicos |

## 4. Homeostase, plasticidade e desenvolvimento

| Tecnologia/conceito | Mecanismo inicial proposto | Critério de validação |
|---|---|---|
| **Homeostase computacional** | Monitorar variáveis e manter envelopes operacionais seguros | Estabilidade, recuperação, custo de controle e pior caso |
| **Alostase** | Antecipar demanda e ajustar metas/alocação dentro dos limites homeostáticos | Ganho preditivo contra política reativa e custo adicional |
| **Plasticidade operacional** | Atualizar preferências de rotas existentes após feedback avaliado | Replay, baseline, calibração e rollback |
| **Plasticidade estrutural** | Adicionar/remover/reorganizar regiões e conexões em sandbox | Ganho reproduzível, diversidade, ausência de regressão e rollback |
| **Sono computacional** | Vigília, preparação, sono profundo para consolidação, REM para experimentação isolada, validação e despertar | Integridade de estado, custo energético, benefício posterior e ausência de mutação ativa não validada |
| **Adaptação ambiental** | Especializar componentes conforme nichos e sinais locais | Ambientes variados, ablações e métricas da pior região |

Esses mecanismos são linhas de pesquisa; a tabela não afirma que já estejam operacionais.

## 5. Tecnologias externas e licenças

| Tecnologia externa | Papel previsto | Licença/termos a observar |
|---|---|---|
| Python | Runtime da aplicação | PSF-2.0 |
| Rust toolchain | Compilação/runtime dos componentes Rust | Licenças próprias dos componentes Rust; consultar notices do toolchain |
| PySide6 / Qt for Python | Interface desktop | Distribuição comunitária com opções LGPL/GPL por componente, ou licença comercial; verificar módulos e wheel exatos |
| Shiboken6 | Binding/runtime associado ao Qt for Python | Verificar licença da distribuição exata |
| HTTPX | Cliente HTTP | BSD-3-Clause |
| pypdf (extra opcional) | Extração de texto PDF | BSD-3-Clause |
| Ollama | Servidor/API local de inferência | Software Ollama: MIT; modelos/pesos têm licenças independentes |
| serde / serde_json | Serialização Rust | MIT OR Apache-2.0 |
| pytest | Testes Python | MIT |
| pytest-asyncio | Testes assíncronos | Apache-2.0 |
| Ruff | Lint/format | MIT |
| setuptools | Build Python | MIT |
| wheel | Build Python | MIT |

A lista deriva dos manifestos e avisos presentes na linha de integração documental examinada. Não é um SBOM completo, não cobre necessariamente dependências transitivas e não substitui inspeção das versões resolvidas.

## 6. Como interpretar os estados

- **Implementado em branch:** há código/testes em branch ou PR; não implica integração na main.
- **Validado localmente:** resultados reportados no host-alvo; não equivalem a CI remota.
- **CI aprovado:** workflow/check concluído para um commit específico.
- **Experimental:** execução ou medição ainda em avaliação.
- **Planejado/proposto:** desenho técnico sem implementação operacional demonstrada.

## 7. Regras de licenciamento dos artefatos

A licença dos componentes BA e dos formatos de empacotamento não absorve direitos sobre:
- modelos e pesos baixados;
- tokenizers, adaptadores e datasets;
- plugins de terceiros;
- bibliotecas, engines e runtimes;
- fontes, ícones, imagens e documentos externos.

Cada artefato precisa carregar identificação de origem, versão, hash e licença/termos aplicáveis. Se a licença não for identificada, o estado é **desconhecido — não distribuir**.
