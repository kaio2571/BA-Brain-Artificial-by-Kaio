# Licenciamento e propriedade intelectual da BA

**Projeto:** Brain Artificial (BA)  
**Titular que concede a licença para materiais originais sob seu controle:** K410Sh4  
**Licença padrão:** GNU General Public License, versão 3 somente  
**Identificador SPDX:** GPL-3.0-only

Este documento descreve o escopo pretendido da licença do projeto. Não é aconselhamento jurídico e não substitui a verificação da titularidade de cada contribuição ou ativo.

## 1. Licença dos materiais originais

Salvo aviso específico em contrário, os materiais originais da BA cujos direitos autorais são controlados por K410Sh4 são licenciados sob **GNU GPL-3.0-only**, incluindo código-fonte, documentação, especificações, contratos, schemas, diagramas, testes, exemplos, workflows, ferramentas, benchmarks e registros de pesquisa originais presentes no projeto.

A concessão do titular abrange os materiais originais da BA sob seu controle que estejam na branch principal, no histórico do projeto e nas branches de desenvolvimento associadas. Isso não inclui material de terceiros nem contribuições de outros titulares que não tenham sido autorizadas sob GPL-3.0-only.

O arquivo [LICENSE](../LICENSE) contém o texto integral e oficial da licença. O identificador GPL-3.0-only significa que esta distribuição está sob a versão 3, sem a opção automática de versões posteriores.

## 2. Efeitos práticos da GPL-3.0-only

A GPL é uma licença copyleft de software livre. Ela permite executar, estudar, modificar, copiar, redistribuir e explorar comercialmente os materiais cobertos, respeitadas suas condições.

Em particular, ao transmitir/distribuir versões cobertas ou derivadas, quem redistribui deve cumprir as condições da GPL, incluindo preservar notices, fornecer uma cópia da licença, identificar modificações e disponibilizar o código-fonte correspondente quando exigido. Obras derivadas cobertas devem permanecer sob GPL-3.0-only. Alterações mantidas exclusivamente em privado não criam, por si só, obrigação de publicação.

A GPL não é uma licença de uso não comercial, não permite proibir concorrentes de usar o código sob seus termos e não transfere a titularidade do copyright. Não serão adicionadas restrições extras de campo de uso, comercialização, modificação ou redistribuição.

## 3. Materiais excluídos e licenças separadas

A licença da BA não substitui nem relicencia automaticamente:

- Python, Rust, compiladores, runtimes, bibliotecas e ferramentas de terceiros;
- PySide6, Qt, Shiboken e módulos Qt específicos;
- Ollama ou outros servidores externos;
- modelos, pesos, tokenizers, adapters, datasets e corpora;
- fontes, ícones, imagens, marcas e documentos de terceiros;
- plugins, pacotes e workflows criados por terceiros;
- conversas, prompts, documentos e dados fornecidos por usuários;
- contribuições de titulares externos que não tenham sido autorizadas sob GPL-3.0-only.

Cada titular conserva os direitos sobre seu próprio material. A agregação de obras independentes não estende automaticamente a GPL aos componentes independentes; combinações e obras derivadas devem ser analisadas conforme a licença aplicável.

## 4. NeuralPlugin e NeuralInjector

Um pacote .neuralinjector pode conter código, modelos, adapters, datasets, plugins e outros ativos de titulares diferentes. O formato do pacote e o NIP não transferem a titularidade nem substituem a licença de seu conteúdo.

Cada artefato empacotado deve declarar titular/origem, versão, hash, licença, atribuições e restrições de redistribuição. Conteúdo sem licença verificável deve ser tratado como não redistribuível até esclarecimento.

## 5. Dependências, Qt e artefatos

[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) registra dependências diretas conhecidas, mas não é um SBOM completo e não certifica dependências transitivas ou versões resolvidas.

Antes de distribuir builds:
1. Fixar versões e preservar lockfiles.
2. Gerar SBOM completo, incluindo dependências transitivas.
3. Inspecionar metadados e textos integrais de licença dos artefatos resolvidos.
4. Revisar individualmente os módulos Qt efetivamente usados e o modo de empacotamento.
5. Revisar model cards e licenças de modelos, pesos, adapters, tokenizers e datasets.
6. Incluir atribuições, notices e fontes correspondentes exigidos.
7. Bloquear a distribuição de itens com licença desconhecida ou incompatível.

A edição Community do Qt contém módulos sob LGPL e GPL, e a licença depende do módulo e do empacotamento. Não presumir que todos os módulos Qt/PySide6 usem a mesma licença. O software Ollama não licencia os pesos servidos por ele.

## 6. Contribuições

Contribuições aceitas para integração devem ser disponibilizadas sob GPL-3.0-only. O contribuinte mantém o copyright de sua contribuição e declara que tem autoridade para licenciá-la nesses termos. Não há cessão geral de titularidade exigida por este projeto.

Issues, forks ou Pull Requests não autorizam a incorporação de conteúdo de terceiros sem os direitos necessários. Consulte [CONTRIBUTING.md](../CONTRIBUTING.md).

## 7. Branches históricas e migração

Avisos antigos LicenseRef-AILocal-Universal-Proprietary podem permanecer em branches e Pull Requests ainda não sincronizados. Para os materiais originais efetivamente controlados por K410Sh4, a concessão GPL-3.0-only deste projeto substitui a política proprietária anterior.

Antes de integrar branches antigas, normalize os cabeçalhos SPDX e os metadados dos manifestos para GPL-3.0-only, verifique a proveniência de contribuições externas e mantenha os avisos de terceiros. Um cabeçalho antigo não autoriza relicenciar material de terceiros.

## 8. Limites de propriedade intelectual

A licença de copyright não registra nem concede automaticamente marcas. A GPLv3 contém os termos próprios de concessão de patentes da seção 11; nenhum direito de patente além do que o próprio texto da GPL estabelece é afirmado aqui. Ideias abstratas, métodos e itens de roadmap não são declarados como software implementado apenas por constarem da documentação.

Para cessões formais, marcas, patentes, distribuição internacional ou disputas de titularidade, obtenha revisão jurídica especializada.
