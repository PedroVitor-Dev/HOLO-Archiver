<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="Logo do HOLO Archiver" src="assets/logo/Logo%20preto%20SF.png" width="160" height="160">
</picture>

# HOLO Archiver

Arquivador local e offline para empacotar, explorar e recuperar arquivos `.holo`. O projeto quer combinar compactação lossless competitiva com o WinRAR, visualização sob demanda e integração com o sistema operacional.

A versão **1.1.2** inclui compactação, prévia sob demanda, busca textual, busca semântica offline com índice opcional, extração seletiva, verificação, reparo e resgate. Usa FastCDC, BLAKE3, grupos RaptorQ de até 2 MiB com proteção escolhível, delta entre blocos parecidos, Zstd e um codec aritmético com preditor estatístico. Aceita dicionários Zstd locais em formato .hdict. O [HOLO Studio para Windows](docs/studio.md) abre um `.holo` como uma pasta, com barra de ferramentas, lista em colunas, árvore, prévia, busca e temas claro e escuro. Também compacta, extrai, verifica, repara e resgata arquivos. No Explorador de Arquivos, oferece **Compactar com HOLO**, **Extrair aqui** e **Extrair para nova pasta**. O instalador `HOLO-Studio-Setup.exe` instala por usuário, sem pedir permissão de administrador. O `pack` grava o formato 0.7 com proteção normal, de cerca de 10%; `--format 0.5` grava o formato da 1.0. A série 1.x lê e recupera os arquivos 0.5 e 0.6, e a 1.1 também os 0.7. [Contrato de compatibilidade](docs/release-format.md) · [Roadmap](docs/roadmap.md)

![HOLO Studio no tema claro, com a lista de arquivos e a prévia de um documento](docs/images/studio-claro.png)

## Primeiros passos

Com Rust e Cargo instalados, execute os comandos na raiz do repositório. A primeira compilação baixa as dependências. O binário opera offline.

```powershell
cargo build --locked --release
cargo run --locked --release -- pack Documentos exemplo.holo
cargo run --locked --release -- list exemplo.holo
cargo run --locked --release -- verify exemplo.holo
```

Use uma pasta existente como entrada e um caminho novo para a saída. O [manual da CLI](docs/cli.md) cobre todos os comandos, códigos de saída e o fluxo de recuperação.

## Estado da proteção

A recuperação depende dos símbolos válidos disponíveis em cada grupo. A v0.5 foi 14,8% menor que a v0.4 na amostra sintética com oito grupos compartilhados. Na amostra sintética da v0.3, apagar 20% das cápsulas de dados permitiu recuperar 10 de 12 tentativas com perdas sorteadas e 1 de 12 com dano contíguo. O tamanho final nessa amostra foi 190.652 bytes para 92.000 bytes de dados de alta entropia. As especificações incluem cenários, sobrecarga e comandos para reproduzir os resultados. [Matriz v0.5](docs/format-v0.5.md) · [Matriz v0.3](docs/format-v0.3.md)

## Documentação

| Documento | Conteúdo |
| --- | --- |
| [Manual da CLI](docs/cli.md) | Compilar, compactar, extrair, verificar e recuperar. |
| [HOLO Studio](docs/studio.md) | Janela, temas, atalhos, comandos do Explorador, instalação e testes. |
| [Arquitetura](docs/architecture.md) | Como o formato funciona, estrutura do código e custo da proteção. |
| [Compactação estruturada](docs/structured-compression.md) | Opção de pack, codec colunar e comparativos com Zstd. [Esquemas irregulares e modo sólido](docs/schema-drift-and-solid.md) |
| [Especificação v0.7](docs/format-v0.7.md) | Regiões separadas, proteção escolhível, delta e recuperação. |
| [Especificação v0.6](docs/format-v0.6.md) | Índice opcional, modelo local e validação de relevância. |
| [Especificação v0.5](docs/format-v0.5.md) | Grupos compartilhados, leitura seletiva e reparo. |
| [Especificação v0.4](docs/format-v0.4.md) | Codecs, roteamento e formato .hdict. |
| [Especificação v0.3](docs/format-v0.3.md) | Layout de recuperação e matriz de danos. |
| [Viabilidade do modelo próprio](docs/model-evaluation.md) | Treino INT8, comparação de tamanho e velocidade e testes contra RAR. |
| [Experimentos da Etapa 5](docs/stage-5-experiments.md) | Proteção compartilhada, perfis Zstd, paralelismo e ajuste de viés. |
| [Corpus e resultados da Etapa 5](docs/stage-5-corpus-results.md) | Corpus congelado, comparação com RAR e 7-Zip e validação cruzada. |
| [Desempenho contra o RAR](docs/desempenho-contra-rar.md) | Diagnóstico, linha de base pela CLI, extração mais rápida e próximos alvos. |
| [Qualidade e desempenho](docs/stage-8-quality.md) | Matriz, benchmarks e limites medidos. |
| [Componentes e licenças](docs/components.md) | Inventário, hashes e proveniência. |
| [Candidata à versão estável](docs/release-candidate.md) | Pacotes, verificação e critérios de bloqueio. |
| [Contrato de compatibilidade](docs/release-format.md) | Formato estável da 1.0, migração e arquivos de referência. |
| [Roadmap até a 1.0.0](docs/roadmap.md) | Marcos, dependências, critérios de aceite e meta de compactação. |
| [Registro de decisões](docs/decisions.md) | Alternativas, motivos e condições para rever decisões. |
| [Histórico](CHANGELOG.md) | Evolução do formato, da CLI e do Studio por versão. |
| [Contribuição](CONTRIBUTING.md) | Fluxo de trabalho, validação e registro de mudanças. |

Licença [GPL-3.0-only](LICENSE).
