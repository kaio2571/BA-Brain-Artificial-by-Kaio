# Avisos de software, ferramentas e artefatos de terceiros

Este inventário registra dependências diretas declaradas na linha de integração documental examinada. Não é um SBOM completo e não certifica dependências transitivas. As versões declaradas são faixas; confirme os artefatos resolvidos e seus textos de licença antes de distribuir.

## Runtime e plataforma

| Componente | Uso | Licença / termos | Observação |
|---|---|---|---|
| Python | Runtime Python 3.11+ | PSF-2.0 | Interpretador externo |
| PySide6 / Qt for Python | Interface desktop | LGPL/GPL por componentes/modalidade; opção comercial | Verificar wheel, módulos Qt e forma de empacotamento |
| Shiboken6 / Qt libraries | Binding/runtime Qt | Depende do componente e modalidade Qt | Preservar notices exatos |
| HTTPX | Cliente HTTP | BSD-3-Clause | Dependência externa |
| pypdf (extra documents) | Extração de texto PDF | BSD-3-Clause | Extra opcional; verificar versão resolvida |
| Ollama | Servidor/API de inferência local | MIT para o software Ollama | Não licencia modelos/pesos servidos |

## Rust

| Componente | Uso | Licença |
|---|---|---|
| serde | Serialização/desserialização | MIT OR Apache-2.0 |
| serde_json | JSON | MIT OR Apache-2.0 |

A lista Rust é a declarada na linha de integração examinada. Confirmar versões, dependências transitivas e textos efetivos via Cargo metadata/lockfile antes de release.

## Desenvolvimento e build

| Componente | Uso | Licença |
|---|---|---|
| pytest | Testes | MIT |
| pytest-asyncio | Testes assíncronos | Apache-2.0 |
| Ruff | Lint e formatação | MIT |
| setuptools | Build Python | MIT |
| wheel | Build Python | MIT |

## Modelos, pesos, tokenizers e datasets

Cada modelo e versão tem termos próprios. Ollama é o servidor, não o titular de todos os pesos. Verifique model card, licença, uso comercial, redistribuição, atribuição e política de uso aceitável de cada artefato. Adapters, tokenizers e datasets também exigem revisão independente.

Nenhum exemplo de nome de modelo concede direitos sobre seus pesos. Artefato sem licença verificável não deve ser redistribuído.

## Qt / PySide6: atenção de distribuição

Não presumir que todos os módulos Qt estejam sob a mesma licença. A modalidade LGPL pode permitir aplicação proprietária somente quando as condições aplicáveis forem cumpridas, incluindo requisitos de notices, acesso ao código da biblioteca e possibilidade de substituição/relinking, conforme o caso. Componentes GPL, linking estático e empacotamento frozen precisam de análise específica. Alternativamente, avaliar licença comercial Qt.

## Checklist antes de distribuir

1. Fixar versões exatas e manter lockfiles.
2. Gerar SBOM completo, incluindo dependências transitivas.
3. Inspecionar metadados e textos integrais de licença dos artefatos resolvidos.
4. Revisar os módulos Qt efetivamente distribuídos.
5. Revisar licenças e model cards de modelos, adapters, tokenizers e datasets.
6. Incluir atribuições, notices e materiais correspondentes exigidos.
7. Bloquear distribuição de itens com licença desconhecida ou incompatível.

## Referências oficiais/projetos

- Python: https://docs.python.org/3/license.html
- Qt for Python: https://doc.qt.io/qtforpython-6/licenses.html
- Qt LGPL obligations: https://www.qt.io/development/open-source-lgpl-obligations
- HTTPX: https://github.com/encode/httpx
- pypdf: https://github.com/py-pdf/pypdf
- Ollama: https://github.com/ollama/ollama
- pytest: https://github.com/pytest-dev/pytest
- pytest-asyncio: https://github.com/pytest-dev/pytest-asyncio
- Ruff: https://github.com/astral-sh/ruff
- setuptools: https://github.com/pypa/setuptools
- wheel: https://github.com/pypa/wheel
- serde: https://github.com/serde-rs/serde
- serde_json: https://github.com/serde-rs/json

Este inventário deve ser atualizado quando dependências, versões, módulos ou conteúdo distribuído mudarem.
