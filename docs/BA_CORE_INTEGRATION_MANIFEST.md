# BA Core — Manifesto de Integração Independente

**Estado:** integrado à `main` por squash merge em 2026-11-22.  
**Commit de integração:** `2c5f95fe5fab9830b349a26497d27c0225832d30`  
**PR:** [#61 — Integrate standalone BA Core developmental substrate](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/61)  
**Origem do snapshot:** `feature/ba-allostatic-resource-feedback-v1`  
**Commit de origem:** [`176afa265b249b0ad84cfaac504272099c083ce3`](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/commit/176afa265b249b0ad84cfaac504272099c083ce3)  
**PR de origem:** [#60 — Integrate advisory resource feedback into BA allostasis](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/pull/60)

## 1. Por que existe esta integração

A linha de desenvolvimento histórica deriva de `integration/unified-architecture-v1` e contém a aplicação e o runtime operacional K.BA, além do BA Core. Na comparação remota anterior à extração, a branch BA mais avançada estava 784 commits à frente e 9 atrás da `main`, com merge-base `ad72555741c0ea40c2ae5c35ce8103993cd5a664`.

Importar essa cadeia inteira exigiria revisar centenas de commits e componentes que não definem a identidade do organismo. O BA Core, porém, é um crate Rust independente, sem dependências Cargo externas declaradas, e possui workflow/testes próprios.

A PR #61 copiou somente o snapshot do BA Core e sua documentação técnica versionada para uma branch derivada da `main`; o squash merge integrou esse conteúdo sem importar a cadeia histórica nem a aplicação antiga.

## 2. Fronteira preservada

Incluído:
- `ba_core/` — crate, módulos, exemplos e testes;
- documentação técnica versionada dos domínios BA Core;
- workflow isolado de CI para o crate;
- este manifesto de proveniência.

Não incluído:
- aplicação desktop ou interface antiga;
- runtime operacional K.BA;
- Cognitive Core, RAG, NeuralModel Hub ou executores de modelos;
- plugins, modelos, pesos ou datasets de terceiros;
- merge da PR #14 ou das branches empilhadas #25–#60.

K.BA poderá futuramente hospedar ou coordenar o BA Core por uma interface estreita, mas não será dono do estado desenvolvimental do organismo.

## 3. Conteúdo técnico do snapshot

O snapshot reúne topologia, body awareness/survey, simulação assimétrica, ecologia de sinais, homeostase, alostase, telemetria tipada, providers Linux, Self-Model, orçamento metabólico, orçamento cgroup e feedback consultivo integrado à alostase.

A construção de `CgroupMemoryBudget` e `AllostaticResourceFeedback` é restrita ao crate; consumidores externos usam getters. O caminho de feedback permanece `AdvisoryOnly`.

## 4. Evidências de origem

No HEAD de origem `176afa...`, os workflows GitHub Actions passaram:
- [BA Core — Rustfmt, Clippy e cargo test --all-targets](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45033642692)
- [Tests — runtime K.BA e testes Python da linha de origem](https://github.com/K410Sh4/BA-Brain-Artificial-by-Kaio/actions/runs/45033642807)

O workflow dedicado executou Rust 1.75.0 e stable no HEAD da PR, com formatação, Clippy e `cargo test --all-targets` aprovados. Uma execução pós-merge no commit de integração também foi disparada; consultar os checks desse commit para seu estado final.

Os testes de orçamento cgroup usam fixtures determinísticas para limites finitos. O host anteriormente consultado não expôs limites finitos na hierarquia visível; não há alegação de teste real com cgroup delegado limitado.

## 5. O que este snapshot não demonstra

- ciclo adaptativo autônomo e contínuo;
- memória persistente ou cognição integrada;
- PTRE executável ou VERITAS centralizado;
- plasticidade estrutural autônoma;
- evolução automática de código;
- BCI;
- execução real em GPU/FPGA;
- controle de SO, firmware ou hardware;
- consciência subjetiva.

A regulação temporal permanece a próxima dependência arquitetural (Phase 5.3), conforme `BA_ROADMAP.md`.

## 6. Documentação normativa

Os documentos versionados `BA_CORE_V0.x`, `BA_CORE_V1.x` e Phase 5.x preservam decisões e experimentos por domínio. Eles não substituem a visão e o roadmap atuais. Em caso de divergência, prevalecem `BA_MASTER_VISION.md`, `BA_ROADMAP.md` e `BA_IMPLEMENTATION_STATUS.md`.

## 7. Licença e proveniência

O código mantém o identificador SPDX já usado no crate: `LicenseRef-AILocal-Universal-Proprietary`, agora consistente com `LICENSE` e `NOTICE.md` na `main`. Isso preserva continuidade dos avisos existentes; não relicencia dependências ou materiais de terceiros.

Este manifesto registra a origem do snapshot. A história completa dos commits permanece consultável na branch `integration/ba-core-standalone-v1` e na PR #61.
