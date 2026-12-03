<!-- Arquivo preservado como histórico em 2026-12-03; não é fonte do estado atual. -->

# K.BA Execution Ledger 0.3 — Developmental Snapshot Archive

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** implementação em branch; CI/revisão pendentes.  
**Base:** `3887b9b700adfdbf58d40201ddb0df21deaebe9c`.  
**Branch:** `feat/ba-developmental-snapshot-archive-v0.1-impl`.

## Objetivo

Adicionar armazenamento durável e versionado para snapshots de estado do organismo sem converter o Decision Journal em armazenamento de payloads e sem introduzir dependência BA Core → K.BA.

## Alterações da versão

- Schema SQLite v1/v2→v3 com tabela `developmental_snapshots`.
- `DomainSnapshotInput`, `DomainSnapshot`, `DomainSnapshotReceipt` e `DomainSnapshotsPage`.
- `store_domain_snapshot_with_journal_events` grava snapshot e eventos correlacionados em uma única transação `IMMEDIATE`.
- Cada evento do lote exige `correlation_id == snapshot_id`.
- Repetição do mesmo ID e envelope/payload retorna receipt idempotente sem duplicar eventos; conteúdo diferente retorna `SnapshotConflict`.
- Snapshot pai deve existir e pertencer ao mesmo `organism_id`.
- SHA-256 do payload e hash-chain independente dos snapshots.
- Triggers append-only para impedir UPDATE/DELETE.
- Leitura por ID e paginação verificam o digest; `verify_integrity` verifica cadeia, payloads e faixa de sequências Journal vinculada ao snapshot.

## Envelope armazenado

- snapshot ID e organism ID;
- domain e artifact kind (identificadores ASCII minúsculos);
- schema version e source revision;
- parent snapshot ID opcional;
- payload binário opaco;
- payload SHA-256;
- timestamp de criação;
- faixa de sequências do lote Journal;
- previous hash e snapshot hash.

O K.BA valida o envelope, tamanho e integridade dos bytes, mas não interpreta se o payload é um Connectome, identidade ou memória válida. Essa validação pertence ao Bridge/BA Core.

## Limites de segurança

- Tamanho máximo inicial: 8 MiB por snapshot e 4 snapshots por página (até 32 MiB brutos). Valores conservadores provisórios; devem ser medidos com payloads reais antes de otimização.
- O Archive não deve receber prompts, credenciais, documentos do usuário ou conteúdo arbitrário.
- O Journal continua metadata-only.
- O Archive não concede permissão, não executa ações e não promove fenótipo.
- O conteúdo é opaco; digest/hash-chain não substituem assinatura criptográfica nem autoridade de aprovação.
- Nenhuma API Host JSONL de escrita de snapshots é exposta nesta versão.

## Testes adicionados

- persistência, leitura, close/reopen e integridade;
- retry idempotente sem duplicar Journal;
- conflito de ID com conteúdo diferente;
- rejeição de parent cross-organism;
- falha injetada no insert do snapshot após append Journal, verificando rollback de ambos;
- rejeição de correlação Journal divergente;
- detecção de adulteração do payload;
- triggers append-only;
- migração de schema v2 para v3.

## Próximos gates

1. CI Rust 1.75/stable, fmt, Clippy, testes K.BA/Bridge e GPL-3.0-only.
2. Integrar DTOs determinísticos no Bridge para identidade e memória desenvolvimental.
3. Persistir snapshots reais de Connectome e fenótipos sem promoção.
4. Implementar restore read-only e reconciliação de refs.
5. Crash injection em cada fronteira transacional.
6. Só depois executar o gate físico no Zyphon sobre o SHA exato aprovado.

