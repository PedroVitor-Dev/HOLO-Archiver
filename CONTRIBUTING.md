# Contribuição

## Validar alterações

Execute a partir da raiz do repositório:

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bin holo
cargo test --release --locked
```

A matriz Rust executa essas verificações em Windows x64, Linux x64 e macOS ARM64. Cada plataforma gera fixtures que as três plataformas verificam e restauram byte a byte. A CLI de release também verifica cada fixture indexada e executa uma consulta semântica. A matriz informa a arquitetura do toolchain e as plataformas testadas. Os requisitos mínimos de instalação seguem em avaliação. [Workflow](.github/workflows/stage5-compatibility.yml)
Para alterações em recuperação, rode também a matriz documentada na [especificação v0.3](docs/format-v0.3.md). Para mudanças de compactação ou desempenho, registre corpus, perfil, versão do comparador, tamanho final, tempo, memória e verificação dos bytes restaurados. As metas e condições de comparação ficam no [roadmap](docs/roadmap.md).

## Registrar mudanças

- Atualize o [manual da CLI](docs/cli.md) quando mudarem comandos, argumentos ou códigos de saída.
- Registre mudanças relevantes para quem usa o produto no [histórico](CHANGELOG.md).
- Atualize a especificação e a compatibilidade quando mudarem campos, limites, algoritmos ou leitura de arquivos existentes.
- Documente mudanças de arquitetura e produto no [registro de decisões](docs/decisions.md), com o motivo e as condições para rever a escolha.

Use commits focados, com mensagens em inglês no padrão Conventional Commits, como `docs: describe archive recovery limits`. Para este projeto, o mantenedor decide quando enviar os commits ao GitHub.
