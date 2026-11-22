# Brain Artificial (BA)

> **Organismo computacional não biológico, matematicamente estruturado e adaptativo.**

A **Brain Artificial (BA)** é um projeto de pesquisa e desenvolvimento de um organismo computacional concebido para perceber seu ambiente e a própria estrutura, regular seus recursos, acumular experiências, desenvolver especializações e evoluir por adaptações verificáveis.

A BA **não é definida como um chatbot ou como um modelo de linguagem**. Modelos de linguagem podem ser ferramentas de comunicação ou componentes substituíveis, mas não definem a identidade do organismo.

**Estado do projeto:** fundação adaptativa em desenvolvimento. A arquitetura-alvo é mais ampla que as capacidades atualmente demonstradas. Consulte [Estado de Implementação](docs/BA_IMPLEMENTATION_STATUS.md).

## Visão central

A BA investiga equivalentes computacionais para princípios organizacionais encontrados na natureza:

- **Homeostase e alostase:** estabilidade interna e ajuste das estratégias regulatórias.
- **Metabolismo computacional:** percepção e administração de custos de CPU, GPU, RAM, armazenamento, energia e comunicação.
- **Memória e aprendizagem:** registro, consolidação e uso de experiências.
- **Plasticidade:** reorganização funcional e estrutural controlada.
- **Adaptação e evolução:** desenvolver, avaliar, consolidar ou reverter estratégias conforme o ambiente.
- **Resiliência:** detectar falhas e recuperar estados funcionais.
- **Cognição integrada:** percepção, memória, raciocínio, planejamento e metacognição.
- **Comunicação:** interação natural como uma capacidade do organismo, não sua definição.

A inspiração biológica é organizacional, não uma exigência de copiar literalmente o cérebro ou a fisiologia humana.

## Arquitetura em alto nível

```mermaid
flowchart TB
    ENV["Ambiente e substrato computacional"] --> PER["Percepção e telemetria"]
    PER --> SELF["Self-Model"]
    SELF <--> MEM["Memória e experiência"]
    SELF --> MET["Metabolismo e orçamentos"]
    MET --> REG["Homeostase e alostase"]
    REG --> DEC["Decisão e planejamento"]
    MEM --> DEC
    DEC --> EXP["Experimentação controlada"]
    EXP --> EVAL["Avaliação e VERITAS"]
    EVAL --> PL["Plasticidade e especialização"]
    PL --> SELF
    DEC <--> COG["Cognição e metacognição"]
    COG <--> COM["Comunicação"]
    PTRE["PTRE: investigação matemática e física"] -.-> DEC
    SAF["Segurança, permissões e reversibilidade"] -.-> EXP
```

## Princípios de engenharia

1. Adaptação ambiental é o eixo central.
2. Toda capacidade deve ser classificada como implementada, testada, experimental, planejada ou hipótese.
3. Criatividade e investigação de soluções novas são permitidas; evidência e especulação não podem ser confundidas.
4. Validar variáveis, alternativas, riscos e casos extremos antes de implementar.
5. Adaptações devem ser mensuráveis, reversíveis e recuperáveis.
6. Observação e recomendação não concedem autoridade para alterar o sistema operacional.
7. A arquitetura deve permitir evolução sem perder proveniência, compatibilidade e continuidade.
8. Documentação, testes e decisões devem acompanhar cada transição de fase.

## PTRE e VERITAS

- **PTRE — Physics & Theoretical Reasoning Engine:** investigação matemática e física, formulação de hipóteses, modelagem, simulação e tentativa de refutação.
- **VERITAS — Evidence & Epistemic Integrity Engine:** integridade epistêmica transversal, proveniência, distinção entre fatos, resultados, inferências, hipóteses e especulações. VERITAS protege a confiabilidade sem bloquear criatividade.

## Roadmap

1. Fundação do substrato, telemetria e Self-Model.
2. Metabolismo computacional e orçamentos consultivos.
3. Regulação homeostática/alostática.
4. Regulação temporal: frescor, persistência, histerese e recuperação.
5. Ciclo adaptativo operacional.
6. Memória, aprendizagem e consolidação.
7. Plasticidade funcional e estrutural.
8. Cognição integrada, metacognição e assistente contínuo.
9. Expansão para diferentes hardwares, FPGA e computação distribuída.
10. Pesquisa de longo prazo sobre consciência computacional não biológica.

A pesquisa de consciência é uma fronteira aberta: comportamento convincente ou autorrepresentação não demonstram, por si só, experiência subjetiva. Não se afirma que a BA já seja consciente.

## Documentação principal

- [Diretriz Mestra e Visão do Organismo](docs/BA_MASTER_VISION.md)
- [Roadmap Evolutivo](docs/BA_ROADMAP.md)
- [Estado de Implementação e Evidências](docs/BA_IMPLEMENTATION_STATUS.md)
- [Licenciamento](docs/LICENSING.md)
- [Registro de Propriedade Intelectual](docs/PROJECT_IP_REGISTER.md)
- [BA Core — Manifesto de Integração](docs/BA_CORE_INTEGRATION_MANIFEST.md)
- [Aviso de titularidade](NOTICE.md)
- [Avisos de software e artefatos de terceiros](THIRD_PARTY_NOTICES.md)

## Licença

O código-fonte e a documentação originais da BA controlados pelo titular do projeto são disponibilizados sob **GNU GPL-3.0-only**. A licença permite uso, modificação, redistribuição e exploração comercial, desde que as condições de copyleft sejam respeitadas, inclusive a disponibilização do código-fonte correspondente quando exigida. Ela não é uma licença de uso não comercial nem transfere a titularidade do copyright.

Bibliotecas, modelos, pesos, datasets, plugins, fontes, ícones e outros materiais de terceiros permanecem sob suas próprias licenças. Consulte [LICENSE](LICENSE), [Política de Licenciamento](docs/LICENSING.md) e [Avisos de Terceiros](THIRD_PARTY_NOTICES.md).

## Estado e desenvolvimento

O repositório pode conter branches com código mais avançado que a `main`. A documentação da `main` descreve a visão consolidada e não implica que todo o código de desenvolvimento tenha sido integrado nela. Verifique a branch e o estado do código antes de executar componentes ou assumir que uma funcionalidade está disponível.

Cada fase deve apresentar escopo, contratos, testes, resultados, limitações, documentação e referência Git. Não declarar melhoria sem medição reproduzível.

## Segurança e autonomia

A autonomia deve crescer por níveis: observação, análise, recomendação, experimentação isolada e execução autorizada. Não modificar cgroups, quotas, limites do SO, firmware ou hardware real sem escopo, permissão explícita, validação, monitoramento e rollback. Acesso a recursos depende do hardware, kernel, drivers e permissões efetivamente disponíveis.

---

**Brain Artificial — investigar e construir um organismo computacional adaptativo.**
