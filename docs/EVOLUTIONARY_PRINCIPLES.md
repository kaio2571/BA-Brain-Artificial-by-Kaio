# Princípios evolutivos da Brain Artificial

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## 1. Adaptação como princípio organizador

A BA é concebida para investigar como uma arquitetura computacional pode adaptar sua organização ao ambiente em que opera. A natureza fornece princípios de pesquisa — não uma licença para assumir equivalência biológica.

## 2. Princípios

- **Nicho ambiental:** cada região opera sob condições locais de recursos, carga, sinais e restrições.
- **Especialização:** componentes podem desenvolver funções mais específicas quando isso melhora resultados mensuráveis.
- **Plasticidade:** conexões e prioridades podem mudar, desde que o tipo de plasticidade esteja claramente definido.
- **Homeostase:** variáveis críticas permanecem dentro de envelopes de segurança.
- **Alostase:** o sistema pode antecipar demandas e ajustar alocação dentro desses envelopes.
- **Diversidade:** evitar que otimização média elimine funções raras ou alternativas úteis.
- **Herança versionada:** estados/blueprints devem ter identidade, linhagem e proveniência.
- **Seleção por evidência:** adaptações vantajosas precisam superar baselines e ser reproduzíveis.
- **Reversibilidade:** toda mudança estrutural experimental precisa de snapshot e rollback.

## 3. Escalas temporais e ciclo sono-vigília

| Escala/fase | Processo | Exemplo computacional |
|---|---|---|
| Vigília — rápida | Homeostase e alostase | Ajustar filas, prioridades e alocação dentro de envelopes de segurança |
| Vigília — intermediária | Plasticidade operacional | Reponderar rotas, trocar estratégias e especializar parâmetros reversíveis |
| Sono profundo | Consolidação | Organizar memórias, estatísticas, experiências e linhagens |
| Sono REM | Investigação evolutiva | Formular hipóteses, gerar variantes arquiteturais e simulá-las em isolamento |
| Despertar | Validação e promoção | Verificar integridade, regressões e autorização antes de qualquer adoção |
| Desenvolvimento lento | Evolução estrutural | Alterar blueprints e organização somente após evidência acumulada |

A evolução estrutural deverá ocorrer preferencialmente no ambiente experimental REM. Isso não significa que o REM seja o único momento de aprendizado, nem que a BA precise executar todas as simulações em todo ciclo. O orçamento depende da elegibilidade, da carga operacional e dos recursos disponíveis. Essas escalas são hipóteses arquiteturais e precisam ser ajustadas por experimento.

## 4. Homeostase e alostase

Homeostase mantém variáveis dentro de limites viáveis. Alostase ajusta antecipadamente alvos ou alocação conforme demanda prevista. O controlador alostático nunca deve ultrapassar os envelopes homeostáticos.

Variáveis candidatas: temperatura, energia, pressão de memória, capacidade disponível, latência, integridade de estado, filas e taxa de falhas. Cada variável precisa de unidade, fonte, frequência, limite, atraso e política de fallback.

## 5. Sono computacional e REM evolutivo

O sono computacional é uma proposta de ciclo de baixa atividade que separa consolidação de exploração estrutural:
1. **Vigília:** operar, perceber o ambiente, aprender e registrar experiências.
2. **Preparação:** verificar elegibilidade, concluir/suspender tarefas permitidas e salvar estado íntegro.
3. **Sono profundo:** consolidar memórias, índices, estatísticas, evidências e linhagens.
4. **Sono REM:** formular hipóteses, criar configurações candidatas e simular especializações/reorganizações em sandbox.
5. **Validação:** comparar candidatos com baselines, verificar integridade, regressões, custos e incerteza.
6. **Despertar:** retomar a operação e promover somente alterações aprovadas e autorizadas.

O REM é o principal ambiente proposto para experimentação evolutiva estrutural; não é um mecanismo de mutação direta da arquitetura ativa. A vigília continua responsável por adaptação operacional e coleta de experiência. O sono profundo consolida o histórico que orienta os experimentos REM.

A analogia REM descreve simulação computacional, não sono biológico. Em suspensão S3 ou hibernação S4, o processador não executa a BA. Uma futura solução pode usar temporizadores de despertar e ciclos de manutenção, se suportados pelo hardware, firmware e sistema operacional.

## 6. Limites físicos

Software pode selecionar algoritmos, reorganizar dados e processos, controlar interfaces documentadas e programar dispositivos reconfiguráveis autorizados. Isso não significa que possa reescrever arbitrariamente o silício. Firmware, BIOS, microcode, FPGA e fabricação física são domínios distintos, cada um com interfaces, limites, riscos e permissões próprios.

## 7. Promoção evolutiva

Uma mudança estrutural deve:
- ser gerada em ambiente isolado;
- possuir versão e proveniência;
- ser comparada a baseline;
- ser avaliada em múltiplas seeds e ambientes;
- medir qualidade, custo, energia e pior caso;
- preservar diversidade e funções raras;
- passar por validação independente;
- ter rollback testado;
- receber autorização antes de afetar o runtime operacional.

## 8. Antiobjetivos

- Não otimizar somente throughput médio.
- Não tratar scores heurísticos como probabilidades.
- Não confundir adaptação de software com modificação física do processador.
- Não remover componentes apenas por baixa frequência de uso sem medir funções raras.
- Não promover hipótese biologicamente inspirada sem evidência de benefício computacional.
