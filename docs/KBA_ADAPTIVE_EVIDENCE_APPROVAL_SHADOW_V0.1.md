# Adaptive Evidence & Approval + Shadow Mode v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Estado:** candidata em branch; ainda não integrada à `main`.  
**Branch:** `feat/phase-5-7-governed-shadow-cycle-v0.1`.  
**Base:** `da3bee6be14eed954daf8fc0cb1149d414ae7b65` (merge da PR #10).  
**CI:** aprovada no HEAD `2450668b874a4333e8c8c47ad1284112cf807832` (Rust stable/1.75, Python, Bridge, BA Core, License Policy e Gate C safety contracts). Os fixtures paralelos do Shadow Journal usam diretórios exclusivos por processo/contador atômico. **Validação física no Zyphon:** ainda não executada.

## 1. Objetivo

Fechar a primeira ligação operacional entre a saída temporal qualificada da BA Core, o Bridge e a governança do K.BA, sem transformar um sinal consultivo em comando de execução.

Fluxo desta candidata:

`TemporalAdaptiveCycleProviderReport → Bridge / Shadow Evaluation → Guardian → Journal`

O fluxo não invoca `ComponentExecutor`, não cria Execution Ledger intent, não altera ResourceSnapshot/ResourceBudget, não escreve em cgroups e não aplica a taxa adaptativa. O evento `AdaptationAccepted` significa somente que o candidato passou pelos critérios de observação em Shadow Mode; não significa que a adaptação foi aplicada ou que houve ganho causal.

## 2. Guardian — evidência tipada e piso de risco

### Evidência

A interface `EvidenceAuthority` passa a devolver `VerifiedEvidence` ou erros tipados. O resultado autenticado inclui:
- identificador da evidência e emissor;
- sujeito, tipo de ação e destino;
- snapshot de referência;
- início e fim da janela de validade.

O Guardian compara essas claims com a proposta e com a hora atual, e distingue emissor desconhecido, assinatura inválida, escopo/snapshot divergente, ainda não válido, expirado e revogado.

**Limite:** esta entrega define o contrato e o tratamento dos resultados, mas ainda não inclui implementação criptográfica de produção, key store, rotação de chaves ou atestação de runner. Fixtures de teste não são autoridades de produção.

### Aprovação humana

A interface `HumanApprovalAuthority` valida uma aprovação contra ação, destino, snapshot, versão da política, identidade do aprovador, janela de validade e revogação. Uma aprovação ausente continua gerando `RequireHuman`; uma autoridade ausente ou uma credencial recusada falha fechada.

**Limite:** ainda não há UI/serviço operacional de aprovação nem implementação criptográfica concreta. O contrato permite uma autoridade que resolva um identificador opaco em um registro de aprovação confiável; a integridade desse registro depende da implementação injetada.

### Risco não rebaixável pelo chamador

A política contém pisos de risco por tipo de ação e por ID de componente. No caminho governado, o runtime calcula o piso a partir dos componentes que o planner realmente selecionou, combina-o com o piso do tipo de ação e com o risco declarado, e entrega o maior risco ao Guardian.

Componente sem classificação explícita recebe `Privileged` por padrão. Assim, declarar `Observational` na proposta não rebaixa um componente privilegiado ou desconhecido. Classificações inferiores exigem configuração explícita na política confiável.

## 3. Journal e resultado de execução

### Lotes atômicos do Journal

`DecisionJournal::append_batch` valida todos os eventos antes de abrir a transação e persiste o lote em uma única transação SQLite. Se a validação ou a inserção de qualquer evento falhar, nenhum prefixo do lote permanece gravado.

A decisão de governança e sua proposta são registradas no mesmo lote. A transação é atômica dentro do Journal; não é uma transação distribuída com o Execution Ledger.

### Preservação do resultado após falha de auditoria

Falhas ao registrar `LeaseReleased` passam a ser transportadas como avisos do relatório. Se o Journal falhar depois de um receipt de execução confirmado no Ledger, o erro contém o `ExecutionReport` e a falha de auditoria, em vez de descartar silenciosamente o resultado.

**Limite:** Journal e Execution Ledger continuam sendo domínios transacionais separados. Uma queda entre a gravação da decisão e a intenção no Ledger ainda pode deixar uma decisão sem operação correspondente. Reconciliação cross-domain após restart permanece pendente.

## 4. Shadow Mode ligado à BA Core

A função `record_shadow_adaptive_cycle` consome um `TemporalAdaptiveCycleProviderReport` efetivamente produzido pela BA Core.

O candidato só é aceito para comparação em Shadow Mode quando:
- as seis evidências de admissão estão presentes exatamente uma vez, com provider/escopo/device esperados e ambas as dimensões Fresh + sequência qualificada: CPU utilization, RAM used, RAM capacity, cgroup memory.current, cgroup memory.max e cgroup memory.high;
- telemetria complementar (por exemplo swap, PSI, RSS e storage) permanece registrada, mas não bloqueia o candidato apenas por não possuir política própria de frescor;
- o identificador do cgroup corresponde ao esperado pelo coordenador;
- o número de providers não excede os relatórios disponíveis, cobre todos os providers presentes nas observações, e contadores de observações/sequências correspondem ao vetor de evidências;
- a taxa de adaptação no relatório corresponde exatamente à taxa efetiva do ciclo;
- os três elementos do orçamento cgroup (uso atual, limite hard e threshold soft) estão Fresh e sequenciados;
- o Self-Model atende aos requisitos de CPU e RAM definidos pela política do ciclo;
- o estado efetivo de recursos é Available ou Pressure;
- a taxa adaptativa efetiva é finita, limitada a [0, 1] e maior que zero;
- a avaliação do Guardian permite o tipo observacional específico do shadow evaluation.

O lote do Journal contém proposta, decisão, avaliação e resultado Accepted/Rejected. A classificação de evidência obrigatória é restrita às seis entradas de admissão; métricas complementares continuam no relatório e nas contagens, mas não são promovidas a Fresh nem usadas como pré-condição. Metadados incluem identidade cgroup, estado temporal, headrooms, contagens de observações/regiões, taxa em basis points e motivo da decisão. Não são armazenados prompts nem payloads.

Os testes de integração usam observações sintéticas e relógios determinísticos; cada teste possui diretório SQLite exclusivo criado atomicamente, evitando concorrência de lock entre testes paralelos. Eles validam contratos de software, não qualidade de sensores reais nem benefício de uma adaptação.

## 5. Probe Linux integrado ao Journal

O exemplo executável `ba-kba-bridge/examples/temporal_shadow_cycle_probe.rs` fecha a entrada de dados real:
1. coleta procfs CPU/RAM e cgroup-v2 da memória do processo via providers Linux read-only;
2. constrói a composição temporal com relógios BOOTTIME/MONOTONIC e políticas fornecidas explicitamente;
3. executa um `TemporalAdaptiveCycleProviderReport` real;
4. envia o relatório ao `record_shadow_adaptive_cycle` do Bridge;
5. persiste somente proposta/decisão/avaliação/resultado no Journal e verifica a hash-chain.

Invocação (18 argumentos de política obrigatórios, mais o diretório privado do Journal):

```bash
cargo run --manifest-path ba-kba-bridge/Cargo.toml --release --example temporal_shadow_cycle_probe -- \
  <freshness-ms> <cpu-reserve> <max-evolution-cpu> <ram-reserve-bytes> \
  <max-evolution-ram-bytes> <minimum-confidence> <minimum-cpu-headroom> \
  <minimum-ram-headroom-bytes> <cgroup-hard-threshold-bytes> \
  <cgroup-soft-threshold-bytes> <pressure-scale-bps> \
  <enter-pressure-samples> <enter-scarcity-samples> <exit-pressure-samples> \
  <exit-scarcity-samples> <max-hysteresis-gap-ms> <max-step-ms> \
  <cpu-sample-interval-ms> <private-journal-directory>
```

O diretório final é criado como `0700` quando não existe; se já existe, deve ser um diretório real, não symlink, e já ter modo `0700`. O diretório pai precisa existir. O banco `temporal-shadow.sqlite3` e seu lock ficam dentro dele.

O probe não cria intenção no Execution Ledger, não adquire lease, não chama `ComponentExecutor`, não aplica a adaptação in-memory no sistema operacional e não escreve em cgroups/sysfs/firmware. A única persistência é a trilha append-only de Shadow. Os thresholds não são preenchidos automaticamente: todos os 18 valores devem ser definidos pelo operador com base no ambiente que será observado.

## 6. Critérios de validação

A CI do HEAD `2450668b874a4333e8c8c47ad1284112cf807832` passou:
- K.BA Rust stable e Rust 1.75: formatação, Clippy com `-D warnings` e testes;
- cliente Python/cognitive memory e persistência;
- Bridge: formatação, Clippy e testes, incluindo compilação do probe Linux;
- BA Core: formatação, Clippy e 282 testes;
- scripts de Gate C e suíte unificada: sintaxe validada;
- contratos de segurança Gate C;
- License Policy GPL-3.0-only.

A CI valida contratos e compilação de software. Ela não equivale a execução física no Zyphon, nem prova qualidade dos sensores em produção ou benefício causal de adaptação.

## 7. Limites e próximos gates

- Não há implementação concreta de assinatura, identidade criptográfica, key store ou revogação distribuída.
- Não há UI/serviço operacional de aprovação humana.
- A transação do Journal não é atômica com a do Execution Ledger.
- Os eventos LeaseRenewed, LeaseExpired e LeaseCancelled ainda não são emitidos em todos os caminhos do lifecycle.
- Leases continuam process-local; recuperação persistente após restart ainda não existe.
- Nenhuma execução é retomada automaticamente.
- Shadow Mode não aplica mudanças e não prova melhoria causal; não substitui baseline/controle experimental.
- Não houve validação física no Zyphon; nenhum enforcement de SO/hardware foi alterado.

Depois da CI e revisão do diff, o próximo gate é caracterizar séries repetidas de Shadow Mode, comparar baseline e variação com um verificador independente e definir um experimento reversível com rollback. Somente após esse gate deve ser discutida a promoção de qualquer ação para execução real.

NeuralDNA, NeuralStem e BACKBONE permanecem pilares independentes e não são substituídos por Guardian, Journal, Execution Ledger ou este ciclo Shadow.
