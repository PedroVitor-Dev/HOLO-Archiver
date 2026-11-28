# HOLO Archiver

Arquivador local e offline em desenvolvimento. A prova de conceito v0.1 empacota um arquivo de até 256 KiB em cápsulas RaptorQ com verificação BLAKE3 e recupera o conteúdo quando há símbolos válidos suficientes. A versão experimental armazena os bytes sem compressão.

## Rodar a CLI

Com Rust e Cargo instalados, a primeira compilação busca as dependências. O binário roda offline.

```powershell
cargo build --locked
cargo run --locked -- pack README.md exemplo.holo
cargo run --locked -- unpack exemplo.holo README.recuperado.md
cargo test --locked
```

A CLI exige um caminho de saída novo. O teste automatizado de corrupção sobrescreve 20% dos bytes do contêiner em cápsulas contíguas e verifica a restauração integral da amostra.

- [Roadmap até a versão 1.0.0](docs/roadmap.md)
- [Especificação experimental do formato HOLO 0.1](docs/format-v0.1.md)
