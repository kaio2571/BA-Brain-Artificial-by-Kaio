# BA Gate C Runner 0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Objetivo e limite desta entrega

Este runner prepara uma repetição reproduzível do Gate C no Zyphon. Ele cria, por meio do systemd, um escopo transitório isolado e verifica os limites efetivos antes de tocar páginas anônimas com `mmap`.

A implementação de software, isoladamente, não constitui evidência física. O ensaio delimitado foi executado no Zyphon em 2026-12-02, no commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, e passou nos critérios descritos abaixo. Esta aprovação é específica para o escopo systemd e a alocação de 16 MiB; não demonstra enforcement geral do Bridge nem controle de CPU/GPU.

## Contrato do ensaio

- Linux com cgroup v2 montado em `/sys/fs/cgroup`.
- `systemd-run` disponível e autorizado a criar um escopo com propriedades de memória.
- `MemoryHigh=3G` (3 GiB), `MemoryMax=4G` (4 GiB) e `MemorySwapMax=0`.
- Alocação anônima de 16 MiB, com pelo menos 90% da carga esperada refletida em `memory.current`.
- `memory.current` retorna ao baseline mais uma tolerância máxima de 4 MiB.
- Os contadores `oom`, `oom_kill` e `oom_group_kill` não aumentam.
- O processo deve confirmar que pertence ao escopo `ba-gate-c-*.scope` e que os limites realmente aplicados correspondem aos esperados.

O runner falha fechado quando não consegue comprovar cgroup v2, identidade do escopo, limites efetivos, cobrança da alocação, liberação da memória ou estabilidade dos contadores OOM.

## Execução no Zyphon

Primeiro atualize para o commit que contém este runner e execute o preflight sem privilégios:

```bash
bash scripts/ba_gate_c_runner.sh --preflight
```

Depois, tente o escopo do usuário:

```bash
bash scripts/ba_gate_c_runner.sh --run --manager user
```

Se o gerenciador do usuário não tiver delegação de memória disponível, não altere cgroups manualmente. Faça a alternativa de forma explícita, somente se a política local permitir:

```bash
sudo bash scripts/ba_gate_c_runner.sh --run --manager system
```

O runner não executa sudo automaticamente. Cada execução salva stdout/stderr em `~/Downloads/ba-gate-c-<timestamp>.log` e mostra apenas o resumo e o código de saída no terminal.

## Evidência física registrada no Zyphon — 2026-12-02

- Branch/commit: `phase/gate-c-runner-v0.1` / `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`.
- Preflight: `PREFLIGHT PASS`, cgroup v2 e `/usr/bin/systemd-run` detectados, sem issues.
- Unidade: `ba-gate-c-20261202-071934.scope`.
- Kernel/arquitetura: `7.3.6-arch1-1`, `x86_64`.
- Limites efetivos: `MemoryHigh=3221225472`, `MemoryMax=4294967296`, `MemorySwapMax=0` bytes.
- mmap: `16777216` bytes; baseline `10674176`; após tocar `27451392`; delta exato `16777216`; após liberação `10674176` bytes.
- `oom`, `oom_kill` e `oom_group_kill`: zero antes/depois, sem incremento.
- Resultado: `GATE C PASS`.
- Logs locais: `~/Downloads/ba-gate-c-20261202-071926.log` e `~/Downloads/ba-gate-c-20261202-071934.log`.

O log inclui kernel, arquitetura, boot ID, caminho do cgroup, limites confirmados, tamanho de página, baseline, valor observado após tocar as páginas, valor após liberação, tolerância e contadores OOM antes/depois.

O resultado `GATE C PASS` confirma somente o ensaio delimitado de memória cgroup no host e SHA registrados. Não prova enforcement do orçamento do Bridge sobre todos os executores, não prova controle de CPU/GPU e não substitui teste de leases do K.BA. Esses contratos permanecem cobertos por testes de software separados.

## Testes de software

Os helpers de parsing, resolução segura de cgroup, identidade do escopo e limites exatos são exercitados sem escrita no host:

```bash
python3 -m unittest discover -s tests/unit -p 'test_ba_gate_c_runner.py' -v
```

## Não objetivos

- Não escrever diretamente em `cgroupfs`, `procfs` ou `sysfs`.
- Não alterar limites globais, controllers, scheduler, kernel, firmware, BIOS ou clocks.
- Não fazer alocações acima de 16 MiB por padrão.
- Não habilitar execução privilegiada automaticamente.
- Não classificar CI ou fixtures como validação física.
