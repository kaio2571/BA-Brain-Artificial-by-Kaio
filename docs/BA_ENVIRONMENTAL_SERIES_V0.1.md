# BA — Séries Temporais Ambientais v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** implementação em branch; não integrada à `main`.  
**Base:** `2cf18c2adddb879cf128c563548e9f6fcacba0a4`.  
**Responsabilidade:** BA Core, independente do K.BA e do Bridge.

## Objetivo

Transformar observações ambientais repetidas em histórico temporal limitado por stream, sem perder proveniência ou misturar relógios/épocas diferentes.

## Contrato

`EnvironmentalSeries::ingest` recebe um `TemporalEvidenceSnapshot` já avaliado por `assess_body_snapshot`. Um item só entra na série quando:
- `TemporalAssessment::Fresh`;
- `TemporalSequenceAssessment::Qualified`;
- status `Measured` ou `Estimated`;
- observação validada, timestamp/sequence presentes e valor finito.

A chave de stream preserva provider, métrica, scope, device e clock domain completo. Mudança de época/boot inicia outro stream; nunca se calculam tendências entre domínios temporais diferentes.

A retenção é bounded por stream (1–4096 amostras). Amostras antigas são removidas por FIFO. Rejeições e evicções são quantificadas no recibo de ingestão.

## Tendências

A primeira versão oferece apenas tendência endpoint (delta e taxa por segundo) quando existem pelo menos duas amostras no mesmo stream e elapsed monotônico positivo. Não interpola lacunas, não suaviza valores, não presume frequência de amostragem e não converte unidades. Tendências são evidência descritiva; não alteram Allostasis, fenótipo, orçamento ou executor.

## Testes

- série limitada e evicção FIFO;
- tendência dentro de um único clock domain;
- isolamento de epochs/domínios distintos;
- rejeição de amostras stale ou sem qualificação de sequência;
- rejeição de regressão de sequence;
- rejeição de capacidade acima do limite.

## Próxima etapa

Depois da avaliação das séries reais do Zyphon, definir agregação robusta, lacunas, qualidade de amostragem e critérios de alerta. Só então considerar fornecer tendências aos controladores adaptativos, mantendo a série observacional separada do mecanismo de decisão.
