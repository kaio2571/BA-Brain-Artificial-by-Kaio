<!-- Arquivo preservado como histórico em 2026-12-03; não é fonte do estado atual. -->

# Roadmap da Brain Artificial

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Direção

Evoluir de uma base operacional local para um organismo matemático computacional adaptativo, preservando segurança, rastreabilidade, limites físicos e validação independente.

## Fase 0 — Governança e especificações
- [x] Definir identidade da BA e separação entre BA Core e K.BA.
- [x] Definir política GPL-3.0-only para materiais originais e separação de licenças de terceiros.
- [ ] Manter inventário completo de dependências, SBOM e licenças transitivas.
- [ ] Consolidar contratos canônicos e versionamento de schemas.

## Fase 1 — Plataforma operacional local
- [ ] Integrar aplicação desktop, Cognitive Core e K.BA.
- [ ] Validar interface, ciclo de vida de tarefas e persistência no Arch Linux.
- [ ] Validar Ollama e adaptadores reais, com timeout e cancelamento.
- [ ] Validar logs, privacidade, permissões e recuperação de falhas.

## Fase 2 — Runtime cognitivo seguro (K.BA)
- [x] Definir runtime Rust, rede operacional, planner e contratos.
- [x] Definir host persistente e ponte Python.
- [x] Definir fluxo ACCA/NAPA e integração inicial de ferramentas/modelos.
- [x] Definir memória persistente e snapshots validados.
- [x] Implementar primitives iniciais de execution safety em branch.
- [ ] Integrar cancelamento/deadline ao ciclo de vida real de workers e backends.
- [ ] Validar filas, fairness, back-pressure e limites sob concorrência.

## Fase 3 — Conhecimento local e evidências
- [x] Implementar base RAG e ingestão documental na linha de integração.
- [x] Implementar NeSA 0.1 como índice de páginas complementar.
- [ ] Validar restart/restore, recuperação progressiva e RAG no host.
- [ ] Evoluir relações semânticas com proveniência e contradições explícitas.
- [ ] Avaliar qualidade e cobertura de recuperação em dataset versionado.

## Fase 4 — Modelos e recursos adaptativos
- [x] Criar catálogo/descoberta inicial do NeuralModel Hub.
- [x] Criar estimativas e seleção inicial do Adaptive Resource Manager.
- [ ] Validar Qwen3 4B, Qwen3.5 e outros modelos previstos em hardware-alvo.
- [ ] Comparar estimativas com memória observada pelo runtime.
- [ ] Integrar GPU/híbrido somente com telemetria real de placement.
- [ ] Separar claramente observação, estimativa e enforcement físico.

## Fase 5 — BA Core: corpo computacional e homeostase
- [x] Definir linha de desenvolvimento Rust e benchmarks iniciais.
- [x] Implementar operações de regiões, sinais e topologia em branches dedicadas.
- [x] Implementar resolvedor topológico observacional em PR dedicada.
- [ ] Revisar e integrar cadeia de PRs BA Core em ordem, sem pular dependências.
- [ ] Executar benchmarks de escala no hardware-alvo.
- [x] Completar a coleta RAPL multi-escala de 100 pares e documentar análise exploratória (PR #52).
- [ ] Executar campanhas controladas, estimar incerteza e validar predição em campanhas independentes.
- [ ] Validar telemetria, escopos, relógios, proveniência e incerteza.
- [ ] Integrar homeostase/alostase com segurança e limites comprovados.

### Fase 5.1 — Autoconhecimento operacional e metabolismo computacional
- [x] Implementar SelfModelSnapshot e orçamento consultivo inicial de CPU/RAM em PR #55.
- [x] Adicionar testes unitários e validação CI do BA Core para a implementação inicial.
- [ ] Validar telemetria e semântica de recursos no host Arch Linux.
- [ ] Calibrar estimativas de memória e adicionar observações por processo quando confiáveis.
- [ ] Integrar custos energéticos somente após separar escopo do host e atribuição ao processo.
- [ ] Evoluir o orçamento para GPU, armazenamento, interconexões e estado térmico com evidência adequada.

## Fase 6 — BA Sleep Architecture e consolidação
- [ ] Especificar Sleep Controller e política de elegibilidade com base no Self-Model.
- [ ] Implementar preservação/restauração íntegra de estado e recuperação após interrupção.
- [ ] Projetar consolidação de memória, estatísticas e linhagens em janela de baixa atividade.
- [ ] Criar ambiente REM isolado para formular hipóteses, gerar variantes e executar simulações.
- [ ] Impedir que experimentos REM alterem diretamente a configuração ativa.
- [ ] Avaliar wake timers e estados de energia suportados pelo hardware/OS.
- [ ] Garantir que a BA não seja descrita como ativa durante S3/S4.
- [ ] Validar custo energético, integridade e benefício pós-sono.

## Fase 7 — Plasticidade estrutural e evolução arquitetural
- [ ] Diferenciar plasticidade operacional, plasticidade estrutural e desenvolvimento lento.
- [ ] Formalizar Architectural Genome, fenótipo ativo, contratos e compatibilidade.
- [ ] Criar sandbox de desenvolvimento, snapshots e linhagens versionadas.
- [ ] Implementar especialização, divisão, fusão e reorganização somente após baselines.
- [ ] Avaliar competição, simbiose, diversidade e proteção de funções raras.
- [ ] Introduzir NeuralDNA/NeuralStem com ownership canônico e schemas versionados.
- [ ] Promover variantes somente após validação independente, autorização e rollback testado.

## Fase 8 — NeuralMap, plugins e especializações portáteis
- [ ] Validar editor/runtime NeuralMap.
- [ ] Consolidar ciclo de vida e permissões do NeuralPlugin.
- [ ] Validar NIP e formato .neuralinjector contra arquivos malformados e limites.
- [ ] Definir assinatura/autenticidade de pacotes antes de distribuição ampla.
- [ ] Aplicar licença/proveniência por conteúdo empacotado.

## Fase 9 — Swarm P2P
- [ ] Identidade e pareamento explícito de nós.
- [ ] Control Plane e Data Plane separados.
- [ ] Transporte autenticado/criptografado, timeout, cancelamento e quotas.
- [ ] Despacho de tarefas independentes e Map-Reduce.
- [ ] Integridade, retomada e controle de acesso a arquivos.
- [ ] Tolerância a falhas e reconciliação de resultados.

## Fase 10 — Laboratório de backends
- [ ] BitNet e inferência de baixa precisão.
- [ ] llama.cpp RPC e execução remota experimental.
- [ ] Speculative decoding.
- [ ] Inferência distribuída após benchmark de rede, memória e sincronização.
- [ ] Comparar qualidade, latência, throughput, energia e estabilidade.

## Critérios transversais de conclusão

Uma fase só pode ser marcada como concluída quando:
- implementação e especificação correspondem;
- testes positivos e negativos cobrem invariantes;
- CI passa no commit exato;
- benchmarks incluem baseline e variabilidade;
- hardware claims têm validação no hardware;
- segurança, permissões e rollback foram revistos;
- dependências e licenças estão inventariadas;
- a PR foi revisada e integrada na ordem de dependências.

Checkboxes medem entregas listadas, não maturidade global da BA.
