# HOLO Archiver

Arquivador local e offline em desenvolvimento. O protótipo v0.3 empacota arquivos e pastas em cápsulas RaptorQ com verificação BLAKE3. Ele divide os arquivos com FastCDC, registra blocos repetidos uma vez e usa Zstd quando reduz o payload. A listagem e a extração seletiva usam o manifesto interno. A CLI também verifica, repara e resgata arquivos após danos.

## Rodar a CLI

Com Rust e Cargo instalados, a primeira compilação busca as dependências. O binário roda offline.

```powershell
cargo build --locked
cargo run --locked -- pack Documentos exemplo.holo
cargo run --locked -- list exemplo.holo
cargo run --locked -- extract exemplo.holo "notas.txt" notas.recuperadas.txt
cargo run --locked -- unpack exemplo.holo Documentos.recuperados
cargo run --locked -- verify exemplo.holo
cargo run --locked -- heal exemplo.holo exemplo.reparado.holo
cargo run --locked -- salvage exemplo.holo Documentos.resgatados
cargo test --locked
```

Use em extract o caminho exibido por list, com barras entre os componentes. Para uma pasta, unpack cria um diretório com o conteúdo arquivado. Para um arquivo único, unpack grava no caminho de arquivo indicado. Os comandos de gravação exigem um caminho de saída novo. A CLI lê a v0.2. O comando unpack também recupera arquivos experimentais v0.1.

- [Roadmap até a versão 1.0.0](docs/roadmap.md)
- [Especificação HOLO 0.3 e matriz de recuperação](docs/format-v0.3.md)
- [Especificação experimental HOLO 0.2](docs/format-v0.2.md)
- [Especificação experimental HOLO 0.1](docs/format-v0.1.md)
