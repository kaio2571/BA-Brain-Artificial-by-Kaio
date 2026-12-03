<!-- Arquivo preservado como histórico em 2026-12-03; não é fonte do estado atual. -->

# Estado de implementação

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Regra de leitura

Este documento separa o conteúdo da `main` do trabalho em branches. A existência de código em uma PR não significa que esteja disponível na versão principal. Validação local reportada pelo desenvolvedor não é CI remota.

## Snapshot documental

- `main` usada como base desta consolidação: commit `ad72555741c0ea40c2ae5c35ce8103993cd5a664`.
- PR #14 (`integration/unified-architecture-v1`): aberta, Draft, não mergeada; consolida aplicação, K.BA e subsistemas.
- PR #52 (`feature/ba-rapl-multiscale-sweep-v1`): aberta, Draft, não mergeada; coleta RAPL multi-escala 100/100 concluída e análise exploratória registrada; validação independente entre campanhas pendente.
- PR #55 (`feature/ba-core-self-model-metabolic-v1`): aberta, Draft, não mergeada; SelfModelSnapshot e orçamento metabólico consultivo inicial; CI Rust/Python/K.BA aprovada no head validado, telemetria no host-alvo pendente.

## Estado por área

| Área | Estado conhecido | Limitações e próxima validação |
|---|---|---|
| Main / aplicação | A main contém baseline documental e governança, não a árvore de aplicação consolidada | Aguardar revisão e integração da PR #14 |
| Cognitive Core | Implementação presente na PR #14 | Revisão e CI do head atual; validar no ambiente-alvo |
| K.BA 0.1–0.4 | Implementações descritas na PR #14 | Validação integrada no Arch Linux e revisão do diff |
| K.BA 0.5 | Primitives iniciais de cancelamento, deadline, admissão e leases | Integrar ao ciclo real de workers/host e testar cancelamento no backend |
| ACCA | Modelo matemático e fluxo inicial | Calibrar parâmetros e executar benchmark A/B/C de qualidade equivalente |
| NAPA 1.0 | Registro/classificação multilabel implementados na linha de integração | Scores heurísticos não calibrados; não são probabilidades nem autoridade |
| NeSA 0.1 | Indexador semântico de páginas implementado na linha de integração | Sem grafo, embeddings de página ou relações factuais |
| RAG | Pipeline de ingestão e recuperação na linha de integração | Integridade de fonte não prova verdade da alegação; validar no host |
| NeuralModel Hub | Registro e descoberta inicial | Validar catálogo, licenças e sincronização de runtime |
| Adaptive Resource Manager | Estimativas, seleção, leases e residência iniciais | Estimativa não é contenção física; validar modelos e memória no host |
| Neural Elastic Execution | Simulador inicial de políticas de cache | Traces reais, latência/banda física e predição ainda pendentes |
| NeuralMap | Código e schemas na linha de integração | Validação funcional de UI/runtime e package I/O |
| NeuralPlugin / NeuralInjector | Especificações e implementação inicial em branches | Revisão de segurança, licença por pacote e verificação de integridade/autenticidade |
| BA Core | Cadeia de PRs dedicada, não integrada à main | Revisar em ordem; validar hardware e métricas antes de promover |
| RAPL multi-escala | PR #52; 100/100 pares concluídos; resultados exploratórios documentados | Variabilidade de 4,55%–38,00%; campanha reset-vs-stateful e predição independente pendentes |
| Self-Model / Metabolic Model | PR #55; módulo Rust read-only, orçamento consultivo CPU/RAM, testes e probe Linux procfs/hwmon | CPU é escopo System; RAM estimada atual tem confiança 0.0 e não habilita orçamento; probe no host Arch pendente |
| Sono computacional | Proposta arquitetural | Sem implementação; depende de OS, firmware, timers e política de estado |
| NeuralDNA / NeuralStem | Pesquisa/proposta | Definir contratos e ownership canônico antes de implementar |
| Swarm | Arquitetura futura | Sem rede distribuída validada |

## Evidência de validação conhecida

Para PR #52, o desenvolvedor reportou no host-alvo:
- 26 testes Python relacionados ao coletor aprovados;
- Ruff check e format check aprovados;
- Rust fmt e Clippy aprovados;
- 148 testes Rust aprovados nas suites reportadas;
- preflight RAPL aprovado, sem criar CSV/metadados nem executar brackets.

O sweep completo de 100 pares foi concluído e a análise exploratória está documentada em `docs/BA_CORE_RAPL_MULTI_SCALE_RESULTS.md`. Permanecem pendentes campanha controlada reset-vs-stateful, análise de incerteza entre campanhas e predição held-out independente. A validação local relatada para PR #52 não deve ser confundida com CI remota.

Para PR #55, GitHub Actions passou no head `a5269843b4086dabc476da261226174eeedd94ed`: BA Core (fmt, Clippy, 125 testes de biblioteca e 2 testes de exemplo), workflow geral (lint/testes Python) e K.BA Rust (fmt, Clippy e testes). O exemplo `metabolic_probe` compila, mas ainda não foi executado no host Arch Linux. A validação de sensores no host, semântica de RAM e calibração de estimativas continuam pendentes.

## Critérios de promoção para main

1. Dependências e contratos revisados.
2. Testes unitários, integração, propriedades e falhas negativas.
3. CI verde no head exato da PR.
4. Segurança, permissões e rollback revisados.
5. Benchmark reproduzível contra baseline.
6. Validação no hardware-alvo para qualquer alegação física.
7. Documentação, proveniência e inventário de licenças atualizados.
8. Revisão humana e integração na ordem correta da cadeia.

Não combinar percentuais de checkboxes do roadmap com percentuais de integração. São métricas diferentes.
