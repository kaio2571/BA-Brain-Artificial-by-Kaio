# BA Core — Substrato Desenvolvimental

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Pacote:** `ba-core 0.1.0` · **Rust:** 2021 · **MSRV declarado:** 1.75  
**Estado:** substrato experimental, com validação automatizada; não representa a BA completa.

O BA Core é o substrato computacional desenvolvimental da Brain Artificial. Mantém identidade e estado próprios, independente de modelos de linguagem, executores de modelos, interface conversacional ou runtime K.BA. Não é um modelo de IA convencional nem um chatbot.

## Capacidades presentes neste snapshot

- **Topologia:** identidades tipadas, nós, arestas, resolução determinística, proveniência e diagnóstico de conflitos.
- **Corpo computacional:** body awareness, survey, simulação assimétrica de dispositivos e representação do ambiente.
- **Ecologia de sinais:** fontes, transporte, sinks, receptores e invariantes de conservação.
- **Homeostase:** regulação local limitada, reservas e atualização verificável.
- **Alostase:** persistência de mismatch, histerese, movimento limitado de alvos, reserva de adaptação e atualização atômica.
- **Telemetria:** observações tipadas com unidade, escopo, provider, device, status, timestamp e proveniência.
- **Providers Linux:** procfs, hwmon, memória de processo e cgroup v2 em modo read-only.
- **Self-Model e metabolismo:** snapshots validados, composição entre providers sem apagar suas origens e orçamentos consultivos.
- **Orçamento cgroup:** separação entre limite hard `memory.max` e pressão soft `memory.high`.
- **Feedback de recursos:** estados Available, Pressure, Scarcity e Unknown integrados à taxa de adaptação alostática, sempre AdvisoryOnly.

## Fronteiras atuais

Este crate ainda não implementa um organismo cognitivo completo. Em particular, não demonstra:

- ciclo adaptativo contínuo/autônomo;
- memória episódica, semântica ou autobiográfica persistente;
- mecanismo integrado de cognição e metacognição;
- PTRE como engine de pesquisa executável;
- VERITAS como engine transversal — existem contratos de proveniência e validação, mas não um engine central;
- plasticidade estrutural autônoma ou evolução de código sem supervisão;
- integração BCI;
- execução de kernels em GPU, programação de FPGA, alteração de firmware ou modificação física de silício.

O simulador de dispositivos é sintético. Os providers Linux são observacionais. O feedback de recursos não escreve em cgroups, quotas, scheduler, sysfs, firmware ou hardware.

## Identidade de benchmark e evidências de energia

O exemplo `energy_benchmark` emite CSV com identidade do workload, topologia, tamanho do fixture, número de iterações, tempo interno e revisão Git compilada. O CSV é metadado de benchmark e tempo medido; não é amostra RAPL, fingerprint do host nem medida de energia atribuível ao processo BA.

Para campanhas de energia, use os coletores RAPL read-only em `scripts/`. Eles vinculam cada bracket à revisão do repositório, identidade da árvore `ba_core`, host, domínios/faixas de contadores e workload. Perfis históricos só podem ser consultados por identidade exata; ausência ou incompatibilidade não deve ser interpolada.

## Validação

A integração contínua executa formatação, Clippy com `-D warnings` e testes em Rust 1.75.0 e stable.

A partir da raiz do repositório:

```bash
cargo fmt --manifest-path ba_core/Cargo.toml --all -- --check
cargo clippy --manifest-path ba_core/Cargo.toml --all-targets --all-features -- -D warnings
cargo test --manifest-path ba_core/Cargo.toml --all-targets
```

Exemplos:

```bash
cargo run --release --manifest-path ba_core/Cargo.toml --example scaling_benchmark
cargo run --release --manifest-path ba_core/Cargo.toml --example metabolic_probe
```

O scaling benchmark mede caminhos nativos de CPU no host; não mede GPU. O metabolic probe coleta telemetria Linux read-only. Nenhum exemplo aplica quotas ou modifica o sistema.

## Documentação

A documentação versionada em `docs/BA_CORE_*` registra desenho, experimentos, contratos e implementação por domínio. Para o estado normativo atual, prevalecem:

- `docs/BA_MASTER_VISION.md`
- `docs/BA_ROADMAP.md`
- `docs/BA_IMPLEMENTATION_STATUS.md`
- `docs/BA_CORE_INTEGRATION_MANIFEST.md`
