# BA — Integração das Três Frentes Evolutivas v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Estado:** protótipo integrado em branch; não promovido à main.  
**Branch:** feat/three-front-integrated-development-v0.1  
**Base:** 86ee311058edfba50ce3472a859168f0d4506f10  
**Finalidade:** conectar regulação adaptativa regional, plasticidade funcional e memória desenvolvimental com evidência temporal, avaliação independente e proveniência durável.

## 1. Regras de engenharia aplicadas

Esta entrega segue os contratos do IARoadMap para manipulação de código, verificação de artefatos, arquitetura central, memória/controle, especialização de domínio e isolamento read-only, além de:

- BA Core v0.6 — Integrated Adaptive Loop Design;
- BA Developmental Substrate v0.1;
- Evolutionary Principles;
- BA Error Handling Standard;
- BA Roadmap e critérios de validação por fase.

Regras aplicadas:

1. Estado do substrato e reguladores pertencem ao BA Core; o K.BA guarda governança e recibos, sem tomar posse dos estados de desenvolvimento.
2. Observação, evidência, hipótese, avaliação, aprovação e autorização são estados distintos.
3. O ciclo integrado trabalha em cópias candidatas e confirma estado e relógio somente após todos os estágios concluírem.
4. Um candidato de connectome nunca modifica o grafo ativo; avaliação positiva significa somente AcceptedForReview.
5. NeuralDNA, NeuralStem e BACKBONE são referências versionadas com maturidade explícita nesta entrega. Não são apresentados como genoma, sistema de células-tronco ou backbone implementados.
6. Episódios mantêm referência ao Shadow de origem e ao snapshot de fenótipo ativo; a gravação no Journal não promove candidatos.
7. Sem daemon, executor de componentes, escrita em cgroups, scheduler, firmware ou hardware.
8. Nenhum helper ou componente encerra o processo. Erros são propagados por Result ao limite do comando.
9. Testes de software, execução do exemplo e validação física são reportados separadamente; um não substitui o outro.

## 2. Frente A — ciclo adaptativo regional

Arquivo: ba_core/src/integrated_adaptive_loop.rs.

O fluxo local por região conecta:

SignalEcology → SignalReceptor → phenotype plasticity → Homeostasis → Allostasis

Ordem de um tick:

1. A resposta do receptor é calculada com base no sinal do início do tick.
2. Homeostasis aplica correção rápida usando o alvo defendido corrente de Allostasis como entrada somente de leitura.
3. A plasticidade local ajusta dois eixos do fenótipo, limitada por sensibilidade, taxa, delta máximo e reserva própria.
4. Signal Ecology avança transporte e cinética, produzindo balanço de massa.
5. Allostasis calcula o novo alvo defendido para o tick seguinte.

AllostaticRegion é a autoridade única do alvo defendido integrado. A nova API HomeostaticRegion::step_with_target mantém compatibilidade com step, mas não copia o alvo de Allostasis para o estado persistente de Homeostasis.

Sinais, homeostase, alostase, fenótipos e contador de tick são avaliados em clones. Uma falha em qualquer estágio impede o commit inteiro.

A integração também aceita AllostaticResourceFeedback. O estado Pressure escala a plasticidade e a adaptação alostática; Scarcity/Unknown bloqueiam a adaptação opcional com escala zero, sem interromper a correção homeostática. A API temporal deriva dt de TemporalStepClock e só confirma o relógio depois do commit integral do tick.

Limites: o ciclo ainda é acionado pelo chamador. A série de baseline/pressão/recuperação do exemplo de desenvolvimento usa sinais sintéticos determinísticos. Ela não é uma série de medições de sensores. O caminho step_with_temporal_resource_feedback está preparado para receber feedback temporal qualificado de um TemporalAdaptiveCycleProviderReport real.

## 3. Frente B — identidade e memória desenvolvimental

Arquivo: ba_core/src/developmental_memory.rs.

DevelopmentalIdentityManifest exige referências independentes para:

- NeuralDNA;
- NeuralStem;
- BACKBONE.

Cada referência contém revisão, origem, maturidade e, quando aplicável, digest SHA-256 e referência de validação. Uma declaração IndependentlyValidated sem digest e validation_ref é rejeitada.

Nesta versão, as três referências do exemplo são SpecificationOnly. A estrutura não implementa genoma, hereditariedade, diferenciação, reprodução ou mutação de linhagem.

DevelopmentalMemory mantém episódios append-only em memória. Cada episódio valida identidade, Shadow cycle de origem, tick, snapshot ativo anterior, snapshot candidato e métricas do connectome. Registrar um candidato não altera o snapshot ativo.

O Bridge exige duas evidências no mesmo Journal: AdaptationAccepted e AdaptationEvaluated com record_type=integrated_adaptive_cycle, ambas associadas ao mesmo Shadow cycle. Só então acrescenta AdaptationEvaluated com record_type=connectome_candidate_evaluated e AdaptationEvaluated com record_type=developmental_episode_recorded, em lote atômico. Os novos subtipos ficam nos metadados; o enum serializado JournalEventKind e o schema SQLite não são ampliados nesta versão, preservando a leitura por versões anteriores do K.BA que já reconhecem AdaptationEvaluated. Isso dá uma trilha durável de proveniência, mas não substitui o armazenamento desenvolvimental completo nem a memória episódica persistente após restart.

## 4. Frente C — connectome e plasticidade funcional

Arquivo: ba_core/src/connectome.rs.

Connectome v0.1 representa um grafo dirigido em camadas, com validação de identidade dos nós, papéis, conexões, direção e limites de peso.

A plasticidade disponível gera uma revisão candidata e ajusta pesos que chegam aos nós de saída por uma regra delta supervisionada. Exige treino e validação separados, rejeita sobreposição exata dos exemplos, avalia erro quadrático médio e pior caso e rejeita regressão excessiva do pior caso.

O candidato fica vinculado à revisão de origem. Se a revisão ativa mudar, a avaliação rejeita o candidato como stale.

Não há rewiring estrutural, criação/remoção de sinapses, promoção automática, execução de especialistas ou alegação de generalização fora dos conjuntos testados.

## 5. Integração durável Shadow → desenvolvimento

A função record_developmental_episode no Bridge:

1. valida o manifesto e o episódio;
2. confere identidade e snapshot ativo;
3. verifica a integridade do Execution Ledger/Decision Journal;
4. percorre páginas do Journal até localizar AdaptationAccepted com o mesmo source_shadow_cycle_id;
5. rejeita episódio já registrado;
6. acrescenta ConnectomeCandidateEvaluated e DevelopmentalEpisodeRecorded em um único lote atômico;
7. verifica novamente a integridade.

Os detalhes armazenam referências de identidade, maturidade declarada dos três pilares, snapshots, revisões, conjunto de treino/validação, erros médio/pior, decisão e referência ao Shadow de origem.

Limite de confiança: a existência de AdaptationAccepted em uma hash-chain íntegra demonstra que o evento está no Journal verificado. Não prova autoria criptográfica do provider, autenticidade do sensor, não repúdio ou autoridade de produção. Assinatura, gestão de chaves e aprovação humana operacional continuam pendentes.

## 6. Probe de integração e natureza da validação

O exemplo temporal_shadow_cycle_probe, após obter um Shadow aceito, executa um tick de IntegratedAdaptiveLoop usando o AllostaticResourceFeedback produzido pela coleta Linux real e o intervalo de CLOCK_MONOTONIC. O sinal local é um proxy explicitamente derivado de 1 - effective_adaptation_rate_scale; não é um sensor bruto nem uma variável calibrada. O tick é local/in-memory e não altera recursos do host. O recibo AdaptationEvaluated/record_type=integrated_adaptive_cycle é persistido no mesmo Journal.

O exemplo developmental_validation_probe exige esse recibo integrado e executa depois um ciclo regional baseline/pressão/recuperação, com 10 ticks de baseline, 20 de sinal elevado e 20 de recuperação. A variação desses sinais é sintética e controlada; o exemplo roda no host e usa o banco SQLite real, mas não deve ser descrito como uma série de sensores físicos.

O primeiro Shadow probe físico já executado pelo operador no Zyphon foi uma única coleta real read-only, antes da extensão de três frentes. Ele não contém ainda o novo evento integrado. O próximo Shadow probe, após CI e checkout desta branch no Zyphon, deverá produzir um tick integrado alimentado pela mesma amostra real. O relatório anterior enviado em 2026-12-02 confirmou:

- CPU headroom consultivo: 0,10;
- RAM headroom consultivo: 268.435.456 bytes;
- cgroup memory.current: 774.144 bytes;
- memory.high: 3 GiB e memory.max: 4 GiB;
- seis evidências críticas Fresh e sequenciadas;
- metabolic_adaptation_eligible=true;
- shadow_candidate_accepted=true;
- Journal integrity verified;
- nenhuma adaptação aplicada e nenhuma alteração no host.

Esse resultado confirma uma execução pontual do caminho Shadow no snapshot indicado. Não comprova pressão persistente, recuperação ao longo do tempo, causalidade, plasticidade de connectome no Zyphon ou aprendizagem desenvolvimental real. O log local do operador foi identificado como ba-shadow-zyphon-20261202-213619.log.

## 7. Matriz de validação desta entrega

| Área | Cobertura implementada | Estado antes da CI |
|---|---|---|
| Ciclo integrado | alvo defendido único, pressão, escassez, relógio, nichos divergentes, massa e rollback | NOT RUN |
| Connectome | candidato isolado, holdout, pior caso, revisão obsoleta, conexões inválidas | NOT RUN |
| Memória desenvolvimental | três pilares, maturidade com evidência, identidade, snapshot e duplicação | NOT RUN |
| Bridge/Journal | fonte Shadow, paginação, idempotência, lote atômico e integridade | NOT RUN |
| Rust 1.75 e stable | format, Clippy -D warnings e testes dos três crates | NOT RUN |
| Execução do exemplo no Zyphon | série controlada e append no Journal físico existente | NOT RUN |

A CI deve rodar em Rust 1.75 e stable para BA Core, K.BA e Bridge. A CI valida contratos de software, não substitui o ensaio físico.

## 8. Execução controlada no Zyphon após CI verde

Use o mesmo diretório privado que contém temporal-shadow.sqlite3. Obtenha o shadow_cycle_id do log do probe físico que terminou com probe_result=completed e shadow_journal_integrity=verified.

Comando de validação local:

    cargo fmt --manifest-path ba_core/Cargo.toml --all -- --check
    cargo clippy --manifest-path ba_core/Cargo.toml --all-targets --all-features -- -D warnings
    cargo test --manifest-path ba_core/Cargo.toml --all-targets
    cargo fmt --manifest-path ba-kba-bridge/Cargo.toml --all -- --check
    cargo clippy --manifest-path ba-kba-bridge/Cargo.toml --all-targets --all-features -- -D warnings
    cargo test --manifest-path ba-kba-bridge/Cargo.toml --all-targets

Exemplo integrado (substituir pelo ID exato do ciclo Shadow aceito):

    cargo run --manifest-path ba-kba-bridge/Cargo.toml --release --example developmental_validation_probe -- "$HOME/.local/state/ba/temporal-shadow-zyphon" "<shadow_cycle_id>"

A validação deve confirmar balanço de massa, mudança dos alvos ao longo de baseline/pressão/recuperação, avaliação de connectome, episódio associado ao Shadow de origem e hash-chain íntegra. A saída deve preservar active_phenotype_promoted=false, hereditary_state_mutated=false, structural_connectome_rewiring=false e host_resource_mutations=none.

## 9. Gates pendentes

- Gate A numérico: matrizes 1, 2, 4, 8 e 16 regiões, diferentes topologias, vários seeds, ablações, escalas e custos.
- Gate B adaptação local: especialização em nichos divergentes com baseline e controle, sem homogeneização.
- Gate C homeostase/desenvolvimento: pulsos, pressão persistente, reversão, ruído, perda de sinal, regressão temporal, recuperação e custo.
- Gate D linhagem/evolução: só iniciar hereditariedade, mutação ou consolidação de linhagem após A–C com evidência reproduzível.
- Gate E integração K.BA: persistência completa de episódios, recuperação após restart, autoridade criptográfica e reconciliação continuam pendentes.

Promoção futura exige seeds e ambientes independentes, baseline congelado, melhoria média, pior caso, diversidade preservada, custo, recuperação, rollback e verificador independente. AcceptedForReview e um único fixture não satisfazem esses critérios.

## 10. Não objetivos desta versão

Sem daemon autônomo, executor físico, promoção de candidato, mutação de genoma, hereditariedade, reprodução, rewiring estrutural, escrita em cgroups, scheduler, firmware, alteração física de silício ou alegação de consciência subjetiva.
