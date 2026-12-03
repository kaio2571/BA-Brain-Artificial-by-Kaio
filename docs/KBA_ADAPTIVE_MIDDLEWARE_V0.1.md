# K.BA Adaptive Middleware v0.1 — Guardian, Journal e Lease Lifecycle

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Estado:** integrada à `main` pela PR #10.  
**HEAD auditado antes do merge:** `868b94e96308496ccbb24aa7b425ecaca79367ba`.  
**Merge commit:** `da3bee6be14eed954daf8fc0cb1149d414ae7b65`.  
**Objetivo:** formar a primeira fronteira governada entre decisões do K.BA e o substrato adaptativo BA Core, sem confundir observação de hardware, reserva lógica e enforcement físico.

**CI:** PR #10 no HEAD `868b94e96308496ccbb24aa7b425ecaca79367ba` passou em K.BA Rust 1.75/stable, cliente Python, Bridge Rust 1.75 e License Policy. A evidência comprova somente os jobs de software executados; validação física no Zyphon não foi realizada e não é aplicável a esta alteração.

## 1. Posição na arquitetura software+hardware

Fluxo integrado nesta geração:

`BA Core / observações qualificadas → Bridge / ResourceSnapshot + ResourceBudget → K.BA Planner → Guardian → Lease Lifecycle → ComponentExecutor → Journal + Execution Ledger → avaliação externa`

O BA Core continua responsável por observar e qualificar o ambiente. O Bridge transporta um retrato tipado e um orçamento lógico. O K.BA planeja e coordena a execução. O Guardian avalia a autoridade da ação. Leases controlam admissão lógica. O Journal registra decisões e transições de governança; o Execution Ledger continua registrando intenção e resultado de execução.

**Esta versão não coleta sensores, não altera o snapshot recebido, não escreve em cgroups/kernel/sysfs/firmware, não configura CPU/GPU e não aplica quotas físicas.** O runtime consome o ResourceSnapshot/ResourceBudget já instalado pelo chamador. O Gate C permanece uma prova física delimitada ao cenário e SHA documentados anteriormente.

## 2. Guardian v0.1

### Contratos
- `ActionProposal`: action_id, action_kind, target_id, risco, vetor de recursos, duração e estado/referências de evidência.
- `GuardianPolicy`: id/versão, risco máximo automático, limiar de aprovação humana, orçamento máximo, duração máxima, allowlist/denylist e pisos de risco por tipo de ação.
- `GuardianDecision`: `Permit`, `Deny` ou `RequireHuman`, com reason e identidade/versão da política.

### Política conservadora inicial
- Ação observacional não exige evidência de mutação e pode ser avaliada sem EvidenceAuthority.
- Ação reversível só pode ser permitida automaticamente com evidência Fresh, referências não vazias de verificador/snapshot e uma `EvidenceAuthority` confiável instalada e que valide a proposta.
- `Guardian::new` não instala autoridade de evidência; por padrão, mutações falham fechadas com `EvidenceAuthorityUnavailable`.
- `Guardian::with_evidence_authority` injeta uma implementação confiável do contrato `EvidenceAuthority`. Essa implementação deve autenticar emissor, assinatura/atestado, ação-alvo, snapshot, escopo e validade; não pode confiar em campos produzidos pelo modelo ou caller.
- Ação privilegiada exige aprovação humana; ação irreversível é negada nesta versão.
- Action kind negado prevalece; allowlist configurada exclui tipos não listados.
- Excesso de recurso ou duração é negado.

Guardian é uma função determinística de política e **não executa** a ação. Esta PR introduz o contrato de injeção de autoridade, mas não implementa ainda um verificador criptográfico de produção nem sua gestão de chaves. Os testes usam uma autoridade fixture local, apenas para demonstrar a fronteira. A aprovação humana ainda não é um fluxo de interface nem uma permissão automática: `RequireHuman` termina a tentativa governada sem invocar o adaptador.

## 3. Decision Journal v0.1

O Journal é um domínio de eventos de governança distinto do Execution Ledger:
- Journal: proposta, decisão, aprovação humana necessária, concessão/liberação de lease e observação/avaliação de adaptação.
- Execution Ledger: intenção de execução, início, receipt, estado terminal e fila de reconciliação.

Para não duplicar o arquivo de estado ou criar uma segunda autoridade de lock, o Journal usa a conexão SQLite, o diretório privado e o lock exclusivo já mantidos pelo Execution Ledger. A migração de schema v1 para v2 cria uma tabela própria `decision_journal_events`, com sequence e hash-chain independentes. Triggers bloqueiam UPDATE/DELETE. Leituras têm paginação limitada; `verify_integrity` valida ambas as trilhas.

O Journal armazena metadados e referências curtas, não prompts, documentos, entradas de usuário ou payloads de adaptadores. Correções devem gerar novos eventos, não reescrever os existentes.

Compartilhar arquivo/lock não funde os domínios semânticos: cada trilha tem tabela, sequência, serialização e cadeia de hashes próprias.

## 4. Lease Lifecycle v0.1

### API inicial
- `acquire`: preserva a API RAII sem TTL para compatibilidade.
- `acquire_with_ttl`: cria uma reserva com prazo finito.
- `renew`: estende lease finita ainda válida.
- `cancel`: sinaliza cancelamento cooperativo.
- `is_active` / `id`: consulta estado/identidade.
- `Drop`: libera a reserva quando o proprietário encerra o handle.

### Semântica de expiração
O deadline da lease é incorporado ao `ExecutionControl` específico entregue ao adapter. Adaptadores cooperativos detectam o vencimento ao chamar `check()`, mesmo sem acesso simultâneo ao manager. Cancelamento do chamador continua propagado ao controle da lease. A renovação atualiza tanto o TTL gerenciado quanto o deadline compartilhado do controle.

A transição observável do manager continua lazy: o próximo acesso identifica e marca a lease expirada. A reserva permanece contabilizada até que o owner descarte o handle. Isso é deliberado: liberar capacidade enquanto um adapter não cooperativo ainda pode executar permitiria sobrealocação lógica. Um adapter não cooperativo não pode ser interrompido por esta API e continua ocupando a reserva até liberar o handle.

Não há thread de expiração, leases persistentes, restauração automática após restart ou enforcement físico. Após restart, nenhuma execução é retomada; o Execution Ledger continua sendo a fonte para identificar operações interrompidas e exigir reconciliação autoritativa.

## 5. Integração governada do runtime

`CognitiveRuntime::execute_governed_with_ledger` é o primeiro caminho vertical:
1. Verifica correspondência entre action_id/request_id, tipo de ação e destino K.BA.
2. Planeja a tarefa e confirma que o custo planejado cabe no envelope da proposta.
3. Registra `ActionProposed` no Journal.
4. Avalia Guardian e registra `ActionPermitted`, `ActionDenied` ou `HumanApprovalRequired`.
5. Nega ou exige intervenção humana sem chamar o adaptador.
6. Em caso de permissão, persiste a intenção no Execution Ledger antes da execução.
7. Obtém lease com TTL e registra `LeaseGranted`; chama o adapter; libera o handle e registra `LeaseReleased`.
8. Persiste receipt no Ledger e registra `ExecutionObserved`.

Se a gravação do Journal falhar durante a execução, o caminho governado falha conservadoramente. Se o evento de liberação ou o receipt não puder ser confirmado após possível efeito externo, a operação não deve ser repetida automaticamente; a recuperação continua exigindo reconciliação autoritativa.

O caminho legado `execute_with_ledger` permanece disponível para chamadores internos confiáveis que já possuem a própria fronteira de autorização. Novas integrações de ações com efeitos devem preferir o caminho governado.

## 6. Segurança, autoridade e dados

- ResourceBudget e ExecutionLeaseManager continuam sendo controles lógicos; não equivalem a quota ou enforcement do kernel.
- EvidenceFreshness e refs no Guardian não autenticam, isoladamente, o emissor; a integração deverá aceitar somente recibos de uma autoridade independente.
- O Host JSONL continua read-only para consultas do Ledger. Esta PR não expõe execução de adaptadores, aprovação humana ou mutações de reconciliação pelo Host.
- O Ledger nunca faz replay de operações incertas. Journal também não concede autoridade.
- Não persistir prompt, texto livre de usuário ou output de modelo nas trilhas.
- Alteração estrutural, firmware, hardware ou sistema operacional segue fora deste escopo e exige gates específicos.

## 7. Testes e critérios de saída

A suíte adicionada cobre:
- Guardian permit/deny/require-human, evidência inválida, limites e allow/deny rules;
- execução governada negada sem invocação do adapter;
- execução permitida com Ledger, Journal e eventos de lease;
- paginação, persistência e imutabilidade do Journal;
- migração do banco v1 para v2 preservando linhas do Ledger;
- TTL, renovação, cancelamento cooperativo e reserva mantida até Drop após expiração.

A aceitação requer rustfmt, Clippy `-D warnings`, testes completos em Rust 1.75 e stable, bridge checks e license policy no mesmo HEAD. CI verde comprova os jobs executados, não validação física do host. Zyphon physical validation: **NOT RUN / não aplicável** porque esta geração não altera enforcement.

## 8. Próximas dependências

1. Integrar uma autoridade de evidência concreta que valide identidade/assinatura do verificador, snapshot, escopo, validade e revogação.
2. Definir fluxo operacional de aprovação humana, com identidade, validade, escopo e revogação; jamais converter aprovação ausente em Permit.
3. Evoluir recuperação/reconciliação de leases com política de restart e ligação segura ao Journal/Execution Ledger; nenhuma retomada automática de trabalho incerto.
4. Conectar a saída do `TemporalAdaptiveCycle` do BA Core à proposta governada, preservando epoch, freshness e proveniência ponta a ponta. Esta é a próxima candidata de desenvolvimento.
5. Executar primeiro em Shadow Mode, depois em cenário reversível e limitado, com verificador independente, baseline e rollback.
6. Somente após evidência de benefício, expandir para gestão por classe de recursos e providers de CPU/GPU/storage; enforcement exige executor próprio, política explícita e validação física por plataforma.

NeuralDNA, NeuralStem e BACKBONE permanecem linhas de desenvolvimento independentes e não são substituídos por Guardian, Journal, Execution Ledger ou memória cognitiva.