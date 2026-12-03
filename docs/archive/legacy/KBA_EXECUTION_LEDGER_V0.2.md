<!-- Arquivo preservado como histórico em 2026-12-03; não é fonte do estado atual. -->

# K.BA Execution Ledger 0.2 — Host JSONL e cliente Python

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status:** implementação em desenvolvimento na branch `feat/kba-execution-ledger-host-api-v0.2`.  
**Base:** `489311318032904a9a9150bd7ff2b41206e2e154`.

## 1. Objetivo

Expor ao consumidor local a leitura e a inspeção do Execution Ledger 0.1 sem transferir ao Host JSONL a autoridade de executar adaptadores. O Host passa a ser proprietário de uma única instância do banco durante a vida do processo; o cliente Python fornece uma interface tipada para consultas.

O Ledger continua sendo um registro operacional separado da memória cognitiva SQLite, de NeuralDNA, NeuralStem e BACKBONE.

## 2. Inicialização e propriedade

- A ativação é opt-in por `KBA_EXECUTION_LEDGER_PATH`, com caminho absoluto para o arquivo SQLite.
- Sem a variável, o Host funciona normalmente sem Ledger; comandos de consulta retornam `ledger_not_configured`.
- O diretório pai informado deve ser dedicado ao banco do Ledger. Se ainda não existir, o módulo cria somente o diretório final e aplica modo Unix `0700`; se já existir, exige que ele seja um diretório real, sem symlink e já esteja em `0700`. Diretórios existentes nunca têm suas permissões alteradas automaticamente. Não apontar para `/`, `/tmp`, `Downloads`, `Documents`, a raiz do projeto ou qualquer diretório compartilhado. Os caminhos do banco e do lock também precisam ser arquivos regulares: symlinks e hard links preexistentes são recusados para evitar alterar permissões de arquivos externos.
- O Host mantém a instância aberta e o lock exclusivo do Ledger até encerrar.
- Na abertura, depois de adquirir o lock, executa `recover_interrupted`. Operações que permaneceram `executing` são marcadas `reconciliation_required`; nenhuma operação é repetida. O número de operações marcadas fica visível em `health`.
- Falha ao abrir ou recuperar o Ledger impede a inicialização quando o caminho foi explicitamente configurado. O erro é reportado no stderr pelo limite do processo e o Host termina com status não zero.

## 3. Comandos JSONL read-only

| Comando | Entrada | Saída |
|---|---|---|
| `ledger_get_operation` | `operation_id` | Registro de uma operação ou `ledger_operation_not_found` |
| `ledger_recovery_queue` | cursor composto opcional e `limit` | Página de operações `prepared` e `reconciliation_required` |
| `ledger_list_events` | `after_sequence` e `limit` | Página de eventos append-only |
| `ledger_verify_integrity` | sem argumentos | Confirmação ou erro de integridade |

- Limite máximo de página: 100 itens; valor padrão: 50.
- A fila usa cursor composto `created_at_unix_ms + operation_id` para ordenação estável.
- Eventos usam cursor de sequência monotônica.
- O Host não retorna caminho local, conteúdo de prompt, payload de adaptador, documentos, credenciais ou segredos.
- `verify_integrity` verifica estrutura SQLite, hashes de intenção/receipt e cadeia de hashes dos eventos.

## 4. Recuperação e autoridade

A única operação de escrita desta integração ocorre internamente durante o startup: marcar estados `executing` remanescentes como `reconciliation_required`, depois de obter o lock exclusivo. Isso reduz ambiguidade e não repete efeitos.

Não são expostos comandos JSONL para:
- `prepare`, `start`, `complete`, `recover_interrupted` manual ou `resolve_reconciliation`;
- execução de adaptadores, tarefas, comandos de shell ou chamadas externas;
- alteração de cgroups, kernel, scheduler, CPU, GPU, firmware ou hardware.

Reconciliação permanece uma decisão explícita do componente que verifica o sistema externo responsável pelo efeito. Um `evidence_ref` isolado nunca é tratado como prova.

## 5. Cliente Python

O construtor aceita `execution_ledger_path` opcional. Quando informado, injeta `KBA_EXECUTION_LEDGER_PATH` apenas no processo Host filho; o caminho deve ser absoluto. Quando omitido, o ambiente existente é herdado.

Métodos:
- `ledger_get_operation(operation_id)`
- `ledger_recovery_queue(after_created_at_unix_ms=None, after_operation_id=None, limit=50)`
- `ledger_list_events(after_sequence=0, limit=50)`
- `ledger_verify_integrity()`

O cliente valida identificadores, cursores e limites antes do envio; mantém serialização thread-safe, correlação de request_id, timeout e teto JSONL de 4 MiB.

## 6. Matriz de validação

- Host sem Ledger: health informa não configurado; consultas falham com código explícito.
- Caminho configurado: startup adquire lock, inicializa/abre o banco e aplica recovery conservador.
- Caminho relativo, diretório pai compartilhado/inseguro, symlink no diretório, ou symlink/hard link nos arquivos do banco/lock: startup falha fechado, sem alterar permissões de diretórios ou arquivos externos. Lock ocupado, schema incompatível ou erro na recuperação também impedem um Host aparentemente saudável. Corrupção detectada em consultas retorna erro; a verificação integral é acionada explicitamente por `ledger_verify_integrity`.
- Operação existente/inexistente e estados prepared/reconciliation_required.
- Paginação vazia, página completa, página final, cursor inválido e limite fora de 1–100.
- Eventos ordenados por sequência e cursor sem duplicar/regredir.
- Integridade válida e corrupção detectada.

- Teste adversarial confirma que um diretório existente em `0755` é rejeitado e permanece em `0755`; outro confirma que diretório final ausente é criado em `0700`. A recusa de symlink do banco também é testada contra um arquivo-alvo cujo conteúdo e modo permanecem inalterados.
- Cliente Python valida entradas, propaga códigos de erro, injeta caminho somente no processo filho e preserva request/response.
- Testes de regressão de Host JSONL, K.BA Runtime, Bridge, BA Core e política GPL-3.0-only.

## 7. Critérios de saída

- API read-only documentada e implementada no Host JSONL e cliente Python.
- Lock de propriedade único, fechamento correto e recovery de startup conservador demonstrados.
- Nenhuma execução de adaptador exposta pelo Host.
- Limites de paginação e request preservados.
- Rust 1.75, Rust stable, Clippy, rustfmt, testes Rust/Python e licença aprovados no HEAD exato.
- PR revisada sem merge automático. Testes de CI não substituem validação específica no Zyphon quando o contrato físico for alterado.
