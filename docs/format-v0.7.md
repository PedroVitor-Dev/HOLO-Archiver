# Formato HOLO 0.7

O formato 0.7 é o contêiner da [ADR-007](decisions.md#adr-007--regiões-separadas-e-delta-limitado-no-próximo-contêiner). Os dados, a paridade RaptorQ e os metadados ficam em regiões separadas. A proteção contra danos tem nível escolhível, e blocos parecidos podem ser gravados como delta de um bloco anterior. O `holo pack` grava 0.7 por padrão desde a 1.1.0. Os codecs de bloco, o FastCDC, a deduplicação e o pacote `.hdict` são os mesmos da [v0.4](format-v0.4.md) e da [v0.5](format-v0.5.md).

## Organização

```text
[cabeçalho 32 B][região fonte][metadados, cópia A][região de paridade][metadados, cópia B]
```

| Parte | Conteúdo |
| --- | --- |
| Cabeçalho | `HOLO 00 07`, 2 bytes zero, posição da cópia A (u64 LE), tamanho do arquivo (u64 LE) e os 8 primeiros bytes do BLAKE3 dos 24 bytes anteriores. |
| Região fonte | Payloads dos blocos únicos, em ordem de primeiro uso e sem cabeçalhos. O índice semântico opcional vem depois deles. |
| Região de paridade | Símbolos de reparo RaptorQ de 1.024 B, grupo após grupo. |
| Cópias A e B | Os mesmos metadados em cápsulas autoidentificadas. Cada cópia decodifica sozinha. |

A região fonte se divide em grupos de até 2 MiB, selados antes que um payload ultrapasse o limite. Quando o último grupo fica abaixo de 1 MiB, ele e o anterior dividem seus bytes perto do meio, numa fronteira de bloco. Um grupo de K símbolos fonte de 1.024 B recebe R símbolos de reparo, conforme o nível de proteção:

| Nível | `--protection` | R por grupo | Acréscimo em dados incompressíveis |
| --- | --- | --- | --- |
| Nenhuma | `none` | 0 | cerca de 2% |
| Normal, o padrão | `normal` | ceil(K/10) + 2 | cerca de 12% |
| Alta | `high` | ceil(K/3) + 4 | cerca de 36% |

O acréscimo inclui o mapa de integridade e as duas cópias dos metadados. A v0.5, com a proteção da alta, acrescentava cerca de 47%.

## Metadados

Os metadados são um bloco binário comprimido com Zstd nível 9. Inteiros usam varint LEB128.

1. Versão `1` e flags: bit 0 pasta, bit 1 dicionário, bit 2 índice semântico.
2. Geometria: limite do grupo, divisor, extra e se o último grupo é equilibrado. O nível de proteção é a geometria.
3. Tamanho de cada grupo, incluindo o grupo do índice quando existe.
4. Tabela de blocos: bytes armazenados, tamanho, ID do codec e distância até a base do delta, ou 0.
5. Entradas em ordem de componentes: prefixo compartilhado com o caminho anterior, sufixo UTF-8 e, para arquivos, o número de blocos mais um, com os IDs codificados em zigue-zague contra o ID seguinte ao anterior. Pastas usam 0.
6. BLAKE3 do dicionário, quando a flag existe.
7. Tamanho e BLAKE3 do índice, quando a flag existe.
8. BLAKE3 de cada bloco e de cada arquivo com mais de um bloco. Um arquivo vazio ou de um bloco usa o digest implícito.
9. Mapa de integridade: os 8 primeiros bytes do BLAKE3 de cada símbolo fonte e de reparo, com zeros completando o último símbolo fonte.

Cada cápsula de metadados tem `HOLM`, o ESI (u16), K (u16), o tamanho do bloco (u32), o BLAKE3 do bloco, 1.024 B de símbolo e os 8 primeiros bytes do BLAKE3 da cápsula. A cópia A guarda os ESIs de 0 a K + 1. A cópia B guarda K + 2 símbolos de reparo seguintes.

## Delta

Um bloco cujos primeiros ou últimos 64 bytes coincidem com os de um bloco anterior pode ser gravado com o codec `6`: Zstd nível 3 com o conteúdo da base como dicionário bruto. O delta só é gravado quando economiza pelo menos 1/16 do payload e 32 bytes. A tabela guarda a distância até a base. Uma cadeia tem no máximo oito deltas; uma base no limite faz o bloco novo começar outra cadeia. Blocos armazenados sem compressão não usam nem servem de base.

## Leitura e recuperação

O leitor procura a cópia A pela posição do cabeçalho. Se ela falhar, usa a cópia B no fim do arquivo. Se o arquivo mudou de tamanho, procura a cópia A deslocada pela diferença. Como último recurso, varre o arquivo inteiro em busca de cápsulas. As cápsulas encontradas também revelam deslocamentos, que o leitor tenta quando um símbolo de dados não confere na posição esperada.

Uma leitura saudável lê o payload na posição esperada e confere o bloco decodificado pelo BLAKE3. Se a conferência falhar, o leitor verifica os símbolos do grupo pelo mapa e reconstrói o grupo com os símbolos válidos de dados e de reparo. `verify` confere todos os símbolos, informa cada grupo e cada arquivo e o estado final. `heal` grava uma cópia 0.7 com o mesmo nível de proteção, conferida por completo antes de ser publicada. `salvage` exporta os arquivos completos.

## Limites e compatibilidade

| Limite | Valor |
| --- | ---: |
| Entradas | 262.144 |
| Blocos únicos | 1.048.576 |
| Referências a blocos | 4.194.304 |
| Bytes por grupo | 2 MiB |
| Profundidade de delta | 8 |
| Índice semântico | 256 KiB |

Leitores anteriores à 1.1.0 rejeitam arquivos 0.7. Para compartilhar com quem usa o HOLO 1.0, grave com `holo pack ... --format 0.5`. Versão de metadados ou flags desconhecidas causam rejeição. [Contrato de compatibilidade](release-format.md)
