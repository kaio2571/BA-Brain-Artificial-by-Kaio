# Pesquisa, hipóteses e validação

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## 1. Objetivo

A BA deve investigar mecanismos de adaptação sem proteger hipóteses favoritas contra refutação. O sistema de pesquisa precisa defender uma posição com evidências, procurar teorias alternativas, identificar condições de falha e remodelar a proposta quando os dados justificarem.

## 2. Registro de hipótese

Cada hipótese deve conter:
- identificador e versão;
- pergunta e mecanismo proposto;
- base teórica e referências;
- previsões observáveis;
- variáveis independentes/dependentes e fatores de confusão;
- baseline e hipóteses concorrentes;
- protocolo, seeds e ambiente;
- métricas, unidades e incerteza;
- critérios de aceitação, rejeição e parada;
- riscos e condições de rollback.

## 3. Processo de validação

1. **Formulação:** declarar mecanismo e previsões antes do experimento.
2. **Alternativas:** identificar explicações mais simples e modelos concorrentes.
3. **Falsificação:** especificar resultados que refutariam a hipótese.
4. **Análise dimensional/física:** verificar unidades, escalas, conservação, limites e consistência.
5. **Simulação:** testar invariantes e cenários controlados.
6. **Experimento:** coletar dados com proveniência, controle e repetição.
7. **Estatística:** reportar efeito, variabilidade, intervalos de incerteza e dados excluídos.
8. **Generalização:** avaliar em dados/ambientes held-out.
9. **Decisão:** aceitar, rejeitar, revisar ou manter inconclusivo.
10. **Reprodução:** preservar protocolo, código, revisão, dados e ambiente.

## 4. Precisão e economia computacional

O objetivo não é reduzir operações a qualquer custo. É minimizar custo total mantendo qualidade, estabilidade e incerteza dentro dos limites declarados.

Comparar:
- custo de CPU/GPU, memória, armazenamento, rede e energia;
- latência, throughput e tempo de preparação;
- qualidade, cobertura, erro e robustez;
- custo de controle/telemetria;
- pior região e tarefas raras;
- variabilidade entre seeds e ambientes.

Uma previsão só pode controlar execução após demonstrar calibração e benefício em dados independentes.

## 5. Protocolo para hardware e energia

- Identificar host, CPU, GPU, driver, sistema, versão do código e workload.
- Registrar escopo e unidade de cada contador.
- Separar Package, Core, DRAM e outros domínios; não somar domínios aninhados.
- Subtrair baseline com desenho pareado quando apropriado.
- Registrar duração, relógio e interferência externa.
- Preservar dados brutos e metadados.
- Analisar resíduos, incerteza e predição held-out.
- Não atribuir energia do pacote inteiro exclusivamente ao processo BA.

## 6. Shadow mode e experimentos

A ordem de segurança é:
`observação → previsão offline → shadow mode → sandbox → experimento limitado → promoção`

Em shadow mode, o sistema registra o que faria, mas não altera placement nem hardware. Experimentos posteriores precisam de autorização explícita, limites e rollback.

## 7. Revisão de posição

O mecanismo de pesquisa deve:
- defender a hipótese atual com evidência, não retórica;
- procurar literatura e modelos alternativos;
- testar explicações concorrentes;
- identificar pressupostos ocultos;
- distinguir resultado observado de inferência;
- alterar a hipótese quando falhar;
- manter registro de versões anteriores.

Não existe compromisso com uma teoria específica se os resultados a contradisserem.

## 8. Critérios de conclusão

Uma alegação técnica só é promovida quando possui protocolo reproduzível, comparação adequada, dados independentes, análise de incerteza, revisão de segurança e documentação. Resultados insuficientes devem ser marcados como inconclusivos, não como sucesso.
