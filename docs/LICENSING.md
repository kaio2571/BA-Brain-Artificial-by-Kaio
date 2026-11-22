# Licenciamento e propriedade intelectual da BA

**Projeto:** Brain Artificial by Kaio  
**Titular público identificado no repositório:** K410Sh4  
**Copyright:** © 2026 K410Sh4. Todos os direitos reservados.  
**Identificador SPDX:** `LicenseRef-AILocal-Universal-Proprietary`

Este documento é um aviso de política do repositório, não aconselhamento jurídico.

## 1. Materiais originais

Os materiais originais da BA são proprietários e todos os direitos são reservados, conforme o arquivo raiz `LICENSE`. Isso inclui somente expressões originais efetivamente presentes no repositório e pertencentes ao titular: código, documentação, especificações, contratos, schemas, diagramas, testes, exemplos e ferramentas próprias.

Famílias abrangidas quando presentes:
- BA Core e sua arquitetura desenvolvimental;
- K.BA e contratos/runtime originais;
- ACCA, NAPA e NeSA;
- Cognitive Core, Validation Layer e traces;
- NeuralModel Hub e Adaptive Resource Manager originais;
- Neural Elastic Execution;
- NeuralMap, NeuralPlugin, NeuralInjector e NIP;
- NeuralDNA, NeuralStem, homeostase, plasticidade e pesquisa de sono computacional;
- ferramentas de pesquisa, benchmarks e documentação originais.

A lista não afirma que todos os componentes estejam implementados. Uma ideia, nome ou item de roadmap não é por si só uma implementação protegida.

## 2. O que não está coberto

A licença proprietária da BA não se estende automaticamente a:
- linguagens, compiladores, runtimes e bibliotecas de terceiros;
- Python, Rust, PySide6/Qt, Shiboken, HTTPX, serde, serde_json, Ollama e ferramentas externas;
- modelos, pesos, tokenizers, adaptadores, datasets e corpora;
- fontes, ícones, imagens, marcas e documentos de terceiros;
- plugins, pacotes e workflows criados por terceiros;
- documentos, conversas, prompts e dados fornecidos por usuários.

Cada componente mantém a licença ou termos de seu próprio titular. A integração não altera essa licença.

## 3. NeuralPlugin e NeuralInjector

O código e a especificação originais do gerenciador/formato podem ser proprietários. Entretanto, um pacote `.neuralinjector` pode conter artefatos de vários titulares. Cada plugin, modelo, adapter, dataset, regra ou recurso empacotado precisa declarar:
- titular/origem;
- versão e hash;
- licença e URL/arquivo de termos;
- atribuições e restrições de redistribuição;
- permissões de uso comercial, modificação e derivação, quando aplicável.

A licença do container não substitui a licença de seu conteúdo. Conteúdo sem licença verificável deve ser tratado como **não redistribuível** até esclarecimento.

## 4. Dependências de terceiros

A tabela em `THIRD_PARTY_NOTICES.md` registra dependências diretas conhecidas na linha de integração examinada. Não é SBOM completo. As faixas declaradas não determinam a licença exata de cada wheel, módulo ou dependência transitiva.

Antes de distribuição:
1. fixar versões e preservar lockfiles;
2. gerar SBOM com dependências transitivas;
3. inspecionar metadados e textos de licença dos artefatos resolvidos;
4. verificar módulos Qt e obrigações LGPL/GPL ou licença comercial;
5. auditar modelos, pesos, tokenizers, datasets e plugins individualmente;
6. incluir notices, atribuições e fontes/relinking materials quando exigidos;
7. bloquear distribuição se os termos forem incompatíveis ou desconhecidos.

## 5. Qt / PySide6

Qt for Python pode ter componentes e modalidades LGPL/GPL e comerciais. Não se deve presumir que todos os módulos ou formas de empacotamento tenham os mesmos termos. Aplicação proprietária pode ser compatível com determinadas modalidades LGPL somente se todas as condições aplicáveis forem cumpridas. Distribuição estática, executáveis congelados e módulos GPL exigem análise específica.

## 6. Modelos e Ollama

A licença do software Ollama não licencia os pesos servidos por ele. Cada modelo tem seu próprio model card, licença, política de uso aceitável e restrições. O mesmo vale para tokenizers, adapters e datasets. Registrar o artefato exato, versão, origem, hash e licença antes de download, empacotamento ou distribuição.

## 7. Contribuições

Contribuições externas só podem ser incorporadas segundo autorização e acordo escritos compatíveis com a licença proprietária. Issues, forks ou pull requests não transferem automaticamente titularidade.

## 8. Limites do aviso

Este arquivo não registra marca, patente ou programa de computador. Também não substitui análise jurídica de titularidade, contratos, distribuição internacional ou obrigações legais. Para atos formais, o titular deve usar identificação civil/empresarial adequada e obter revisão profissional.
