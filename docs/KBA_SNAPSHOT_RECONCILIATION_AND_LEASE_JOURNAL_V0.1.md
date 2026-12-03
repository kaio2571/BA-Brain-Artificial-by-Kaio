# K.BA — Reconciliação de Snapshots e Journal + Lease Lifecycle v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** implementação em branch; não integrada à `main`.  
**Base:** `2cf18c2adddb879cf128c563548e9f6fcacba0a4`.

## A. Reconciliação read-only do Archive

`reconcile_domain_snapshots(&ExecutionLedger)` produz relatório sem modificar banco, Journal ou operações.

A verificação:
- executa o verificador de integridade existente;
- pagina snapshots e eventos Journal;
- correlaciona `DomainSnapshotCommitted` por subject/snapshot ID e correlation ID;
- compara artifact kind, organism ID e schema quando os metadados correspondentes estão presentes;
- detecta commit sem snapshot, snapshot sem commit, evento duplicado, divergência de correlação/metadados e pai ausente/incompatível;
- não declara `Consistent` quando a integridade global ou a leitura de alguma fronteira não foi comprovada.

A API de leitura do Archive valida payload digest e interrompe a paginação diante de corrupção; nesse caso o relatório contém ReadFailure e não tenta reparar os dados. Integridade da cadeia e reconciliação semântica são resultados distintos.

## B. Registro durável de ciclo de vida dos leases

`LeaseLifecycleJournal` adiciona um adaptador append-only para metadados de:
- LeaseGranted;
- LeaseRenewed;
- LeaseReleased;
- LeaseCancelled;
- LeaseExpired.

O registro mantém lease ID, correlation ID opcional, vetor de recursos e TTL relativo. Não grava prompts, argumentos livres, credenciais ou payloads de usuário.

### Recuperação conservadora

O `ExecutionLeaseManager` continua process-local. `recover_after_restart` reconstrói apenas o histórico e classifica qualquer lease ainda sem transição terminal como `InterruptedAfterRestart`. Nenhuma reserva é recriada, nenhum handle é reconstruído e nenhuma operação é repetida.

O chamador deve:
1. adquirir o ExecutionLease process-local;
2. persistir LeaseGranted;
3. somente iniciar a operação governada depois do recibo Journal;
4. se a gravação falhar, liberar o handle e não iniciar a operação;
5. registrar renovação/cancelamento/expiração/liberação com base em evento observado.

O adaptador não decide por si só que um TTL expirou: `record_expired` exige que o chamador tenha evidência temporal para essa transição. TTL armazenado é metadado relativo, não um `Instant` reconstruível.

## Testes

- snapshot com evento correspondente classificado Consistent;
- evento commit sem snapshot classificado MissingSnapshot;
- eventos de commit duplicados detectados sem mutação;
- lifecycle grant → renew → release;
- lease sem evento terminal após reopen classificado InterruptedAfterRestart;
- rejeição de terminal sem grant, grant duplicado e renewal após terminal.

## Limites / próximos gates

- A reconciliação não corrige nem apaga registros, não cria snapshots e não faz replay.
- A persistência de lifecycle não transforma o ExecutionLeaseManager em scheduler durável nem reconstitui reservas.
- Ainda é necessário integrar o adaptador no ponto de admissão de execução, com política de falha fechada e testes de crash em cada fronteira.
- A verificação AIVP independente, runner atestado, assinatura de recibos, key store e autoridade humana operacional continuam pendentes.
- Não habilitar executor adaptativo nem escrita em cgroups, kernel, scheduler, firmware ou hardware por este incremento.

## Conformidade de fronteira

Journal e Execution Ledger mantêm suas cadeias separadas. Correlation ID liga referências, mas não concede autoridade. Nenhum endpoint de escrita/execução foi acrescentado ao Browser–Repository Bridge Protocol v0; ADR-0003 continua obrigatório.
