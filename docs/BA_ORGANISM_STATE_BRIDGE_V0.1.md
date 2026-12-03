# BA — Bridge Tipado do Estado do Organismo v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** implementação em branch; CI aprovado no commit de código `76d8e4f`; revisão/merge pendentes.  
**Base:** `928e947ebd16453f332e0f523138887bd480be04`.  
**Branch:** `feat/ba-organism-state-bridge-v0.1`.

## Objetivo

Conectar as estruturas de BA Core ao Developmental Snapshot Archive sem introduzir dependência BA Core → K.BA e sem confundir eventos do Journal com payloads de estado.

## API

`persist_organism_state(&mut ExecutionLedger, OrganismStateCapture)` valida e serializa:

1. **Developmental identity:** identity ID, lineage reference, phenotype ativo e referências independentes de NeuralDNA, NeuralStem e BACKBONE com maturidade, revisão, source ref, validation ref e content digest.
2. **Developmental memory:** episódios em ordem de append, IDs, identidade, ciclo Shadow de origem, tick, refs fenotípicas e avaliação Connectome completa.
3. **Connectome ativo:** revisão, nodes e synapses ordenados por ID.
4. **Connectome candidate:** revisão-base, revisão candidata, quantidade de casos de treino e grafo candidato.
5. **Phenotype state:** fenótipos adaptativos ordenados por region ID, com axes, sensitivity, learning rate, change bound, plasticity reserve e cost.
6. **Organism manifest:** refs para todos os snapshots anteriores, digest e hash, pai opcional e status de domínios ainda não persistidos.

O DTO é construído no Bridge com JSON determinístico: maps ordenados pelo serializer, listas ordenadas por IDs estáveis e episódios preservados em ordem de append. Valores numéricos são validados pelo BA Core antes da serialização.

## Proveniência e validação

Antes de gravar, a função exige:
- identity manifest válido e os três pilares presentes;
- cada episódio válido e pertencente à identidade atual;
- Connectome válido;
- candidate derivado do snapshot-base exato fornecido, não apenas com a mesma revisão;
- conjunto de fenótipos não vazio, válido e sem region IDs duplicados;
- Journal íntegro e, para cada episódio, eventos de Shadow aceito, ciclo integrado, candidato avaliado e episódio registrado, nessa ordem.

A captura começa com verificação de integridade do Ledger/Journal e termina com nova verificação. O manifesto pai, se fornecido, deve existir, ser íntegro, pertencer ao mesmo organismo e ter schema/artifact kind compatíveis.

## Publicação e falhas parciais

Cada artefato é gravado por `store_domain_snapshot_with_journal_events`, que atomiza o snapshot com seu evento `DomainSnapshotCommitted`. O manifesto é o último artefato. Sua existência indica que todos os snapshots obrigatórios desta captura foram gravados e referenciados.

Se uma etapa falhar após snapshots anteriores terem sido confirmados, eles permanecem append-only. O erro retorna os receipts já concluídos, permitindo retry idempotente ou reconciliação posterior. Nenhum artefato é apagado automaticamente. Repetir o mesmo capture ID com estado idêntico não duplica eventos; estado diferente com o mesmo ID conflita.

## Limites e estado não coberto

- Limite inicial por artefato: 8 MiB.
- Limite agregado por captura: 32 MiB.
- O Archive não interpreta o conteúdo; BA Core/Bridge validam a semântica.
- `body_topology`, `environment_state`, `metabolic_state` e `temporal_evidence` permanecem explicitamente null no manifesto.
- Ainda não há restauração read-only de DevelopmentalMemory/Connectome/phenotype a partir dos bytes persistidos.
- NeuralDNA, NeuralStem e BACKBONE continuam referências independentes; todos os fixtures atuais permanecem `SpecificationOnly`.
- Nenhuma promoção fenotípica, hereditariedade, rewiring, executor, escrita em cgroup, kernel, scheduler, firmware ou hardware.

## Testes adicionados

- persistência de identity/memory/Connectome/candidate/phenotype/manifest;
- integridade do manifesto e referências;
- retry idempotente sem duplicar Journal;
- encadeamento de manifesto pai;
- rejeição de memória sem proveniência Journal;
- rejeição de candidate derivado de outro grafo-base com revisão coincidente;
- rejeição de payload acima do limite antes de qualquer escrita.

## Próximos gates

1. CI Rust 1.75/stable, fmt, Clippy, Bridge/K.BA tests e GPL-3.0-only.
2. Caracterizar latência/tamanho e custo das verificações completas de integridade.
3. Implementar restore read-only com validação semântica e compatibilidade de schema.
4. Adicionar body topology, environment, metabolism e temporal evidence com DTOs próprios.
5. Implementar relatório de órfãos e reconciliação de manifestos.
6. Crash injection nos limites de gravação e restart.
7. Executar Zyphon somente após os gates de software aprovados.


## Fronteiras normativas do IA Roadmap

- Esta API é um adaptador interno de persistência entre BA Core e K.BA. **Não é uma operação do Browser–Repository Bridge Protocol v0**, não é exposta à extensão/modelo e não adiciona escrita ou execução ao broker local. O protocolo externo v0 e o gate ADR-0003 permanecem read-only (status, manifesto, leitura, ranges e busca). Qualquer futura escrita externa exige contrato e gate independentes.
- O Bridge traduz DTOs; BA Core não importa K.BA nem SQLite. K.BA valida envelope, tamanho, digest, hash-chain, transação e correlação Journal, mas não interpreta a semântica dos bytes.
- A memória persistida não concede autoridade nem permissão. Os eventos de estado são proveniência, não autorização de executor ou promoção fenotípica.
- A captura é vinculada a um capture ID, organismo e snapshots exatos. Alteração posterior cria novo capture ID; retry idêntico é idempotente.
- AIVP permanece especificação proposta. Os workflows CI verificam apenas os jobs/testes executados no commit; não constituem verificador independente de produção, atestação de runner, sandbox ou Completion Gate.
