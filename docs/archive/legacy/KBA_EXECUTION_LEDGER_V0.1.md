<!-- Arquivo preservado como histórico em 2026-12-03; não é fonte do estado atual. -->

# K.BA Execution Ledger 0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Objetivo

O Execution Ledger registra a intenção operacional antes da execução, mantém a transição de estado durável e armazena um recibo compacto depois que o resultado é conhecido. Sua responsabilidade é continuidade e reconciliação de operações — não memória cognitiva, hereditariedade ou desenvolvimento estrutural.

O Ledger é um módulo próprio do K.BA Runtime em Rust. Ele usa SQLite e permanece separado do banco de snapshots/eventos cognitivos de `kba_bridge.KbaMemoryStore`.

## Fluxo de execução rastreada

```text
validar request + plano + admissão
              |
              v
       PREPARED (commit)
              |
              v
       EXECUTING (commit)
              |
              v
   ComponentExecutor / efeito
              |
              v
     receipt (commit)
      /     |      \\
 succeeded partial failed
```

O método `CognitiveRuntime::execute_with_ledger` aplica esta ordem:

1. valida capacidade de leases e calcula o plano antes de qualquer execução;
2. grava a intenção, sem input ou conteúdo do usuário;
3. faz commit da transição para `executing`;
4. só então chama os adaptadores registrados;
5. persiste o resultado agregado como receipt.

O método legado `execute` continua disponível para compatibilidade, mas não oferece durabilidade do Ledger. Chamadores que precisam de rastreabilidade de execução devem usar explicitamente `execute_with_ledger`.

## Máquina de estados

| Estado | Significado | Recuperação |
|---|---|---|
| `prepared` | intenção persistida; execução ainda não iniciada | pode ser retomada pelo chamador |
| `executing` | marcador foi confirmado antes do adaptador | no restart vira `reconciliation_required` |
| `succeeded` | receipt confirma conclusão | terminal |
| `partial` | receipt confirma resultado parcial | terminal |
| `failed` | receipt confirma falha | terminal |
| `reconciliation_required` | não é possível provar se o efeito ocorreu | exige evidência externa |

Uma operação interrompida nunca é repetida automaticamente. O chamador deve consultar o sistema externo/adaptador e chamar `resolve_reconciliation` com um receipt e uma referência de evidência. Uma referência não é prova por si só: deve apontar para um registro verificável do sistema responsável pelo efeito.

Repetir a mesma intenção com o mesmo `operation_id` é idempotente. Reutilizar esse ID com uma intenção diferente é rejeitado. Uma operação terminal ou incerta não pode ser executada novamente com o mesmo ID.

## Durabilidade e integridade

- SQLite em modo WAL, `synchronous=FULL`, foreign keys e secure delete.
- Cada intenção e receipt tem SHA-256 armazenado e verificado na leitura.
- Eventos append-only têm hash encadeado: cada evento inclui o hash anterior e o hash do evento atual. Triggers SQLite rejeitam UPDATE e DELETE pelas APIs SQL normais; alterações administrativas fora da aplicação ainda exigem verificação de integridade e proteção do arquivo.
- `verify_integrity` executa `quick_check`, verifica hashes de intenção/receipt, coerência entre estado/timestamps/receipt e a cadeia de eventos.
- Uma trava exclusiva do sistema operacional, mantida durante a vida de `ExecutionLedger`, impede dois processos de operar ou recuperar o mesmo banco ao mesmo tempo.
- Diretório privado em modo 0700 e banco/trava em modo 0600 em Unix.
- O schema começa na versão 1; versões futuras exigem migração explícita.

A recuperação por restart só marca operações `executing` como incertas. Operações `prepared` não iniciaram o adaptador e permanecem na fila para decisão do chamador.

## Minimização de dados

O Ledger guarda IDs, tipo da operação, metadados curtos e contagens. Não armazena prompts, inputs, outputs, respostas, documentos, credenciais, tokens ou mensagens livres.

Metadados têm chaves e valores restritos, limite de 32 pares e 256 bytes por valor. Payload bruto de adaptadores nunca deve ser convertido em metadata ou receipt.

## Fronteiras e limitações

- O Ledger garante que a intenção e o marcador de início sejam duráveis antes de chamar o adaptador.
- Ele não torna uma transação SQLite atômica com um efeito externo (por exemplo, download, escrita em arquivo, chamada de API ou alteração de hardware).
- Se o processo cair depois do efeito e antes do receipt, o estado será incerto e exigirá reconciliação. Adaptadores devem usar `operation_id` como chave de idempotência externa quando o serviço suportar isso.
- O K.BA Host JSONL atual ainda não expõe um comando de execução de adaptadores. Esta entrega integra o caminho Rust `CognitiveRuntime::execute_with_ledger`; a integração com serviços/host Python e a política de reconciliação por tipo de adaptador são etapas seguintes.
- O Ledger não substitui `KbaMemoryStore`, NeuralDNA, NeuralStem ou BACKBONE.
- Não implementa Guardian, Journal geral, leases físicos, enforcement cgroup, CPU/GPU ou um ciclo adaptativo autônomo.

## Testes

`kba/tests/execution_ledger.rs` cobre:
- transições, persistência após reopen, receipt idempotente, coerência de contagens e integridade;
- conflito de IDs, rejeição de metadados sensíveis/livres e imutabilidade de eventos;
- bloqueio de um segundo proprietário do banco;
- recuperação real após crash de subprocesso, sem replay automático;
- reconciliação explícita com referência de evidência;
- integração de `execute_with_ledger` e bloqueio de execução duplicada.

O crash abrupto é intencional e fica restrito ao helper de teste; componentes de produção continuam retornando erros ao chamador e não encerram o processo.

## Critérios de saída 0.1

- CI Rust 1.75 e stable, format, Clippy e testes passam no HEAD exato.
- Recuperação após crash é demonstrada por subprocesso real.
- Repetição de operation ID não duplica execução.
- Nenhum payload conversacional/documental é persistido.
- Limites entre Ledger, memória cognitiva, NeuralDNA, NeuralStem e BACKBONE permanecem explícitos.
- A integração do host/adaptadores e validação de comportamento no Zyphon permanecem gates posteriores.
