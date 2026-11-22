# Contribuindo

A Brain Artificial (BA) é distribuída sob **GNU GPL versão 3, somente — GPL-3.0-only**. Consulte [LICENSE](LICENSE) e [docs/LICENSING.md](docs/LICENSING.md).

## Fluxo

1. Discuta mudanças arquiteturais relevantes em uma issue.
2. Crie uma branch de trabalho.
3. Mantenha cada alteração focada.
4. Inclua testes para comportamento novo ou corrigido.
5. Atualize contratos e documentação quando necessário.
6. Abra Pull Request com motivação, escopo, testes, limitações e origem de todo o material incluído.

Não envie alterações diretamente para main sem revisão.

## Licenciamento de contribuições

- Contribuições aceitas para integração ao projeto devem poder ser distribuídas sob **GPL-3.0-only**.
- Ao submeter código, documentação ou outros materiais para inclusão, o contribuinte declara que tem autoridade para disponibilizá-los sob GPL-3.0-only e autoriza sua distribuição segundo essa licença.
- O contribuinte mantém os direitos autorais sobre sua contribuição; não é exigida cessão geral de titularidade ao mantenedor.
- Preserve avisos de autoria e licenças existentes. Não remova notices de terceiros.
- Não envie código, documentação, modelos, imagens, fontes, datasets ou outros ativos sem comprovar que você tem direito de submetê-los sob os termos aplicáveis.
- Dependências, trechos de código e ativos de terceiros precisam ser identificados e acompanhados de suas licenças e avisos obrigatórios.
- Não inclua pesos de modelos, datasets, conteúdo de usuário ou plugins de terceiros como se fossem propriedade do projeto.
- Material com licença incompatível ou desconhecida deve ficar fora da distribuição até revisão.

## Padrões técnicos

- Python 3.11 ou superior, quando aplicável.
- Rust com MSRV declarada no manifesto do crate.
- Tipagem em interfaces públicas.
- Erros explícitos; não ocultar falhas de backend/rede.
- Não registrar credenciais ou tokens.
- Não declarar capacidade como implementada antes de existir código e teste.
- Justificar dependências novas e informar a respectiva licença.
- Manter o inventário de licenças e avisos de terceiros atualizado.

## Verificações

Para o BA Core:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
```

Para componentes Python, quando presentes:

```bash
python -m pytest
ruff check .
```

Mudanças de rede exigem revisão de segurança. Descoberta de peers nunca concede autorização implícita.
