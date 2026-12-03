# BA — Restauração Read-only do Estado Desenvolvimental P3 v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** implementação em branch; não integrada à `main`.  
**Base:** `2cf18c2adddb879cf128c563548e9f6fcacba0a4`.  
**Dependência:** P0/P1/P2 integrados.

## Objetivo

Reconstruir semanticamente um estado desenvolvimental previamente persistido sem ativá-lo, promovê-lo ou executar componentes. O K.BA continua autoridade operacional e armazenamento de bytes; o Bridge resolve referências e reconstrói tipos validados do BA Core.

## API

`restore_organism_state(&ExecutionLedger, manifest_snapshot_id)`:

1. verifica a integridade do Ledger;
2. carrega o manifesto e valida schema, identidade, captura, pai e limites de side effects;
3. resolve cada referência por snapshot ID e compara identidade, domínio, schema, sequência, digest e hash;
4. reconstrói identidade e os três pilares independentes;
5. reconstrói DevelopmentalMemory e valida cada episódio;
6. reconstrói Connectome ativo e candidato, verificando que o candidato deriva da topologia e das arestas do Connectome-base arquivado;
7. reconstrói fenótipos, limites numéricos, regiões duplicadas e referência fenotípica;
8. verifica proveniência Journal ordenada para Shadow aceito, ciclo integrado, avaliação de candidato e episódio registrado.

O resultado é um valor detached `RestoredOrganismState`. A função não grava no Ledger e não atualiza um organismo ativo.

## Limites e garantias

- P3 restaura somente os domínios presentes no P2: identidade, memória, Connectome, candidato e fenótipo.
- Body topology, environment, metabolismo e temporal evidence permanecem explicitamente null no schema v1; qualquer payload diferente é rejeitado nesta implementação.
- NeuralDNA, NeuralStem e BACKBONE conservam suas maturidades armazenadas; a restauração não promove pilares.
- O construtor de candidato reconstruído valida topologia, identidade de arestas, limites e revisão adjacente. Ele não prova sozinho que o treino ocorreu; essa proveniência continua sendo verificada no Journal.
- Candidatos não são promovidos, Connectome ativo não é substituído, hereditariedade e rewiring não são executados.
- Integridade de hashes comprova integridade dos bytes referenciados, não autoria, verdade científica ou autorização operacional.
- O teste de round-trip com reabertura é distinto de crash injection e de atestação independente AIVP.

## Testes e evidências planejados

- round-trip semântico: persist → close → reopen → restore;
- comparação de identidade, memória, Connectome, candidato e fenótipos;
- rejeição de schema desconhecido e referências incompletas;
- rejeição de manifesto/pai ou artefato incompatível;
- confirmação de que restore não acrescenta eventos nem altera a decisão do candidato;
- execução no CI Rust 1.75/stable;
- probe Zyphon usando o mesmo Journal e Shadow ID, mantendo explicitamente a parte desenvolvimental como fixture controlada.

## Fronteiras normativas

A restauração é uma API interna do Bridge BA Core ↔ K.BA. Não cria endpoints de escrita/execução no Browser–Repository Bridge Protocol v0; ADR-0003 permanece read-only. Nenhum snapshot concede permissão. AIVP independente, runner atestado, assinatura de evidências e Completion Gate continuam fora deste incremento.


## Nota de integração ponta a ponta

O probe `developmental_validation_probe` agora grava a captura P2 no mesmo Execution Ledger em que está registrado o Shadow aceito e o ciclo integrado. Após `drop(ledger)` e reopen, o probe chama `restore_organism_state` pelo snapshot ID do manifesto e compara semanticamente identity, DevelopmentalMemory, Connectome ativo, Connectome candidate e fenótipos. O Shadow cycle ID é o mesmo usado na origem do episódio. A série baseline/pressão/recuperação continua fixture desenvolvimental controlada e não é apresentada como telemetria física.

Esse teste prova a continuidade de armazenamento e restauração para o escopo P2 capturado; crash injection, AIVP independente e restauração dos domínios ausentes continuam fora de P3.
