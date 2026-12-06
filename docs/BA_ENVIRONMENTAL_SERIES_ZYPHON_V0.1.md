# BA — EnvironmentalSeries: validação sequencial no Zyphon v0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

**Estado:** PR #29 merged na main (`aaf29912285674ed8a39d487e3ecc67908ccfbe3`); CI pré-merge aprovada; execução física no Zyphon pendente.  
**Escopo:** amostragem Linux read-only, qualificação temporal, série bounded, persistência Archive/Journal e restore read-only.

## 1. Objetivo e fronteiras

O probe `environmental_series_capture_probe` valida uma trajetória única e sequencial:

`Linux providers → BodySurvey → BOOTTIME freshness → sequence guard → EnvironmentalSeries → Archive + Journal → restore`.

Os mesmos objetos provider permanecem vivos ao longo de todas as amostras. A guarda de sequência também persiste durante toda a captura. Cada amostra recebe uma nova referência BOOTTIME, sem misturar idades ou épocas de relógio.

O probe não executa ciclo alostático, não altera fenótipo, não usa Shadow para admitir trabalho, não cria Execution Ledger intent, não adquire lease e não chama componente executor.

## 2. Fontes observadas

O escopo atual utiliza dois providers Linux existentes:

- `linux-procfs-v1`: contadores agregados de CPU, memória do sistema e contadores de I/O de dispositivos de bloco.
- `linux-process-cgroup-memory-v1`: RSS do processo, contabilidade do cgroup v2 e pressão de memória disponível nos arquivos consultáveis.

Não há coleta GPU, hwmon/temperatura, NVMe SMART, energia RAPL ou telemetria de rede nesta versão. Uma observação ausente ou sem timestamp não é convertida em zero nem considerada Fresh.

## 3. Qualificação e retenção

Uma observação somente entra na série quando:

- a avaliação temporal é `Fresh`;
- a sequência do stream é `Qualified`;
- o estado da observação é `Measured` ou `Estimated`;
- o valor está presente, é finito e passa a validação do contrato de telemetria.

Os streams são separados por provider, métrica, escopo, dispositivo e clock domain. O checkpoint tem limite de 256 streams e até 4096 amostras por stream. A restauração revalida schema, unidade, identidade de stream, epoch, ordem dos ticks/sequências, confiança e proveniência do método de estimativa.

Uma tendência só é emitida quando existem pelo menos duas amostras no mesmo domínio de relógio e com tempo monotônico decorrido positivo. Tendência é evidência descritiva, não comando de adaptação.

## 4. Execução no Zyphon

No checkout atualizado do repositório:

```bash
bash scripts/ba_environmental_series_zyphon.sh
```

Parâmetros opcionais, nessa ordem:

```bash
bash scripts/ba_environmental_series_zyphon.sh 6 250 3000 64
```

| Parâmetro | Padrão | Significado |
|---|---:|---|
| Amostras | 6 | Número de coletas físicas sequenciais; permitido de 2 a 128 |
| Intervalo | 250 ms | Espera entre snapshots; permitido de 1 a 60000 ms |
| Frescor | 3000 ms | Janela máxima explícita por provider/métrica; permitido de 1 a 300000 ms |
| Histórico por stream | 64 | Capacidade bounded do stream; permitido de 2 a 4096 |

O runner valida os parâmetros antes de qualquer fetch ou compilação e limita a soma nominal das esperas entre amostras a 600000 ms; o tempo total de parede pode ser maior por causa da coleta dos providers, testes e compilação, pois esse limite não é um timeout global. Exige `origin` apontando exatamente para o repositório canônico (HTTPS ou SSH). URLs diferentes são rejeitadas sem imprimir o valor do remote, evitando vazamento caso contenha credenciais. Busca `main` pela URL já validada, fixa o SHA e cria um worktree detached. As operações Git de fetch, criação e remoção do worktree desativam hooks locais (`core.hooksPath=/dev/null`), impedindo que `post-fetch` ou `post-checkout` do clone executem comandos no host durante a validação. Em seguida executa os testes das três crates antes do probe. O diretório Archive/Journal é criado sob `~/.local/state/ba` em modo 0700 e é preservado para auditoria. O log vai para `~/Downloads/ba-environmental-series-zyphon-*.log`. Cada operação crítica (fetch, validação da revisão, worktree, três suítes Cargo e probe) propaga explicitamente o status não zero e interrompe a sequência; `RESULT: PASS` só é escrito após todas as etapas concluírem com sucesso. O runner também confere que o novo diretório Journal permaneça em modo `0700`.

A validação deve retornar `RESULT: PASS` e, no probe, apresentar:

- `accepted_samples` maior ou igual a 2;
- `environmental_trend_count` maior que zero;
- `environmental_archive_round_trip=verified`;
- `journal_integrity=verified`;
- `restore_read_only=true`;
- `execution_ledger_intent_created=false`;
- `component_executor_invoked=false`;
- `host_resource_mutations=none`.

## 5. Segurança e privacidade

O probe não lê variáveis de ambiente, argumentos de outros processos, usernames, credenciais ou conteúdo de arquivos pessoais. Ele consulta somente os arquivos dos providers Linux descritos acima. Metadados de clock/epoch e valores agregados de telemetria podem conter identidade efêmera de processo e indicadores de recursos; por isso a base SQLite permanece em diretório privado 0700.

As únicas escritas intencionais do ensaio são os logs de execução, o cache/artefatos normais do Cargo, o worktree temporário e a base Archive/Journal no caminho explícito privado. Nenhum arquivo procfs/sysfs/cgroup, governor, scheduler, firmware, configuração de hardware ou quota global é alterado.

## 6. Interpretação da evidência

- **CI:** comprova compilação, Clippy, testes e contratos no SHA validado.
- **Probe Zyphon:** comprova que os providers e a sequência temporal funcionaram em um host Linux específico, durante a janela efetivamente capturada.
- **Não comprova:** telemetria universal, persistência de GPU/energia, operação contínua como daemon, integração ao controlador, restauração de reservas, crash/power-loss recovery ou adaptação autônoma.

A conclusão física só será registrada depois que o operador executar o runner no Zyphon e fornecer o log completo. Não confundir a validação no GitHub Actions com a validação no host.

## 7. Próximas dependências

1. Executar o probe no Zyphon e auditar o log, especialmente contagens por provider, amostras aceitas/rejeitadas e tendências por domínio.
2. Avaliar a persistência das séries no manifesto desenvolvimental em uma versão de schema própria, sem preencher campos ausentes por inferência.
3. Ligar tendências somente a um controlador separado depois de política explícita, validação de freshness, gates de confiança, rollback e evidência independente.
4. Adicionar novos providers (GPU, temperatura, energia e armazenamento avançado) somente com contratos próprios e testes de origem/proveniência.
