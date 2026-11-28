# Manual da CLI

## Compilar e executar

```powershell
cargo build --locked --release
cargo run --locked --release -- --help
```

No Windows, o executável fica em `target/release/holo.exe`. Neste manual, `holo` representa esse executável. Você também pode substituir `holo` por `cargo run --locked --release --`. Coloque entre aspas caminhos que contêm espaços.

## Comandos

| Comando | Comportamento |
| --- | --- |
| `holo --help` | Mostra os comandos disponíveis. |
| `holo pack ENTRADA SAÍDA.holo` | Empacota um arquivo ou o conteúdo de uma pasta. A saída de uma pasta deve ficar fora da árvore de origem. |
| `holo list ARQUIVO.holo` | Lista diretórios e arquivos pelo manifesto. Mostra tipo, tamanho em bytes e caminho, separados por tabulação. |
| `holo unpack ARQUIVO.holo SAÍDA` | Restaura o conteúdo completo. Cria uma pasta para um contêiner de pasta ou um arquivo para um contêiner de arquivo único. |
| `holo extract ARQUIVO.holo ENTRADA SAÍDA` | Extrai um arquivo pelo caminho exato mostrado por `list`, com `/` entre componentes. |
| `holo verify ARQUIVO.holo` | Verifica cabeçalho, grupos e arquivos. Imprime as contagens de símbolos e o estado final. |
| `holo heal ARQUIVO.holo SAÍDA.holo` | Reconstrói um contêiner em outro caminho e verifica todos os arquivos antes de publicar a cópia. |
| `holo salvage ARQUIVO.holo PASTA` | Exporta os arquivos completos com hash verificado e imprime as entradas omitidas. Sempre recebe uma pasta de saída. |

Todos os comandos de gravação exigem um destino novo e um diretório pai existente. Arquivos de origem e contêineres passados para reparo são preservados. O `pack` informa bytes originais, bytes únicos após deduplicação, bytes armazenados antes da proteção e tamanho final do contêiner. Use este último para comparar com outros arquivadores.

## Compactar e extrair

Com uma pasta `Documentos` que contém `projetos/notas.txt`:

```powershell
holo pack Documentos exemplo.holo
holo list exemplo.holo
holo extract exemplo.holo "projetos/notas.txt" notas.recuperadas.txt
holo unpack exemplo.holo Documentos.recuperados
```

O conteúdo da pasta aparece diretamente dentro de `Documentos.recuperados`. A listagem consulta metadados. Para verificar também o conteúdo, use `verify`.

## Diagnosticar danos

```powershell
holo verify arquivo-danificado.holo
holo heal arquivo-danificado.holo reparado.holo
holo verify reparado.holo
```

| Estado final de `verify` | Código | Significado |
| --- | ---: | --- |
| `Intact` | 0 | Símbolos esperados e conteúdo verificados. |
| `Recovered` | 0 | O conteúdo foi recuperado e verificado durante a leitura. `heal` grava uma cópia restaurada. |
| `Missing` | 1 | Há dados irrecuperáveis ou que falharam na verificação. |
| Erro de leitura ou abertura | 1 | Consulte a mensagem de erro. Um rodapé ou manifesto irrecuperável impede o mapeamento dos arquivos. |

Se o arquivo tiver o manifesto válido e o reparo completo falhar, tente resgatar as entradas íntegras:

```powershell
holo salvage arquivo-danificado.holo Arquivos.resgatados
```

O resgate pode devolver código 0 mesmo com arquivos omitidos. Confira a contagem final e as linhas que começam com `missing`. Para automações, trate a saída textual como experimental.

## Compatibilidade e limites

| Formato | Escrita por `pack` | Leitura |
| --- | --- | --- |
| v0.3 | Sim | Todos os comandos de leitura e recuperação. |
| v0.2 | — | Todos os comandos de leitura e recuperação. O reparo mantém o formato de origem. |
| v0.1 | — | `unpack` para arquivos únicos experimentais. |

O formato atual preserva nomes portáveis, diretórios vazios e bytes de arquivos comuns. Os limites de nomes, tamanho do manifesto, tipos de entrada e ressincronização estão em [v0.2](format-v0.2.md) e [v0.3](format-v0.3.md).
