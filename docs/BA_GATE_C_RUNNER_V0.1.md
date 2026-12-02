# BA Gate C Runner 0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Objetivo e limite desta entrega

Este runner prepara uma repetição reproduzível do Gate C no Zyphon. Ele cria, por meio do systemd, um escopo transitório isolado e verifica os limites efetivos antes de tocar páginas anônimas com `mmap`.

A entrega de software **não é evidência de validação física**. O Gate C só será aprovado depois que o comando `--run` for executado no Zyphon, o log for inspecionado e os critérios abaixo forem atendidos. A execução de hardware permanece pendente.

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

## Evidência esperada

O log inclui kernel, arquitetura, boot ID, caminho do cgroup, limites confirmados, tamanho de página, baseline, valor observado após tocar as páginas, valor após liberação, tolerância e contadores OOM antes/depois.

O resultado `GATE C PASS` confirma somente o ensaio delimitado de memória cgroup. Não prova enforcement do orçamento do Bridge sobre todos os executores, não prova controle de CPU/GPU e não substitui teste de leases do K.BA. Esses contratos permanecem cobertos por testes de software separados.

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
