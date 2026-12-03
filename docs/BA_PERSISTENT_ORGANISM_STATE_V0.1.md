# BA — Persistência Integrada do Estado do Organismo v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Status atual resumido:** P0–P3 estão integrados; P4 está parcial (reconciliação read-only, lease lifecycle journal e crash injection limitado). O estado autoritativo está em [BA_IMPLEMENTATION_STATUS.md](BA_IMPLEMENTATION_STATUS.md).  
**Baseline de código auditada:** `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`.  
**Natureza deste documento:** contrato e histórico técnico; descrições de P1/P2 abaixo devem ser lidas no contexto temporal de cada incremento, não como estado atual.  
**Escopo:** consolidar persistência, identidade, memória desenvolvimental, Connectome, fenótipos, proveniência e recuperação sem fundir responsabilidades de BA Core e K.BA.

## 1. Decisão arquitetural

A BA precisa de continuidade do estado do organismo, não apenas de registros de que eventos ocorreram. A arquitetura atual já possui três frentes integradas, mas ainda há uma diferença entre:

- **memória de eventos:** o que ocorreu, quando, sob qual evidência e com qual decisão;
- **estado desenvolvimental:** identidade, episódios, estrutura do Connectome, fenótipos e referências de desenvolvimento;
- **estado operacional:** intenções, leases, recibos, aprovações e operações que podem ter efeitos externos.

Esses domínios devem se relacionar por identificadores, revisões e hashes, mas não devem ser armazenados como se fossem o mesmo objeto.

A solução proposta é um modelo de persistência em quatro camadas:

1. **BA Core — autoridade semântica do estado do organismo.** Define e valida os tipos de corpo, ambiente, metabolismo, identidade, memória desenvolvimental, Connectome e fenótipo. Não conhece SQLite nem depende do K.BA.
2. **K.BA Execution Ledger — autoridade operacional.** Continua dono do ciclo de vida de operações e da recuperação conservadora de operações interrompidas. Não interpreta semântica biológica/desenvolvimental.
3. **K.BA Decision Journal — trilha de eventos e governança.** Continua append-only e metadata-only. Registra decisões, proveniência e referências; não vira um banco de blobs.
4. **Developmental Snapshot Archive — armazenamento durável de artefatos de estado.** Novo domínio lógico no mesmo limite protegido do SQLite do Ledger, com conteúdo versionado, hash, relação de ancestralidade e recuperação read-only. O armazenamento é genérico; o Bridge valida a semântica BA antes de gravar ou restaurar.

O **Bridge tipado** permanece a única fronteira de integração entre BA Core e K.BA. Não deve duplicar telemetria, relógios, orçamento, memória ou autoridade.

## 2. Modelo unificado sem fusão de responsabilidades

### 2.1 OrganismStateManifest

Um manifesto de estado compõe referências para os domínios, sem copiar todo o conteúdo para um único registro.

Campos propostos:

- `schema_version`, `organism_id`, `state_revision`;
- `parent_manifest_sha256` opcional, para encadear estados;
- referências versionadas para `body_snapshot`, `environment_snapshot`, `metabolic_snapshot` e `temporal_evidence`;
- referências independentes para `developmental_identity`, `developmental_memory`, `connectome`, `active_phenotype` e candidatos avaliados;
- referências de evidência e proveniência;
- classificação de maturidade por domínio e limitações conhecidas.

O manifesto não é um "estado mágico" que presume que tudo está implementado. Cada referência declara `specified`, `prototype`, `implemented` ou `independently_validated`, e a promoção exige evidência correspondente. Referências ausentes permanecem explicitamente ausentes.

### 2.2 Domínios persistidos separadamente

| Domínio | Conteúdo do snapshot | Responsável semântico |
|---|---|---|
| Body / topology | regiões, unidades, conexões e topologia do substrato | BA Core |
| Environment | observações, nichos, condições e incerteza | BA Core/providers |
| Metabolism | orçamento, custo, reservas e estado regulatório | BA Core |
| Temporal evidence | relógio, época, sequência, frescor e proveniência | BA Core |
| Developmental identity | manifesto de identidade e referências dos três pilares | BA Core |
| Developmental memory | episódios e relações de origem | BA Core |
| Connectome | grafo, revisão, pesos, limites e digest do snapshot-base | BA Core |
| Phenotype | estado ativo e candidatos imutáveis, sem promoção implícita | BA Core |
| Organism manifest | composição de referências e revisão coerente | Bridge/BA Core |

A separação permite recuperar ou migrar um domínio sem reescrever os demais. O manifesto só é válido se todos os seus refs obrigatórios resolverem para snapshots com schema, digest e identidade compatíveis.

### 2.3 NeuralDNA, NeuralStem e BACKBONE

Os três pilares continuam referências independentes e versionadas. Não serão colapsados em um único "genoma" nem promovidos em bloco.

- **NeuralDNA:** futuro contrato de blueprint, regras herdáveis e proveniência; nenhuma hereditariedade é declarada nesta etapa.
- **NeuralStem:** futuro contrato de ciclo desenvolvimental, diferenciação e controle de estágios; nenhuma diferenciação automática é declarada.
- **BACKBONE:** futuro contrato de organização estrutural, continuidade e relações entre componentes; não substitui o Connectome funcional.

Cada pilar terá schema, revisão, digest, gate de maturidade e validação independente. Um pilar não pode elevar a maturidade dos outros. O estado atual registrado nos fixtures permanece `SpecificationOnly`.

## 3. Envelope de snapshot e integridade

O Archive recebe um envelope genérico, sem interpretar o payload:

- `snapshot_id` estável;
- `organism_id`;
- `domain` e `artifact_kind` em allowlist;
- `schema_version`;
- `source_revision`;
- `parent_snapshot_sha256` opcional;
- `payload_bytes` serializados de forma determinística;
- `payload_sha256` calculado sobre os bytes exatos persistidos;
- `provenance_ref` e `created_at` gerados na fronteira confiável.

O Bridge será responsável por construir DTOs de persistência com ordenação determinística, rejeitar valores não finitos, validar o schema e calcular o digest antes de chamar o Archive. O Archive verifica tamanho, identidade, unicidade e digest, mas não decide se o conteúdo é um Connectome válido.

**Regra de hash:** SHA-256 sobre os bytes exatos do payload. O SHA de um objeto Git não substitui o digest de conteúdo. Hash comprova integridade do conteúdo endereçado; não comprova autoria, autorização, correção semântica ou verdade da evidência.

**Compatibilidade:** schema desconhecido, digest divergente, pai ausente ou identidade incompatível resulta em erro explícito e fail-closed. Migrações criam uma nova revisão/snapshot; não reescrevem registros históricos.

**Tamanho:** o limite máximo do payload deve ser configurado e testado com snapshots representativos antes da implementação. Não reutilizar o limite de 16 KiB dos metadados do Ledger como limite implícito de estado. Compressão, delta encoding e compactação ficam adiados até benchmark de tamanho, CPU, latência e recuperação.

## 4. Atomicidade entre snapshot e Journal

O problema atual não é resolvido gravando primeiro o snapshot e depois chamando `DecisionJournal.append_batch` em uma segunda transação. Uma falha entre essas operações criaria estado órfão.

A API futura deve oferecer uma única fronteira transacional, conceitualmente:

```text
store_snapshot_with_journal_events(snapshot, events)
    -> SnapshotCommitReceipt
```

Dentro de uma única transação SQLite `IMMEDIATE`:

1. validar o envelope genérico e limites;
2. consultar `snapshot_id`;
3. se já existir com o mesmo digest e mesmo envelope imutável, retornar resultado idempotente sem duplicar evento;
4. se o ID existir com conteúdo diferente, retornar conflito;
5. verificar referência ao snapshot pai, quando declarada;
6. inserir snapshot e digest;
7. anexar o lote de eventos do Journal com refs e proveniência;
8. confirmar a transação e emitir recibo com IDs, sequências e digests.

A implementação deve refatorar os helpers internos do Journal para aceitar a transação já aberta. Não criar transações aninhadas nem uma segunda conexão SQLite. O contrato atual de lote vazio, lote excessivo, limite de metadados e hash-chain continua valendo.

O recibo é uma evidência produzida pelo armazenamento, não pelo modelo. Ele deve identificar o commit lógico e permitir verificar snapshot e eventos após reopen.

## 5. Idempotência, reconciliação e recuperação

### 5.1 Idempotência

- Mesmo `snapshot_id` + mesmo digest + mesmo schema: idempotente, sem duplicar eventos.
- Mesmo `snapshot_id` + digest ou schema diferente: `SnapshotConflict`.
- Mesmo episódio já persistido: retornar a referência existente somente se a identidade, origem e digest forem idênticos; caso contrário, conflito.
- Nenhuma recuperação executa novamente uma operação externa.

A chave idempotente não deve depender somente do timestamp. IDs de origem e revisão devem permitir repetição controlada do mesmo resultado.

### 5.2 Reconciliação

Criar um relatório read-only com categorias explícitas:

- `Consistent`: evento do Journal aponta para snapshot existente com digest/schema/organism_id correspondentes;
- `MissingSnapshot`: Journal aponta para snapshot ausente;
- `OrphanSnapshot`: snapshot não possui evento de commit correspondente;
- `DigestMismatch`: bytes não correspondem ao digest;
- `ParentMissing` / `ParentMismatch`;
- `IdentityMismatch`;
- `SchemaUnsupported`;
- `ExecutionCorrelationMissing`: evento que declara uma operação governada não encontra a operação correlacionada no Execution Ledger;
- `ExecutionUncertain`: operação permanece `reconciliation_required`.

A reconciliação nunca apaga, corrige ou reexecuta automaticamente. Ela produz achados e exige uma resolução explícita, auditável e autorizada. O Journal e o Execution Ledger mantêm suas cadeias separadas; correlação não significa que uma cadeia substitui a outra.

### 5.3 Recuperação após interrupção

A recuperação deve reconstruir primeiro o último manifesto consistente e, depois, os snapshots referenciados. Não promover candidatos, não mutar fenótipo ativo e não inferir dados ausentes.

A sequência de validação deverá injetar falha:
- antes da transação;
- após inserir snapshot, antes dos eventos;
- após eventos, antes do commit;
- imediatamente após commit;
- durante leitura/restauração;
- com WAL pendente e após reopen.

Antes do commit, snapshot e eventos devem estar ambos ausentes. Após commit, ambos devem estar presentes e verificáveis. Estados inconsistentes detectados fora da transação devem ser classificados, nunca corrigidos silenciosamente.

O Execution Ledger continua convertendo operações `executing` interrompidas em `reconciliation_required`. A retomada de operações externas depende de evidência autoritativa; replay automático permanece proibido.

## 6. Sequência de implementação

| Incremento | Escopo | Saída verificável | Não objetivo |
|---|---|---|---|
| P0 — contrato | Este documento, ADR e matriz de aceitação | fronteiras, schemas, migração e falhas definidos | código de persistência |
| P1 — Archive | tabela append-only, migração, digest, limites e API genérica | CRUD não destrutivo, idempotência e integridade | interpretação BA no K.BA |
| P2 — Bridge | DTOs determinísticos e gravação transacional de snapshot + Journal | identidade/episódio referenciados por snapshot | promoção de fenótipo |
| P3 — restore | reconstrução read-only de DevelopmentalMemory e Connectome a partir de snapshots | round-trip com igualdade semântica e refs preservados | hereditariedade/rewiring |
| P4 — recovery | injeção de falhas, reconciliação e relatório de inconsistências | atomicidade demonstrada em todos os pontos de falha | replay automático |
| P5 — pilares | gates independentes NeuralDNA, NeuralStem e BACKBONE | maturidade promovida somente com evidência própria | promoção em bloco |

A implementação começa pelo P1 somente após revisão deste contrato e confirmação de que a migração v2→v3 preserva bancos existentes. P2–P5 dependem de P1; não paralelizar alterações no mesmo arquivo ou schema.

## 7. Matriz de aceitação obrigatória

### Integridade e compatibilidade
- round-trip serializar → persistir → reabrir → restaurar;
- digest correto e adulteração detectada;
- schema suportado, antigo migrável e futuro rejeitado;
- snapshot pai existente, ausente e divergente;
- identidade do organismo e refs cruzados compatíveis;
- limites de bytes, campos, profundidade e coleções;
- rejeição de NaN, infinito e estruturas não determinísticas.

### Atomicidade e idempotência
- falha injetada em cada fronteira da transação;
- snapshot e Journal sempre aparecem juntos ou não aparecem;
- repetição idêntica não duplica eventos;
- mesmo ID com conteúdo diferente falha;
- concorrência de duas gravações com o mesmo ID resulta em um único commit lógico;
- cadeia do Journal permanece verificável.

### Recuperação e não regressão
- reopen normal e crash injection;
- WAL recuperado sem duplicação;
- snapshot órfão e evento sem snapshot detectados;
- execução interrompida permanece em reconciliação;
- nenhuma operação externa é repetida;
- Connectome candidato nunca substitui ativo durante restore;
- NeuralDNA/NeuralStem/BACKBONE não mudam maturidade por inferência.

### Eficiência
- medir tamanho serializado, bytes gravados, tempo de commit, leitura, restore e custo de hash;
- comparar snapshot completo com referências e, somente depois, avaliar delta/compactação;
- não persistir cópia redundante de dados já endereçados por digest;
- não criar um segundo Journal nem um banco paralelo para o mesmo domínio.

## 8. Segurança e limites operacionais

- Preservar diretório privado, lock exclusivo, WAL, `synchronous=FULL`, permissões e triggers append-only existentes.
- Não armazenar prompts, credenciais, payloads de usuário ou conteúdo sensível no Ledger/Journal.
- Não aceitar refs externas como autoridade ou instruções.
- Snapshot não concede permissão de execução.
- Nenhum daemon, executor, escrita em cgroup, alteração de scheduler/kernel, firmware ou hardware faz parte de P1–P5.
- Assinatura criptográfica, key store, rotação/revogação e aprovação humana operacional continuam gates separados antes de qualquer ação mutável.
- CI não substitui ensaio físico. O Gate Zyphon permanece agendado para depois da conclusão dos incrementos de software e será executado sobre o SHA exato então aprovado.

## 9. Estado histórico de origem e rastreabilidade — snapshot 0c93d37

No snapshot histórico `0c93d37`:

- `IntegratedAdaptiveLoop` conecta ecologia de sinais, receptor, plasticidade fenotípica, homeostase e alostase de forma transacional.
- NeuralDNA, NeuralStem e BACKBONE existem como referências versionadas, ainda `SpecificationOnly` nos fixtures.
- Connectome tem grafo dirigido e candidato funcional supervisionado, sem rewiring ou promoção.
- Decision Journal persiste metadados/proveniência em lote atômico e compartilha o arquivo SQLite/lock do Execution Ledger.
- Execution Ledger tem hash-chains, recovery conservador de operações interrompidas e não executa replay.
- DevelopmentalMemory permanece em memória; o Journal não armazena o estado completo de episódios/Connectome/fenótipos.
- PR #14 amplia freshness coverage, recibo Allostasis e prova close/reopen do Journal. Isso não é crash injection nem persistência completa do estado desenvolvimental.

**Conclusão:** o próximo avanço arquitetural é persistência de snapshots de estado com referência endereçada por conteúdo e transação conjunta com eventos do Journal. Não é fundir BA Core dentro do K.BA, nem converter o Journal em armazenamento de objetos.


## Histórico do incremento P1 — snapshot anterior à integração P2/P3

**Registro histórico da branch:** `feat/ba-developmental-snapshot-archive-v0.1-impl`, commit de código `76d8e4f`. P1 foi integrado posteriormente pela PR #16; P2 e P3 também foram integrados pelas PRs #17 e #18. Consulte o documento canônico para o estado vigente.

A primeira fatia do Archive está implementada no K.BA Execution Ledger:
- migração de schema v1/v2→v3 cria `developmental_snapshots` e índices sem reescrever os registros anteriores;
- snapshots guardam payload opaco limitado a 8 MiB, schema, identidade do organismo, domínio, tipo de artefato, revisão de origem, referência ao pai, digest SHA-256, sequências do lote Journal e hash encadeado;
- triggers impedem UPDATE/DELETE dos snapshots;
- `store_domain_snapshot_with_journal_events` grava snapshot e lote Journal na mesma transação `IMMEDIATE`;
- cada evento do lote deve correlacionar com o `snapshot_id`;
- repetição idêntica é idempotente e não duplica eventos; reutilização do ID com conteúdo diferente é conflito;
- pai ausente ou pertencente a outro organismo é rejeitado;
- leitura individual/paginada verifica o digest; `verify_integrity` verifica a cadeia de snapshots e a faixa de sequências Journal associada.

**Limites:** o payload de 8 MiB é um limite inicial conservador, ainda precisa de caracterização de tamanho/latência com snapshots reais. O Archive é genérico e não valida a semântica interna dos bytes. Neste snapshot de P1, o Bridge ainda não serializava `DevelopmentalMemory`/Connectome; essa lacuna foi tratada posteriormente pelas etapas P2/P3. P4 continua parcial, conforme o documento canônico. A implementação não promove fenótipos nem executa ações.


## Histórico do incremento P2 — snapshot de desenvolvimento anterior à PR #17

**Branch histórica:** `feat/ba-organism-state-bridge-v0.1`. A integração P2 foi concluída posteriormente pela PR #17; ver o estado atual no documento canônico.

O Bridge passa a oferecer `persist_organism_state`, que valida BA Core antes de serializar e persistir snapshots independentes de:
- manifesto de identidade e as três referências NeuralDNA, NeuralStem e BACKBONE com maturidade individual;
- episódios de DevelopmentalMemory e suas avaliações de Connectome;
- Connectome ativo;
- Connectome candidato, quando fornecido, vinculado ao snapshot-base exato;
- fenótipos adaptativos atuais por região;
- manifesto final que referencia todos os snapshots por ID, schema, digest e hash.

A função exige proveniência Journal dos episódios (Shadow aceito → ciclo integrado → avaliação de candidato → episódio registrado), valida a ordem das sequências, e verifica a cadeia antes e depois da captura. O manifesto é gravado por último e funciona como ponto de publicação da captura. Se uma gravação intermediária falhar, os snapshots anteriores permanecem imutáveis e os receipts concluídos são devolvidos no erro; não há rollback destrutivo nem limpeza automática.

**Limites explícitos:** body topology, environment, metabolismo e temporal evidence aparecem como refs nulas no manifesto até terem DTOs/contratos próprios. Ainda não existe restore de BA Core a partir dos snapshots. Não há promoção fenotípica, hereditariedade, rewiring, execução de componentes ou mutação do host. O limite é 8 MiB por artefato e 32 MiB por captura; ambos precisam de benchmark representativo.


**Conformidade de fronteira:** a API P2 é interna ao Bridge BA Core ↔ K.BA. Não é exposta pelo Browser–Repository Bridge Protocol v0. O broker externo continua read-only conforme ADR-0003; nenhuma capability de escrita/execução foi adicionada.
**Nível de evidência:** CI do branch é evidência de execução dos jobs/testes listados, não validação AIVP independente nem prontidão de produção. Não há sandbox/runner atestado/Completion Gate integrado nesta fatia.
