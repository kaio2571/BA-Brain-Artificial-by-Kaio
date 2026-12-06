# BA Automated Validation 0.1

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Objetivo

A suíte unificada reduz a execução manual e padroniza as evidências da BA. Ela é complementar aos workflows GitHub Actions: CI verifica contratos de software em runners descartáveis; a suíte local também pode observar o Linux real e, por opção explícita, executar o Gate C em escopo systemd limitado.

## Um comando

No Zyphon, a partir da raiz do repositório:

```bash
bash scripts/ba_validation_suite.sh
```

A execução registra branch, SHA, estado do working tree, kernel, toolchain e resultados de cada etapa. O log completo é salvo em `~/Downloads/ba-validation-suite-<timestamp>.<suffix>.log`; o terminal mostra o progresso e o resumo. O arquivo é criado de forma exclusiva (`mktemp`) com permissão `0600` sob `umask 077`, evitando sobrescrita e mistura de execuções concorrentes. Quando executada via `sudo`, a suíte tenta preservar a propriedade do usuário chamador (`SUDO_USER`) sobre a pasta recém-criada e o arquivo de log.

O interpretador Python é selecionado por `BA_PYTHON`; por padrão, reutiliza `.venv/bin/python` quando existe na raiz do projeto e, caso contrário, usa `python3`. Assim, o teste utiliza as dependências do ambiente virtual já configurado.

A suíte executa:

1. rustfmt, Clippy e testes K.BA, BA Core e Bridge com Rust 1.75;
2. rustfmt, Clippy e testes K.BA com Rust stable, se o toolchain estiver instalado;
3. testes Python do cliente/memória K.BA e contratos auxiliares do Gate C;
4. sintaxe dos scripts Bash;
5. verificação de licença GPL-3.0-only;
6. validação temporal read-only dos providers Linux e o probe metabólico.

O comando não faz checkout, pull, merge, alteração de configuração do sistema ou escrita em cgroupfs.

## Modos de execução

Somente software, útil em qualquer máquina de desenvolvimento:

```bash
bash scripts/ba_validation_suite.sh --software-only
```

Suíte completa mais prova física Gate C:

```bash
bash scripts/ba_validation_suite.sh --with-gate-c
```

O Gate C usa systemd do usuário por padrão. Se o user manager não tiver delegação de memória, não tente escrever diretamente em cgroupfs. A alternativa com system manager exige autorização explícita:

```bash
bash scripts/ba_validation_suite.sh --with-gate-c --manager system
```

Com `--manager system`, a suíte solicita elevação somente para a etapa Gate C; os testes anteriores continuam com o usuário atual. O runner verifica os limites efetivamente aplicados antes de alocar memória. A prova mmap continua limitada a 16 MiB e confirma cobrança, liberação e contadores OOM. O log isolado do runner Gate C segue o padrão `~/Downloads/ba-gate-c-<timestamp>.<suffix>.log`, também com modo `0600`; o identificador aleatório do log compõe o nome da unit systemd para evitar colisão entre execuções iniciadas no mesmo segundo.

## Pré-requisitos locais

- Linux para a parte de providers/host e Gate C.
- Rust 1.75 instalado por rustup; stable é opcional.
- Python 3 e pytest no ambiente selecionado.
- Git e Bash.
- systemd/cgroup v2 para executar Gate C.
- Permissões de leitura dos providers e autorização do systemd para criar o escopo com limites.

Instalar pytest no ambiente Python escolhido:

```bash
./.venv/bin/python -m pip install pytest
```

## Automação GitHub

Os workflows de Bridge/K.BA e K.BA Runtime são acionados em push e pull request quando os arquivos Rust, scripts da suíte, runner Gate C ou testes correspondentes mudam. Eles executam os testes automatizados de software.

GitHub-hosted runners não validam o hardware do Zyphon. Não foi configurado um self-hosted runner permanente nem um timer que execute alocação física sem supervisão. A execução Gate C é uma opção local explícita.

## Evidência física registrada — Zyphon, 2026-12-02

No commit `e7145e6ba65e3a0ee7d2ff98376cc5b48cf2afd4`, a suíte automatizada terminou com `SUMMARY: BA VALIDATION SUITE PASS`. K.BA (Rust 1.75 e stable), BA Core (282 testes), exemplos BA Core (4), Bridge (9), testes Python (16), contratos de segurança Gate C (13), sintaxe Bash, Clippy, formatação, GPL-3.0-only e probe Linux read-only passaram.

O Gate C físico foi executado separadamente com `bash scripts/ba_gate_c_runner.sh --preflight` e `bash scripts/ba_gate_c_runner.sh --run --manager user`. Resultado: `GATE C PASS`; escopo systemd limitado, mmap 16 MiB totalmente contabilizado e liberado, sem incremento dos contadores OOM. Logs locais: `~/Downloads/ba-validation-suite-20261202-071756.log`, `~/Downloads/ba-gate-c-20261202-071926.log` e `~/Downloads/ba-gate-c-20261202-071934.log`.

## Critérios de resultado

- `PASS`: todos os passos selecionados terminaram com exit code zero.
- `FAIL`: a suíte para no primeiro passo com falha; consultar o log completo.
- `SKIP`: Rust stable não está instalado ou Gate C não foi solicitado.

Um `PASS` de `--software-only` comprova apenas software. Um `PASS` da suíte completa sem `--with-gate-c` inclui os providers read-only do host, mas não a alocação limitada. Somente `--with-gate-c` executado no Zyphon pode produzir evidência do Gate C.

## Governança e segurança

Não classificar CI, fixtures ou probes read-only como validação física. Registrar sempre o SHA exato, o estado do working tree e o log. Resultados de Gate C devem ser revisados antes de promover o gate no roadmap.


## Tratamento de erros e continuidade

- Cada etapa apresenta `PASS` ou uma mensagem `ERROR [componente/etapa]` com causa.
- Scripts retornam o status da função principal; helpers não encerram o processo diretamente.
- O CLI do Gate C centraliza a apresentação e suprime traceback rotineiro, mantendo status de falha para o runner e CI.
- A suíte para na primeira falha dependente e informa exatamente qual etapa falhou; operações independentes só continuam quando a segurança e a integridade forem preservadas.
- Os testes verificam as mensagens, o status não zero, a ausência de chamadas diretas de encerramento e o comportamento de ajuda/argumentos inválidos.

A automação não pode mascarar falhas: mensagem de erro e status de sucesso são uma combinação proibida. Consulte [BA_ERROR_HANDLING_STANDARD.md](BA_ERROR_HANDLING_STANDARD.md).
