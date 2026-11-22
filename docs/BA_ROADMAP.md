# BA — Roadmap Evolutivo

**Status:** roadmap arquitetural; fases futuras são objetivos, não funcionalidades concluídas.  
**Documento complementar:** [Diretriz Mestra e Visão do Organismo](BA_MASTER_VISION.md).

## Princípio de execução

Priorizar fundamentos integrados, observáveis e reversíveis. Cada fase precisa de contratos, testes determinísticos, evidências, documentação e critérios de saída. Fases podem se sobrepor quando isso não comprometer a integridade dos contratos.

## Linha de desenvolvimento

| Etapa | Objetivo | Critério de saída |
|---|---|---|
| Fundação do substrato | Telemetria, topologia, Self-Model e proveniência | Observações validadas, limites e incertezas explícitos |
| Metabolismo computacional | Orçamentos consultivos e custos de recursos | Cálculos reproduzíveis e sem intervenção implícita no SO |
| Regulação alostática | Feedback de recursos integrado ao controlador alostático | Escalas e estados validados, atomicidade e regressões cobertas |
| Regulação temporal | Frescor, sequência, persistência, histerese e recuperação gradual | Testes determinísticos de relógios, replay e transições |
| Ciclo adaptativo operacional | Percepção → modelo interno → decisão → ação autorizada → avaliação | Ciclo integrado, observável, limitado e reversível |
| Memória e aprendizagem | Memória episódica, semântica e consolidação | Retenção, recuperação, proveniência e avaliação de aprendizagem |
| Plasticidade funcional | Criação e especialização controlada de estratégias/componentes | Benefício demonstrado, rollback e isolamento |
| Plasticidade estrutural | Reorganização de estruturas internas | Migração segura, compatibilidade, recuperação e avaliação |
| Cognição integrada | Atenção, planejamento, metacognição e integração global | Avaliações reproduzíveis de capacidades integradas |
| Assistente contínuo | Comunicação natural, continuidade e interação contextual | Persistência e qualidade conversacional demonstradas sem confundir interface com organismo |
| Expansão do substrato | CPU/GPU/storage/rede/FPGA e múltiplos nós | Adaptadores validados por plataforma e políticas de segurança |
| Pesquisa de consciência computacional | Investigar teorias e critérios de consciência não biológica | Hipóteses, protocolos e resultados publicados internamente sem alegações não demonstradas |

## Próxima etapa técnica: regulação temporal e integridade do feedback — Phase 5.3

### Objetivo

Garantir que a BA só utilize observações temporalmente válidas, que calcule intervalos de adaptação a partir de relógios com semântica conhecida e que preserve a origem temporal das decisões.

Esta etapa é uma dependência do ciclo adaptativo integrado. Não é um novo benchmark independente nem um subsistema de gerenciamento de hardware.

### Auditoria do estado atual

O código atual já preserva `clock_domain`, `monotonic_ticks`, `resolution_ns` e `freshness_limit_ms`, mas ainda há lacunas:

- Providers Linux usam `Instant` com origem local por provider e nomes de clock domain constantes.
- `monotonic_ticks` é preenchido com `Duration::as_nanos()`, mas a unidade não está formalizada no contrato.
- Alguns providers fixam `resolution_ns = Some(1)` sem consultar a resolução real; outros não informam resolução.
- Os providers Linux atuais deixam `freshness_limit_ms = None`.
- A validação rejeita campos inválidos e reconhece o status explícito `Stale`, mas não calcula a idade da observação em relação a um instante atual compatível.
- `AllostasisSystem` recebe `dt` do chamador; ainda não deriva nem valida o intervalo a partir de uma fonte temporal.

Essas limitações impedem tratar a telemetria atual como um fluxo temporal contínuo confiável sem uma camada adicional.

### Decisão de clocks para Linux

A BA deve utilizar relógios conforme a semântica exigida, não escolher um único relógio para todos os propósitos.

| Fonte | Uso pretendido | Semântica relevante |
|---|---|---|
| `CLOCK_BOOTTIME` | Frescor de observações e idade de dados | Monotônico e inclui tempo de suspensão |
| `CLOCK_MONOTONIC` | Intervalos do ciclo de controle ativo | Monotônico, não inclui suspensão |
| `CLOCK_MONOTONIC_RAW` | Benchmarks e medições que precisem evitar ajustes de frequência | Tempo bruto, não ajustado por NTP; não inclui suspensão |
| `CLOCK_REALTIME` / RTC | Horário civil e registro humano | Pode sofrer saltos; não usar para duração ou frescor |

Referência: [Linux clock_gettime(2)](https://www.man7.org/linux/man-pages/man2/clock_gettime.2.html).

Decisões de implementação:

1. Usar `CLOCK_BOOTTIME` para idade de telemetria quando disponível, para que uma suspensão do computador conte como tempo decorrido e possa tornar amostras antigas.
2. Usar `CLOCK_MONOTONIC` para calcular `dt` de um passo ativo do controlador. Após retomada, não aplicar de uma só vez um intervalo acumulado durante suspensão.
3. Reservar `CLOCK_MONOTONIC_RAW` para medições específicas em que a ausência de ajustes de frequência seja relevante; não torná-lo o relógio geral da BA.
4. Consultar a resolução real com `clock_getres`; não assumir resolução de 1 ns.
5. Formalizar `monotonic_ticks` em nanossegundos. `resolution_ns` descreve a resolução medida, não o fator de conversão dos ticks.
6. Identificar o domínio por fonte e época de boot, por exemplo incluindo o Linux boot ID. Não reutilizar um identificador constante se a origem dos ticks reinicia com o processo.
7. Providers que não compartilhem uma fonte temporal comparável devem manter domínios distintos. Nunca comparar ticks de domínios diferentes sem uma correlação validada.
8. Em plataformas sem equivalente a `CLOCK_BOOTTIME`, declarar a semântica de suspensão e falhar conservadoramente quando a idade não puder ser determinada.

### Contratos a desenvolver

**TemporalReference**
- clock domain e época;
- tick atual em nanossegundos;
- resolução medida;
- fonte e semântica de suspensão.

**TemporalAssessment**
- Fresh;
- Stale;
- Unknown;
- ClockDomainMismatch;
- FutureSample;
- ClockRegression;
- ReplayOrEpochMismatch;
- MissingFreshnessPolicy.

**FreshnessPolicy**
- limite máximo por métrica/provider;
- exigência de limite explícito para métricas críticas;
- comportamento fail-closed quando o limite ou a referência temporal estiverem ausentes.

**TemporalStep**
- `dt` calculado em domínio compatível;
- detecção de passo nulo, regressão e intervalo excessivo;
- rejeição de catch-up abrupto após suspensão;
- limite máximo por passo, sem ocultar lacunas temporais.

### Regulação, persistência e recuperação

A regulação de recursos deverá considerar:
- persistência da pressão antes de mudar de estado;
- limiares diferentes para entrar e sair de Pressure/Scarcity;
- histerese para evitar oscilação por ruído;
- redução imediata e conservadora diante de evidência inválida;
- recuperação gradual quando a evidência voltar a ser confiável;
- histórico do estado anterior, estado candidato e duração da condição;
- preservação de proveniência, política e avaliação temporal no relatório alostático.

A camada temporal não deve converter bytes em energia nem misturar unidades incompatíveis. Ela qualifica o tempo e a validade das evidências utilizadas pelos reguladores.

### Matriz mínima de testes

- amostra fresca e amostra expirada no mesmo domínio;
- timestamp futuro;
- regressão de contador monotônico;
- ticks iguais e resolução insuficiente;
- clock domain incompatível;
- mudança de boot ID/época e replay de snapshot antigo;
- limite de frescor ausente para métrica crítica;
- overflow na conversão de milissegundos para nanossegundos;
- suspensão/retomada e intervalo excessivo;
- pressão intermitente que não deve ativar adaptação;
- pressão persistente que deve ativar adaptação;
- recuperação com histerese e rampa gradual;
- Unknown/Stale bloqueando a adaptação opcional;
- falha em região posterior preservando atomicidade do sistema;
- relatório preservando a origem e o instante do feedback utilizado.

### Critérios de saída

A Phase 5.3 só estará validada quando:

1. a semântica de ticks, resolução e época estiver formalizada;
2. a idade real das observações for calculada em domínio compatível;
3. providers críticos tiverem política explícita de frescor;
4. suspensão, retomada, replay e regressão forem testados;
5. histerese, persistência e recuperação gradual forem reproduzíveis;
6. o relatório alostático preservar proveniência e decisão temporal;
7. CI e testes Linux no ambiente-alvo passarem;
8. nenhuma alteração de SO, cgroup, scheduler, firmware ou hardware ocorrer implicitamente.

### Integração após a regulação temporal

Validar um ciclo controlado e observável:

`Telemetria → Self-Model → Orçamento → Feedback → Regulador Temporal → Allostasis → Relatório → Memória de Experiência`

Inicialmente, o ciclo será explícito e acionado pelo chamador, sem daemon autônomo ou enforcement. A promoção para execução contínua exigirá critérios próprios de segurança, observabilidade e recuperação.

O benchmark será implementado como cenários, fixtures, replay e testes dentro da infraestrutura BA Core existente. Não criar um laboratório paralelo que duplique a arquitetura do organismo.

## Critérios de saída para cada fase

- especificação matemática e contratos antes de implementação;
- análise de variáveis, casos extremos e alternativas;
- testes unitários e integrados determinísticos;
- benchmarks quando houver alegação de desempenho;
- Clippy/format/lints e verificações de regressão pertinentes;
- nenhum efeito externo sem autorização;
- documentação e status sincronizados;
- commit e revisão identificáveis.

## Não objetivos implícitos

O roadmap não autoriza:
- escrita automática em cgroups ou outros controles do SO;
- execução privilegiada sem consentimento;
- alteração física de silício por software convencional;
- alegações de consciência subjetiva;
- autonomia irrestrita;
- promoção de protótipos a capacidades estáveis sem validação.
