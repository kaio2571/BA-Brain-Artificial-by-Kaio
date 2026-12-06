# BA — Continuidade Integrada v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Data:** 2026-12-03  
**Natureza deste documento:** registro histórico da evidência de continuidade no SHA `392b425307ce0591e53f4d6d63792597405ebec6`. Não é fonte do estado atual; consulte [BA_IMPLEMENTATION_STATUS.md](BA_IMPLEMENTATION_STATUS.md), cujo snapshot auditado atual é `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`.  
**Objetivo:** fechar a continuidade desenvolvimental entre estado persistido, restauração semântica, histórico ambiental e reconciliação operacional.

## Atualização de continuidade operacional — PR #39 (2026-12-06)

A evidência histórica Zyphon deste documento continua limitada ao SHA `392b425307ce0591e53f4d6d63792597405ebec6`. A PR #39 acrescentou, no merge commit `ae3be53cf94fdc208b3db313ee5b62c91e5b0bd6` (PR HEAD `6203cca387dfb950c91956f4e475f281f6b1cfca`), duas capacidades novas, com CI pré e pós-merge 3/3 nos workflows acionados:

1. **Reconciliação persistente de leases no restart:** RuntimeHost abre o Execution Ledger, reconcilia intents interrompidas e grava `LeaseInterrupted` no Decision Journal para cada lease ainda ativa na última gravação. O append é idempotente; novo restart não duplica o marcador. Health e `ledger_startup_lease_recovery` expõem o relatório, com consulta read-only pelo Python `kba_bridge`. Não há reidratação de reservas/handles e nenhum executor é reexecutado.
2. **EnvironmentalSeries no manifesto v2:** `persist_organism_state_with_environment` associa ao manifesto uma referência exata a snapshot EnvironmentalSeries v1 validado do mesmo organismo. Somente o manifesto do organismo muda para schema v2; identity, memory, connectome e phenotype permanecem v1. Restore continua compatível com v1 e lê v2 devolvendo a série detached/read-only.

**Testes específicos:** `restart_reconciliation_persists_interruption_once_without_reactivating_lease`; protocolo de startup em `kba/tests/host_protocol.rs`; `schema_v2_manifest_links_and_restores_environmental_series_with_v1_children`; `schema_v2_capture_rejects_environment_snapshot_from_another_organism`; teste do cliente Python para `ledger_startup_lease_recovery`.

**Limites preservados:** a série ainda não controla Allostasis nem preenche `environment_state`, `body_topology`, `metabolic_state` ou `temporal_evidence`; leases interrompidas não podem ser renovadas/reexecutadas; crash durante a própria reconciliação multi-lease ainda exige fault injection dedicada. CI `--help` não é captura física. Gate 2 permanece INCONCLUSIVE; Gate 3 e Gate 4 permanecem NOT RUN.

## 1. Entregas integradas

| Incremento | Merge | Capacidade disponibilizada | Limite preservado |
|---|---|---|---|
| P1 — Archive | PR #16 | Snapshots append-only, digest SHA-256, hash-chain, paginação e vínculo transacional com Journal | K.BA armazena bytes opacos; sem interpretação semântica |
| P2 — Persistência tipada | PR #17 | Identity, DevelopmentalMemory, Connectome ativo/candidato, fenótipos e manifesto final | Ambiente, metabolismo, topologia corporal e temporal evidence permanecem ausentes no schema v1 |
| P3 — Restore read-only | PR #18 | Restauração tipada, validação de referências, schema, identidade, sequência, digest e proveniência Journal | Não ativa estado, não promove fenótipo e não faz replay |
| Séries ambientais | PR #19 | Histórico temporal bounded por provider/metric/scope/device/clock epoch e tendência descritiva | Não coleta sensores, não combina relógios e não aciona controladores |
| Reconciliação e leases | PR #20 | Reconciliação Archive/Journal read-only e registro durável de transições de lease | ExecutionLeaseManager continua process-local; PR #39 passou a persistir `LeaseInterrupted` no startup, sem reconstruir reservas/handles ou repetir operações |

### P3 — Fidelidade da restauração

O Bridge reconstrói a identidade, a memória episódica, o Connectome ativo/candidato e os fenótipos a partir de snapshots versionados. A validação do candidato usa seu Connectome-base exato. A proveniência dos episódios é verificada contra a sequência do Journal.

A serialização JSON do Bridge habilita `serde_json/float_roundtrip`; os testes exigem igualdade binária dos valores `f64` restaurados. A API é read-only e mantém a separação BA Core ↔ K.BA.

O probe P2/P3 usa o mesmo Journal e o mesmo Shadow ID: persistência → close → reopen → restore. Isso demonstra recuperação após reabertura controlada do SQLite, **não** recuperação após kill -9, crash do processo, queda de energia ou corrupção no meio de transação.

### PR #19 — séries ambientais

As amostras são aceitas somente quando a evidência é Fresh, a sequência é Qualified, o valor é finito e seu estado é Measured/Estimated. Cada stream tem capacidade limitada; tendência exige duas amostras no mesmo domínio de relógio e elapsed positivo. Tendência é evidência, não comando de adaptação.

### PR #20 — reconciliação e leases

A reconciliação é read-only e não classifica como Consistent quando a integridade global ou a leitura não foi comprovada. O LeaseLifecycleJournal registra grant/renew/release/cancel/expire e, após restart, classifica leases sem evento terminal como InterruptedAfterRestart. Não recria reservas, não reconstrói handles e não repete operações.

**Nota temporal — estado logo após a PR #20:** naquele snapshot, a integração do journal no admission path ainda estava pendente. A PR #27 integrou posteriormente `LeaseGranted` ao caminho governado: o runtime adquire o lease process-local, registra o grant durável antes de invocar o executor e, se o append falhar, libera o handle e bloqueia a execução. Após o efeito, uma falha ao registrar `LeaseReleased` gera aviso de reconciliação; ela não desfaz o efeito já realizado.

## 2. Evidência e estado do Zyphon

A campanha P2 antiga permanece apenas como evidência histórica e não foi usada para aprovar o baseline composto. A execução abaixo valida o SHA atual exato, posterior a P3, EnvironmentalSeries, reconciliação/leases e à correção da PR #23.

### Execução composta validada — Zyphon (2026-12-03 09:14:17 -03:00)

**Resultado:** `RESULT: PASS` / `EXIT=0`  
**Host:** Zyphon — Arch Linux, kernel `7.3.6-arch1-1`, Rust `1.100.0`, Cargo `1.100.0`  
**SHA exato validado:** `392b425307ce0591e53f4d6d63792597405ebec6`  
**Log:** `~/Downloads/ba-continuity-35-zyphon-20261203-091417.log`  
**Journal preservado (modo 0700):** `~/.local/state/ba/continuity-35-20261203-091417.t4TIFT`

| Verificação | Resultado |
|---|---:|
| K.BA `cargo test --all-targets` | 86 testes aprovados |
| BA Core `cargo test --all-targets` | 314 testes aprovados |
| Bridge `cargo test --all-targets` | 30 testes aprovados |
| Total das três crates | **430 aprovados, 0 falhas** |
| Release `temporal_shadow_cycle_probe` | Build aprovado |
| Release `developmental_validation_probe` | Build aprovado |
| GPL-3.0-only | Aprovada |

**Stage 1 — evidência física no Zyphon:** cgroup v2 e controlador de memória disponíveis; o probe executou em scope systemd transitório com `MemoryHigh=3 GiB`, `MemoryMax=4 GiB` e `MemorySwapMax=0`. Dois provedores Linux entregaram 29 observações qualificadas. O orçamento de CPU/RAM passou os gates declarados; o ciclo integrado foi registrado; Shadow candidate foi aceito; Journal ficou íntegro. O passo de Allostasis em memória registrou atualização regional limitada (`target 0 → 0.0001809979`, `adaptation_active=true`). Isso não significa aplicação do candidato Shadow: `shadow_adaptation_applied=false`, `execution_ledger_intent_created=false` e `component_executor_invoked=false`. Nenhuma configuração do host, hardware ou sistema operacional foi mutada.

**Stage 2 — continuidade desenvolvimental:** o probe das três frentes executou 50 ticks sobre `deterministic_controlled_fixture`, associado ao Shadow ID `shadow-cycle-1796300141595-755`. O sinal conservou massa (`signal_mass_residual=0`); o candidato Connectome ficou `AcceptedForReview`; nenhum fenótipo foi promovido, não houve mutação hereditária nem rewiring estrutural. O Journal do mesmo ensaio passou por close/reopen, verificou integridade e recuperou o episódio. `organism_state_restore_round_trip=verified` e `organism_state_restore_read_only=true`.

**Escopo e limites:** a evidência física corresponde a um ciclo de providers Linux e ao Shadow read-only sob limites de cgroup; os 50 ticks de pressão/recuperação são fixture determinístico, não 50 ciclos de sensores físicos. A recuperação comprovada é close/reopen SQLite, **não** kill -9, crash injection, queda de energia ou recuperação de transação interrompida. NeuralDNA, NeuralStem e BACKBONE permanecem `SpecificationOnly`; não se declara genoma executável, hereditariedade ou diferenciação implementada.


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

A CI Rust 1.75/Bridge e a License Policy passaram na PR #23; o ensaio físico no Zyphon acima também passou no SHA exato. Portanto, o gate de continuidade integrado definido para este marco está **FECHADO**. O resultado não elimina as lacunas deliberadamente listadas abaixo.

## 4. Lacunas deliberadamente mantidas

- A PR #25 demonstra crash de processo no limite pré-COMMIT, com Archive e evento Journal ausentes após reopen. Power-loss, falha física do dispositivo, corrupção de armazenamento e falhas em todos os pontos transacionais continuam sem evidência.
- O admission path está acoplado ao LeaseLifecycleJournal pela PR #27, com grant durável antes do executor. A PR #39 passou a persistir `LeaseInterrupted` durante o startup para leases sem evento terminal e a expor relatório de recuperação. ExecutionLeaseManager, reservas e handles continuam process-local; após restart não são reidratados e não há replay.
- EnvironmentalSeries pode ser referenciado por manifesto v2 desde a PR #39 e restaurado detached/read-only; ainda não está integrado como controlador do ciclo adaptativo.
- `body_topology`, `environment_state`, `metabolic_state` e `temporal_evidence` continuam ausentes/null no schema de organismo v1.
- NeuralDNA, NeuralStem e BACKBONE permanecem `SpecificationOnly`; não declarar genoma executável, hereditariedade ou diferenciação implementada.
- Não há promoção automática de fenótipos, rewiring estrutural, replay de operações, execução adaptativa ou mutação de hardware.

## 5. Próxima sequência

1. Ampliar a matriz de fault injection para limites de transação adicionais e falhas de recuperação, mantendo a recuperação fail-closed e sem replay; não chamar isso de power-loss sem ensaio específico.
2. Projetar DTOs próprios para os campos ainda ausentes (topologia corporal, estado ambiental consolidado, metabolismo e temporal evidence) e ligar a série ao controlador somente após validação.
3. Ampliar fault injection da reconciliação de leases (crash durante múltiplos marcadores, append terminal pós-efeito e correlação com intents do Execution Ledger); manter fail-closed, sem reidratar reservas nem repetir operações automaticamente.
4. Executar coleta física multi-amostra no Zyphon com relógios, sequências, frescor e proveniência preservados, sem confundir fixtures de desenvolvimento com observações do host.
5. Só depois avançar para Guardian operacional, sandbox desenvolvimental e gates independentes de NeuralDNA/NeuralStem/BACKBONE.

---

A estimativa percentual permanece uma avaliação técnica, não uma soma de módulos. O **gate de continuidade que define o marco de 35% foi aprovado** no SHA `392b425` e no host Zyphon, conforme a evidência registrada acima. Isso fecha esta etapa de integração; não significa que NeuralDNA/NeuralStem/BACKBONE, crash recovery, promoção fenotípica, rewiring ou execução autônoma estejam implementados.


## 6. Atualização — quatro frentes paralelas integradas (2026-12-03)

**Baseline histórico deste registro:** `aaf29912285674ed8a39d487e3ecc67908ccfbe3`. As quatro entregas abaixo foram integradas depois do gate físico documentado acima. O resultado físico do SHA `392b425307ce0591e53f4d6d63792597405ebec6` não é evidência do baseline `aaf2991` nem do HEAD atual.

### A. Crash injection — PR #25

- Merge: `6094b72f6edfb442264acb0ccd73e149a733e966`.
- Um subprocesso aborta depois das duas escritas transacionais Archive/Journal e antes do COMMIT.
- O processo pai reabre SQLite e confirma que snapshot e evento não confirmado estão ambos ausentes e que a integridade permanece válida.
- **Limite:** crash de processo no limite pré-COMMIT; não é power-loss, falha física do dispositivo, corrupção de armazenamento nem teste de recuperação de efeitos externos.

### B. EnvironmentalSeries persistente — PR #26

- Merge: `cd2d09a6a5ca20f9ebc9b1c9222aad8a4dd6c7ef`.
- Checkpoint schema v1 preserva provider, métrica, escopo, dispositivo, clock domain/epoch, sequência, frescor, idade temporal, confiança e método de estimativa.
- Limites: no máximo 256 streams e 4096 amostras por stream.
- O Bridge grava snapshot ambiental opaco no Archive e evento no Journal na mesma transação; retry idempotente e restore validado por BA Core.
- **Atualização PR #39:** uma referência opcional ao snapshot validado pode ser anexada ao manifesto do organismo v2 e restaurada detached/read-only; ainda não alimenta o controlador nem preenche `environment_state`/`temporal_evidence`.

### C. Lease admission durável — PR #27

- Merge: `1670f7dfc61a911df3780f26c9f6e522fbfdabfd`.
- `LeaseGranted` é persistido antes da chamada ao executor; erro de persistência encerra a admissão, deixa o lease RAII ser liberado e impede a chamada ao executor.
- Teste de falha injetada confirmou zero chamadas ao executor e reconciliação conservadora da intent interrompida.
- Após a ação, a transição terminal de release é registrada. Falha nesse registro posterior gera aviso e exige reconciliação; não desfaz o efeito que já ocorreu.
- **Limite:** ExecutionLeaseManager e reservas continuam process-local; nenhum handle/reserva é reconstituído após restart.

### D. DevelopmentProgram v0.1 — PR #28

- Merge: `3b25684d4052221519e89183eb2355403514edc8`.
- Estágios versionados com DAG acíclico, pré-requisitos, evidências, mínimo de casos, fitness médio/pior região, regressão regional máxima, retenção, resiliência, diversidade e custo.
- Resultado quantitativo fica `AcceptedForReview`; a aprovação é explícita e separada. Rollback descarta candidato sem mudar identidade, linhagem ou fenótipo ativo.
- **Limite:** não há genoma executável, hereditariedade, diferenciação, rewiring, promoção automática nem maturidade funcional demonstrada de NeuralDNA/NeuralStem/BACKBONE.

### CI pós-merge e próximo gate

Os HEADs exatos pré-merge das quatro PRs passaram K.BA, BA Core/Bridge e License Policy, nos toolchains que os workflows configuram. A CI pós-merge do baseline `cd2d09a` também passou nos workflows Bridge (`47110865960`), BA Core (`47110865989`) e License Policy (`47110866101`).

A PR #29 está integrada no SHA `aaf29912285674ed8a39d487e3ecc67908ccfbe3`; a PR #31 integrou a correção do runner no SHA `b9842715c928a8afc50cb4e0cd18a0c7e7fc1fc1`. O CI inclui validação de sintaxe/help, não coleta física. A validação sequencial EnvironmentalSeries continua **NOT RUN** no SHA atual. Executar o runner somente após o gate de software e a pré-checagem local; preservar o log completo em `~/Downloads`. O roteiro está em [BA EnvironmentalSeries — validação sequencial no Zyphon v0.1](BA_ENVIRONMENTAL_SERIES_ZYPHON_V0.1.md).

**Critério histórico de saída deste conjunto de trabalho:** CI do probe aprovada no SHA exato; ensaio multi-amostra no Zyphon com ao menos uma tendência temporal qualificada; Archive/Journal íntegros; restore idêntico; nenhuma intent de execução, chamada ao executor ou mutação de recursos do host. Até esses itens serem comprovados, o conjunto de trabalho documentado permanece sem validação física completa.

