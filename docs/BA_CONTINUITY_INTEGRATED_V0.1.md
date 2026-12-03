# BA — Continuidade Integrada v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Data:** 2026-12-03  
**Baseline de código:** `main` em `6bdba28662e108f3e6b72871a09951681b1acae0` (após integração das PRs #18, #19 e #20).  
**Objetivo:** fechar a continuidade desenvolvimental entre estado persistido, restauração semântica, histórico ambiental e reconciliação operacional.

## 1. Entregas integradas

| Incremento | Merge | Capacidade disponibilizada | Limite preservado |
|---|---|---|---|
| P1 — Archive | PR #16 | Snapshots append-only, digest SHA-256, hash-chain, paginação e vínculo transacional com Journal | K.BA armazena bytes opacos; sem interpretação semântica |
| P2 — Persistência tipada | PR #17 | Identity, DevelopmentalMemory, Connectome ativo/candidato, fenótipos e manifesto final | Ambiente, metabolismo, topologia corporal e temporal evidence permanecem ausentes no schema v1 |
| P3 — Restore read-only | PR #18 | Restauração tipada, validação de referências, schema, identidade, sequência, digest e proveniência Journal | Não ativa estado, não promove fenótipo e não faz replay |
| Séries ambientais | PR #19 | Histórico temporal bounded por provider/metric/scope/device/clock epoch e tendência descritiva | Não coleta sensores, não combina relógios e não aciona controladores |
| Reconciliação e leases | PR #20 | Reconciliação Archive/Journal read-only e registro durável de transições de lease | ExecutionLeaseManager continua process-local; reservas e handles não são reconstruídos |

### P3 — Fidelidade da restauração

O Bridge reconstrói a identidade, a memória episódica, o Connectome ativo/candidato e os fenótipos a partir de snapshots versionados. A validação do candidato usa seu Connectome-base exato. A proveniência dos episódios é verificada contra a sequência do Journal.

A serialização JSON do Bridge habilita `serde_json/float_roundtrip`; os testes exigem igualdade binária dos valores `f64` restaurados. A API é read-only e mantém a separação BA Core ↔ K.BA.

O probe P2/P3 usa o mesmo Journal e o mesmo Shadow ID: persistência → close → reopen → restore. Isso demonstra recuperação após reabertura controlada do SQLite, **não** recuperação após kill -9, crash do processo, queda de energia ou corrupção no meio de transação.

### PR #19 — séries ambientais

As amostras são aceitas somente quando a evidência é Fresh, a sequência é Qualified, o valor é finito e seu estado é Measured/Estimated. Cada stream tem capacidade limitada; tendência exige duas amostras no mesmo domínio de relógio e elapsed positivo. Tendência é evidência, não comando de adaptação.

### PR #20 — reconciliação e leases

A reconciliação é read-only e não classifica como Consistent quando a integridade global ou a leitura não foi comprovada. O LeaseLifecycleJournal registra grant/renew/release/cancel/expire e, após restart, classifica leases sem evento terminal como InterruptedAfterRestart. Não recria reservas, não reconstrói handles e não repete operações.

A integração do journal no caminho real de admissão ainda precisa ser feita: registrar LeaseGranted antes da ação e falhar fechado se o append não for confirmado.

## 2. Evidência e estado do Zyphon

A execução reportada anteriormente no Zyphon foi concluída com PASS no SHA P2 `2cf18c2adddb879cf128c563548e9f6fcacba0a4`. Ela comprovou o Shadow integrado, 29 observações qualificadas, Journal íntegro e close/reopen do episódio P2. A série pressão/recuperação do developmental probe era fixture determinístico, não telemetria física. Esse resultado antecede P3, PR #19 e PR #20 e **não valida o novo SHA composto**.

Para revalidar o baseline integrado, usar:

`bash scripts/ba_continuity_35_validation.sh`

O script:
1. busca e fixa `origin/main`, verificando os SHAs de P1, P2, P3, séries ambientais e reconciliação/leases;
2. cria worktree detached, sem tocar nas alterações da checkout do operador;
3. executa `cargo test --all-targets` nas três crates: K.BA, BA Core e Bridge;
4. constrói os probes release;
5. executa o Shadow em scope transitório systemd com MemoryHigh=3 GiB, MemoryMax=4 GiB e MemorySwapMax=0;
6. utiliza um Journal novo em diretório privado 0700 e vincula o developmental probe ao mesmo Shadow ID;
7. exige integridade, persistência, close/reopen e `organism_state_restore_round_trip=verified`;
8. grava log em `~/Downloads/ba-continuity-35-zyphon-*.log` e preserva o Journal para auditoria.

O perfil de recursos reproduz os parâmetros que passaram na campanha Zyphon de 2026-12-03. O scope é temporário; o probe é read-only em relação a configurações globais do host e não invoca executor nem aplica adaptação.

## 3. Critério de saída do marco 35%

O marco só é declarado fechado após o log do **SHA exato fixado pelo script** apresentar `RESULT: PASS` e estes sinais:

- `shadow_candidate_accepted=true`;
- `integrated_cycle_recorded=true`;
- `shadow_journal_integrity=verified`;
- `journal_reopen_integrity=verified`;
- `organism_state_restore_round_trip=verified`;
- `organism_state_restore_read_only=true`;
- `recovery_scope=close_reopen_not_crash_injection`;
- `host_resource_mutations=none`.

CI verde comprova os jobs executados; não substitui essa execução no host. Até o novo log ser coletado, o software P1/P2/P3 + séries + reconciliação/leases está integrado em `main`, mas o gate físico do SHA composto continua pendente.

## 4. Lacunas deliberadamente mantidas

- Crash injection e power-loss recovery do Archive/Journal ainda não foram demonstrados.
- O ExecutionLeaseManager continua process-local e não está acoplado ao LeaseLifecycleJournal no caminho real de admissão.
- EnvironmentalSeries ainda não é persistido no manifesto do organismo nem integrado como controlador do ciclo adaptativo.
- `body_topology`, `environment_state`, `metabolic_state` e `temporal_evidence` continuam ausentes/null no schema de organismo v1.
- NeuralDNA, NeuralStem e BACKBONE permanecem `SpecificationOnly`; não declarar genoma executável, hereditariedade ou diferenciação implementada.
- Não há promoção automática de fenótipos, rewiring estrutural, replay de operações, execução adaptativa ou mutação de hardware.

## 5. Próxima sequência

1. Executar o script no Zyphon sobre o SHA atual de `main` e arquivar o log.
2. Desenvolver crash injection nos limites de escrita de snapshot/Journal, com processo independente e recuperação sem replay.
3. Integrar EnvironmentalSeries ao fluxo de evidência ambiental e projetar DTOs próprios para persistência, sem preencher os campos null por inferência.
4. Acoplar o LeaseLifecycleJournal ao admission path com política fail-closed e testes de concorrência/falha.
5. Só depois avançar para Guardian operacional, sandbox desenvolvimental e gates independentes de NeuralDNA/NeuralStem/BACKBONE.

---

A estimativa percentual permanece uma avaliação técnica, não uma soma de módulos. O software de continuidade está consolidado; o marco global de 35% ainda depende da validação Zyphon no SHA composto e não deve ser declarado concluído antes dela.
