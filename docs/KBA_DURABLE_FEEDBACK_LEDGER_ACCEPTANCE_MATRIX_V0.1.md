# K.BA Durable Feedback Ledger v0.1 — Matriz de aceitação

> Proveniência: matriz originalmente auditada no upstream `K410Sh4/BA-Brain-Artificial-by-Kaio`, PR #135. O port no fork `kaio2571/BA-Brain-Artificial-by-Kaio` exige CI e revisão do SHA próprio; os runs upstream abaixo não são evidência de execução no fork.

**Data da auditoria:** 2026-11-26  
**Revisão de conteúdo da especificação usada nesta auditoria:** commit `2049852c67fa934861b92264d76dfd3c4ce84a8a` ([histórico](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/commit/2049852c67fa934861b92264d76dfd3c4ce84a8a)).  
**Proveniência confirmada:** `2049852` tem parent `8a97be6`; o commit de criação da matriz `c5336d6` é filho direto de `2049852`; o commit `23a2e63` que ligou a matriz à especificação é filho direto de `c5336d6`. Portanto, `2049852` é a revisão-fonte auditada, enquanto `23a2e63` era o HEAD da PR #135 após a inclusão do vínculo — não são SHAs concorrentes.  
**HEAD da PR #135 verificado antes desta reconciliação final da matriz:** `4246f0f4cada2408fc6bf358f32d955784cd5a27`; inclui a atualização da fronteira de privacidade. Esta edição da matriz avança a branch da PR #135 novamente.  
**Implementação:** PR #137, branch `feat/kba-durable-feedback-ledger-v0.1`, HEAD `35149c9caabffe8d98544bd0d60fd2fda6337648`.  
**CI exata da implementação:** [run 45891969012](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45891969012) — Rust 1.75: formatação, Clippy e 30 testes; Python/Ruff: 42 testes; License Policy aprovada.  
**Regressão integrada #126:** HEAD `eecffb2c5d8e86b86df7073838d4a172e51f46cf`, base #137 `35149c9...`; [workflow combinado 45892497874](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45892497874) — Rust 30 e Python/Ruff 44 testes; [workflow focado 45892498073](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45892498073) — 13 testes; ambos passaram.

## Como interpretar

- **PASS** — requisito verificado no código e coberto por teste identificado no HEAD acima.
- **PASS — LIMITE EXPLÍCITO** — requisito satisfeito dentro do contrato v0.1, com fronteira documentada.
- **FORA DO ESCOPO** — a especificação não promete essa capacidade; não deve ser apresentada como concluída.
- **PENDENTE** — falta evidência ou revisão necessária para promoção.

A matriz avalia implementação e regressões de software. Não converte testes de CI em prova de perda de energia, confiabilidade de mídia, aprendizagem causal ou operação de produção.

## Matriz requisito → implementação → teste

| ID | Requisito da #135 | Implementação observada | Teste/evidência | Resultado |
|---|---|---|---|---|
| DB-01 | Abrir o SQLite e verificar integridade estrutural antes de usar o schema ou recuperar feedback | `memory.py:117–132` executa `PRAGMA integrity_check` e falha fechado | `test_database_integrity_is_checked_before_schema_initialization`, teste 396–405 | **PASS** |
| DB-02 | Configuração SQLite de durabilidade | `memory.py:64–116` aplica `journal_mode=DELETE`, `synchronous=FULL`, `foreign_keys=ON` e `secure_delete=ON` | `test_sqlite_durability_pragmas_are_applied`, teste 466–478 | **PASS** |
| DB-03 | Migração v1→v2 preserva snapshots, eventos, hashes, namespace e permissões | `memory.py:133–206` cria a tabela v2 na mesma base; os namespaces continuam particionados pelo campo `namespace` | `test_database_v1_migrates_to_v2_without_changing_snapshot_events_or_namespaces`, teste 479–523; permissões também verificadas na suíte de memória | **PASS** |
| DB-04 | Schema contém identidade da operação, pedido canônico, estado e timestamps; identidade semântica é única por namespace | `memory.py:133–206` cria `cognitive_feedback_operations`, chave primária `operation_id`, unique semantic key e índice de pendências | Migração e `test_feedback_intent_is_durable_and_commit_is_atomic`, teste 664–828 | **PASS** |
| IN-01 | Validar identidade, outcome e learning rate finito antes de inserir uma intenção | `memory.py:452–508` valida tipos, comprimentos, domínio de outcome e taxa | `test_feedback_request_validation_rejects_invalid_fields_before_insert`, teste 425–465, dez variações inválidas | **PASS** |
| IN-02 | Construir payload mínimo e digest que inclua os campos que alteram plasticidade; remover conteúdo livre | `memory.py:452–508` conserva somente campos tipados, serializa canonicamente e calcula SHA-256 | `test_feedback_intent_is_durable_and_commit_is_atomic`, teste 664–828, verifica notas, prompt, conversa e documento ausentes dos bytes do DB; conflitos de outcome/taxa também são exercitados | **PASS** |
| IN-03 | Commitar a intenção antes de qualquer mutação no host | `memory.py:671–799` executa prepare transacional; `client.py:542–616` só despacha depois do prepare | `test_failed_prepare_never_dispatches_host_mutation`, teste 882–896; crash depois do prepare, antes do dispatch, no teste de matriz | **PASS** |
| IN-04 | Mesmo identity + mesmo digest retoma a mesma intenção pending; digest divergente conflita | `memory.py:671–799` retorna a linha existente ou rejeita digest divergente | `test_feedback_intent_is_durable_and_commit_is_atomic`, teste 664–828, verifica o mesmo `operation_id` e conflito por outcome/taxa | **PASS** |
| IN-05 | Uma única operação pending por namespace; mais de uma pending deve bloquear recuperação sem aplicar nenhuma | Prepare recusa segunda identidade; `client.py:441–458` verifica cardinalidade antes de replay; `record_feedback` aplica a mesma guarda | `test_multiple_pending_operations_fail_closed_before_any_replay`, teste 586–647, injeta duas linhas válidas diretamente no SQLite e confirma zero aplicações | **PASS** |
| AP-01 | Dispatch at-least-once e aplicação idempotente pelo identity compatível do host | `client.py:348–440` diferencia identidade já aplicada, replay novo e conflito de versão/endpoint | `test_process_crash_recovery_replays_feedback_once`, teste 897–937; integração evidence-driven #126 em CI anterior | **PASS** |
| AP-02 | Erro de transporte/timeout ambíguo mantém pending; rejeição determinística é persistida e retry não redispatcha | `client.py:348–440`; `memory.py:998–1036` persiste a rejeição | `test_apply_error_classification_preserves_durable_intent`, teste 829–862, cobre ambos os caminhos | **PASS** |
| CM-01 | Commit de snapshot, evento metadata-only e status terminal na mesma transação | `memory.py:819–997` usa `BEGIN IMMEDIATE`, valida precondições e grava os três elementos | `test_feedback_intent_is_durable_and_commit_is_atomic`, teste 664–828 | **PASS** |
| CM-02 | Falha SQLite durante a conclusão deixa snapshot anterior e intenção pending | Rollback dentro de `commit_feedback_operation` | `test_sqlite_commit_error_rolls_back_snapshot_event_and_ledger`, teste 938–1001 | **PASS** |
| CM-03 | O store, e não apenas o cliente, exige versão exatamente `expected_network_version + 1` | `memory.py:509–551` e `819–997`; cliente usa o mesmo teto e sucessor | `test_applied_feedback_at_expected_version_is_recovery_conflict` e verificação direta no teste atômico, teste 664–881 | **PASS** |
| CM-04 | Não criar intenção se não existe sucessor representável no SQLite INTEGER assinado | `SQLITE_INTEGER_MAX` compartilhado; precondição recusa `version >= SQLITE_INTEGER_MAX` antes do insert | `test_feedback_prepare_rejects_version_without_sqlite_successor`, teste 406–424 | **PASS** |
| RC-01 | Crash após intenção persistida e antes do dispatch | O host é encerrado por SIGKILL após prepare | `test_process_crash_recovery_replays_feedback_once`, teste 897–937, caso `crash_after_prepare` | **PASS** |
| RC-02 | Crash após a resposta da mutação e antes do export pós-mutação | Failpoint encerra cliente e host nesse intervalo | Mesmo teste, caso `crash_after_host_mutation_before_export`, teste 897–937 | **PASS** |
| RC-03 | Crash após export pós-mutação e antes de iniciar a transação SQLite | Failpoint confirma dois exports, versão 8 e um feedback; mata antes de entrar no método de commit | Mesmo teste, caso `crash_after_export_before_commit`, teste 897–937 | **PASS** |
| RC-04 | Crash dentro da transação SQLite | Trigger determinístico encerra o processo durante a conclusão | Mesmo teste, caso `crash_during_commit`, teste 897–937 | **PASS** |
| RC-05 | Crash depois do commit, antes da resposta ao chamador | Commit é concluído e o processo encerra antes da resposta; retry devolve resultado armazenado | `test_committed_result_survives_crash_before_caller_response`, teste 1059–1075 | **PASS** |
| RC-06 | Recovery de endpoint alterado com o mesmo ID permanece pending; definição inalterada permite recuperar na versão esperada | `memory.py:509–551`, `client.py:348–440`; fingerprints canônicos e barreira de versão | `test_recovery_refuses_same_id_with_changed_endpoint_definition`, teste 1100–1124; recuperação exata também é coberta pelos casos de crash | **PASS** |
| RC-07 | Payload/digest adulterado deve bloquear recuperação e preservar o snapshot | `memory.py:552–670` valida a intenção decodificada antes de replay | `test_corrupt_pending_ledger_payload_blocks_recovery`, teste 1076–1099 | **PASS** |
| RT-01 | Tombstone de identidade committed deve sobreviver ao pruning de eventos e do histórico limitado da rede | A tabela do ledger não é podada junto com eventos/rede | `test_committed_identity_survives_event_and_feedback_history_pruning`, teste 1002–1058 | **PASS** |
| SW-01 | Um escritor ativo por namespace; lock liberado pelo kernel quando processo termina; store stale não pode gravar após handoff | `memory.py:393–451` usa `flock` não bloqueante em arquivo por namespace e exige lock em mutações | `test_writer_lock_is_enforced_across_independent_processes`, teste 524–585; `test_writer_lock_is_exclusive_and_released`, teste 648–663; crash/restart também reabre o lock | **PASS — LIMITE EXPLÍCITO** |
| PV-01 | Minimização de conteúdo: notas, prompts, conversa e documentos brutos não entram no ledger/evento | `memory.py:452–508` extrai somente campos tipados | `test_feedback_intent_is_durable_and_commit_is_atomic`, teste 664–828, verifica sentinelas nos bytes do DB | **PASS — MINIMIZAÇÃO** |
| PV-02 | Permissão local do arquivo e opções SQLite de proteção configuradas | `memory.py:64–116` aplica modo `0600`, `foreign_keys=ON` e `secure_delete=ON`; a conexão também usa `journal_mode=DELETE` e `synchronous=FULL` | Migração v1→v2 verifica modo `0600` em `test_database_v1_migrates_to_v2_without_changing_snapshot_events_or_namespaces`; `test_sqlite_durability_pragmas_are_applied` verifica diretamente `journal_mode` e `synchronous`. `foreign_keys` e `secure_delete` aparecem na configuração do código, sem assertion dedicada na regressão atual | **PASS — CONFIGURAÇÃO INSPECIONADA; ASSERTIONS PARCIAIS** |
| PV-03 | Criptografia em repouso e apagamento físico seguro | Não implementados/garantidos pelo contrato v0.1 | Inspeção do caminho `memory.py`; não há SQLCipher, gestão de chaves ou prova de sanitização física de SSD/flash | **FORA DO ESCOPO** |

## Limites que permanecem fora do aceite v0.1

1. **Lock advisory:** `flock` protege processos que respeitam esta interface. Um escritor externo que altere o SQLite diretamente pode ignorá-lo; isso não é multi-writer seguro.
2. **`replace_state()`:** crash-consistency do state-sync permanece fora do Ledger v0.1; o marcador de retry continua volátil.
3. **`validation_ref`:** é uma identidade fornecida pelo orquestrador, não autenticação da avaliação nem prova criptográfica de origem.
4. **Durabilidade física:** SQLite + SIGKILL em CI não são teste de perda elétrica, falha de firmware, corrupção física de mídia ou recuperação de hardware.
5. **Semântica distribuída:** a garantia é intenção durável + dispatch at-least-once + aplicação idempotente + commit local atômico. Não é exactly-once distribuído.
6. **Privacidade e armazenamento:** minimização de conteúdo, modo de arquivo `0600` no caminho testado e PRAGMAs SQLite não equivalem a criptografia em repouso, controle de acesso do host ou apagamento físico seguro. Não há criptografia do banco no v0.1; `secure_delete=ON` não prova sanitização física em SSD/flash, snapshots ou copy-on-write.
7. **Crescimento:** tombstones `committed/rejected` não são podados para preservar deduplicação. Não existe política de compactação aprovada; volume do banco e custo de `integrity_check` em escala permanecem sem benchmark.

## Parecer desta matriz

**Cobertura de software v0.1 upstream: aprovada nos HEADs e runs históricos indicados.** Isso não aprova automaticamente o port do fork. A matriz não substitui revisão humana independente. A validação no fork usa o SHA e workflows próprios; nenhuma promoção para `main` é inferida por esta especificação.

**Não declarar Phase 5.3 concluída.** Gate D continua separado e ainda não iniciado.


## Itens P2 para uso prolongado

Os itens abaixo não invalidam o aceite de software v0.1, mas permanecem pendentes antes de alegações de operação contínua em escala:

1. Medir 10 mil, 100 mil e 1 milhão de operações; registrar tamanho do banco, bytes por operação/tombstone, tempo de abertura e duração de `PRAGMA integrity_check` em condições cold/warm reproduzíveis.
2. Projetar arquivamento/compactação que preserve tombstones e deduplicação, ou definir formalmente uma janela de replay. Não remover identidades `committed/rejected` sem substituto seguro.
3. Documentar e testar backup/restore, integridade pós-restore, disco cheio, permissões, erros de leitura e recuperação de corrupção lógica.
4. Especificar e testar crash-consistency de `replace_state()` em protocolo e crash matrix separados.
5. Formalizar a autoridade, origem, unicidade, estabilidade, retry, ciclo de vida e autenticidade de `validation_ref`.

Esses itens não autorizam iniciar Gate D nem promover para produção.
