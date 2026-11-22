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

## Próxima etapa técnica: regulação temporal

A próxima etapa proposta após o feedback alostático é um regulador temporal independente, inicialmente advisory-only.

Pipeline conceitual:

```mermaid
flowchart TD
    A["Telemetria"] --> B["Self-Model"]
    B --> C["Orçamento de recursos"]
    C --> D["Feedback alostático"]
    D --> E["Regulador temporal"]
    E --> F["Allostasis"]
    F --> G["Avaliação de adaptação"]
    G --> B
```

Escopo inicial:
- auditar proveniência e domínios temporais;
- validar monotonicidade, sequência e frescor;
- rejeitar replay e timestamps incompatíveis;
- avaliar persistência antes de transições;
- implementar histerese e recuperação gradual;
- falhar de forma conservadora quando evidência for insuficiente;
- não misturar contagem de bytes com energia ou grandezas diferentes;
- não alterar quotas, limites ou configurações do sistema operacional.

## Arquitetura temporal: decisão sobre clocks

A BA não deve depender de um único oscilador físico nem assumir que clock de CPU, GPU e relógio do SO são diretamente comparáveis.

Estratégia:
1. utilizar um relógio monotônico do sistema operacional como referência prática inicial;
2. avaliar CLOCK_MONOTONIC e CLOCK_MONOTONIC_RAW conforme o requisito e a semântica do kernel;
3. observar fontes de hardware (por exemplo TSC, HPET e contadores de dispositivos) somente por interfaces suportadas e após validar estabilidade, resolução e domínio;
4. manter clock_domain, proveniência, resolução e regras de conversão explícitas;
5. nunca comparar timestamps de domínios diferentes sem correlação validada;
6. tratar RTC como horário civil, não como referência principal de duração;
7. registrar deriva, descontinuidade, suspensão/retomada e troca de fonte quando detectáveis.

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
