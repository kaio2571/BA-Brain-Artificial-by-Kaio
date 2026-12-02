# BA — Padrão de Erros, Continuidade e Simplicidade

Copyright (C) 2026 K410Sh4  
SPDX-License-Identifier: GPL-3.0-only

## Objetivo

Erros precisam ser visíveis, explicáveis e recuperáveis. Um erro em um componente não deve encerrar abruptamente o processo inteiro quando a operação pode ser isolada, revertida ou marcada como falha.

## Regras obrigatórias

1. **Sem encerramento abrupto em componentes reutilizáveis.** Bibliotecas, módulos de domínio, providers, adaptadores e executores não devem chamar `exit()`, `sys.exit()`, `os._exit()`, `std::process::exit()` ou equivalentes. Devem devolver erros tipados (`Result<T, E>` em Rust, exceções/objetos de resultado em Python e códigos de retorno em shell) ao chamador.
2. **Um único limite de apresentação.** A aplicação, CLI, serviço ou runner captura o erro no limite adequado, associa componente/etapa/código e apresenta uma mensagem compreensível.
3. **Mensagem sempre visível.** Falhas precisam gerar uma linha `ERROR [componente/etapa]: causa` no terminal ou na interface e também no log. Não ocultar exceções nem substituir falhas por valores de sucesso.
4. **Continuidade quando recuperável.** Uma tarefa pode falhar sem derrubar o runtime. O chamador deve registrar o estado, liberar leases/recursos, executar rollback quando aplicável e continuar tarefas independentes. Falhas que tornam o estado inseguro devem bloquear apenas a operação ou o subsistema afetado, de forma fail-closed.
5. **Diagnóstico simples por padrão.** Mostrar a causa, a etapa e a próxima ação útil. Stack trace e detalhes internos ficam reservados a modo de diagnóstico; não despejar logs excessivos ao usuário comum.
6. **Automação obrigatória.** Cada mudança relevante precisa de testes automatizados de sucesso e falha, regressão, mensagens de erro e recuperação. Workflows devem ser acionados por alterações no código, nos testes e nas regras de validação.
7. **Falha não pode parecer sucesso.** O processo de teste/CI precisa receber status não zero quando uma validação falhar. Isso não exige `exit()` dentro dos componentes: o limite do comando propaga o resultado da execução. Nunca imprimir `ERROR` e depois devolver status zero.
8. **Evidência e proveniência.** Logs devem registrar etapa, SHA, resultado e causa, sem expor prompts, segredos ou conteúdo privado.

## Contrato de saída

Formato padrão:

```text
ERROR [BA-GATE-C/preflight]: cgroup v2 não está disponível.
ACTION: inicialize em um host Linux com cgroup v2.
RESULT: FAIL
LOG: ~/Downloads/ba-validation-suite-<timestamp>.log
```

O texto de ação só deve ser emitido quando for conhecido e seguro. Não inventar comandos de recuperação que alterem o sistema sem autorização.

## Como aplicar por tecnologia

- **Rust:** propagar `Result`; definir erros tipados; não usar `unwrap()`/panic em caminhos operacionais quando a falha puder ser tratada. O limite de execução decide se uma tarefa é recuperável, cancelável ou fatal.
- **Python:** bibliotecas levantam exceções específicas; CLI/serviço centraliza a apresentação. Evitar `sys.exit()` dentro de módulos; a fronteira do comando preserva o status de falha para automação.
- **Bash:** funções retornam status e usam um reporter comum. Não usar `exit` dentro de helpers; o entrypoint devolve o resultado de `main`. Cada etapa imprime PASS ou ERROR/FAIL com contexto.

## Critérios de aceitação

- [ ] Componentes reutilizáveis não encerram o processo.
- [ ] Todo caminho de falha importante tem teste automatizado.
- [ ] O erro é impresso uma vez, com componente e etapa identificáveis.
- [ ] Recursos/leases são liberados e a integridade do estado é preservada.
- [ ] O CI recebe status não zero em caso de falha.
- [ ] Uma falha de tarefa não interrompe tarefas independentes quando a continuidade for segura.
