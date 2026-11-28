# Formato experimental HOLO 0.2

A versão 0.2 arquiva um arquivo ou o conteúdo de uma pasta. A CLI mantém a leitura de arquivos v0.1 com unpack. O formato novo registra caminhos, diretórios vazios, tamanho e hash de arquivo, e permite localizar blocos sem ler o conteúdo das outras entradas.

## Layout binário

| Região | Bytes | Conteúdo |
| --- | --- | --- |
| Início | 6 | ASCII HOLO seguido pelos bytes 00 02. Serve como indicação de versão. |
| Dados | Variável | Um quadro independente por bloco único, em ordem de primeira referência. |
| Manifesto | Variável | JSON canônico em segmentos consecutivos de até 262.144 bytes antes da proteção. |
| Rodapé | 6.612 | Quadro com 50 bytes de dados e parâmetros para localizar e verificar o manifesto. |

Um quadro reutiliza a codificação de cápsulas da [versão 0.1](format-v0.1.md) com um objeto RaptorQ por quadro. Para um payload de L bytes, K = teto(máx(1, L) / 1024) e o tamanho físico é 1102 × (K + teto(K / 3) + 4). As cápsulas mantêm a versão interna 00 01. A localização inicial do primeiro quadro de dados é o offset 6. A região de dados termina exatamente onde começa o manifesto.

O leitor localiza o rodapé pelo comprimento total do contêiner. O rodapé após decodificação contém, nesta ordem:

| Offset | Tamanho | Campo |
| ---: | ---: | --- |
| 0 | 6 | ASCII HOLO seguido de 00 02 |
| 6 | 8 | Offset do manifesto, uint64 little-endian |
| 14 | 4 | Comprimento em bytes do JSON canônico, uint32 little-endian |
| 18 | 32 | BLAKE3 do JSON canônico |

O leitor recupera o rodapé e deriva a extensão dos segmentos pela fórmula dos quadros. Valida o hash do manifesto completo e carrega a tabela de offsets. A perda da assinatura no início pode ser recuperada pelo rodapé. O alinhamento, a localização do fim do arquivo e a disponibilidade de símbolos suficientes em cada quadro afetam a leitura. Ressincronização após deslocamento e diagnóstico de grupos são trabalhos da Etapa 3.

## Manifesto

JSON UTF-8 sem BOM, espaços adicionais ou quebra de linha final. Os inteiros aparecem em decimal. Strings são gravadas com o escape JSON compacto de serde_json. A ordem abaixo faz parte da representação canônica experimental. Cada nó de arquivo referencia, por índice, os hashes de seus blocos na tabela. O hash do manifesto no rodapé é a raiz que compromete caminhos, metadados, referências e hashes. Os hashes detectam divergências entre regiões do arquivo. A autenticidade depende de uma âncora externa confiável.

- Objeto raiz com folder (booleano), chunks (lista) e entries (lista).
- Cada bloco tem offset (bytes desde o início), stored (tamanho do payload antes da proteção), size (tamanho descomprimido), codec (raw ou zstd) e hash (BLAKE3 dos dados descomprimidos). Os hashes do manifesto usam 64 caracteres hexadecimais minúsculos.
- Cada entrada tem path (caminho relativo) e file (null para diretórios). Um objeto file contém size, hash do arquivo completo e chunks (índices inteiros, a partir de zero, em ordem lógica).
- As entradas são ordenadas por componentes do caminho, comparando bytes UTF-8. Diretórios pai precedem descendentes. O primeiro uso de um bloco define seu índice. Todo bloco do manifesto tem pelo menos uma referência.
- Um pacote de pasta inclui apenas as entradas abaixo da origem. A raiz da pasta é implícita e uma pasta vazia tem entries vazio. O pacote de arquivo único inclui uma entrada com o nome do arquivo. Um arquivo vazio tem size zero, hash da sequência vazia e chunks vazio.

Exemplo de bytes canônicos para uma pasta contendo o diretório vazio café:

```json
{"folder":true,"chunks":[],"entries":[{"path":"café","file":null}]}
```

## Blocos, limites e caminhos

O escritor usa FastCDC v2020, normalização padrão e parâmetros 4/16/64 KiB. Blocos com o mesmo BLAKE3 são armazenados uma vez. O escritor tenta Zstd nível 3 e guarda raw quando o payload comprimido empata ou cresce. Cada bloco usa seu próprio quadro Zstd, sem dicionário. O leitor limita a janela e o tamanho descomprimido a 64 KiB e verifica os hashes do bloco e do arquivo. [FastCDC v2020](https://docs.rs/fastcdc/latest/fastcdc/v2020/index.html) · [RFC 8878](https://www.rfc-editor.org/rfc/rfc8878.html)

O perfil limita o manifesto a 16 MiB, 50.000 entradas, 50.000 blocos únicos e 500.000 referências. O conteúdo é lido e gravado em fluxo por bloco. O índice de deduplicação e o manifesto ficam em memória dentro dos limites do perfil. A listagem lê apenas rodapé e manifesto. A extração seletiva busca os quadros referenciados pela entrada solicitada, inclusive quando são compartilhados.

O formato preserva os bytes UTF-8 dos nomes e usa barra como separador. Caminhos têm até 64 componentes e 1.024 bytes. Cada componente tem até 255 bytes. O leitor e o escritor rejeitam caminhos absolutos, componentes vazios, ponto, ponto duplo, caracteres de controle, caracteres reservados, nomes de dispositivos Windows e componentes com espaço ou ponto no fim. Também rejeitam colisões pela chave NFD → full default case folding → NFC, colisões estruturais e arquivos usados como pai. A extração exige nomes aceitos pelo sistema de arquivos de destino. A criação exclusiva de arquivos e diretórios também faz valer as regras locais.

O scanner aceita arquivos comuns e diretórios e rejeita links simbólicos, junctions e outros reparse points. Verifica tamanho e data de modificação antes e depois de ler cada arquivo. A leitura é feita sobre a árvore ativa. Datas de modificação, permissões, atributos estendidos e estrutura de hard links ficam fora da representação inicial.

O empacotamento exige uma saída fora da árvore de origem. O resultado é escrito em uma área temporária no diretório pai do destino e publicado por renomeação exclusiva após a gravação e a verificação aplicáveis. Erros retornados antes da publicação deixam o destino ausente. Encerramento abrupto do processo pode deixar temporários. A publicação exige suporte do sistema de arquivos à renomeação atômica sem substituição. [Renamore](https://docs.rs/renamore/latest/renamore/)

## Medição inicial do FastCDC

Um teste em modo release percorreu um binário sintético de 8 MiB e uma cópia com uma substituição e inserção localizadas. A medição inclui chunking e BLAKE3, sem Zstd, RaptorQ ou disco. Os tempos são de uma execução no Windows.

| Mín./média/máx. (KiB) | Referências | Blocos únicos | Bytes únicos | Tempo |
| --- | ---: | ---: | ---: | ---: |
| 2/8/32 | 1.694 | 848 | 8.401.699 | 9,51 ms |
| 4/16/64 | 846 | 424 | 8.440.575 | 8,66 ms |
| 8/32/128 | 406 | 204 | 8.432.428 | 8,05 ms |

O perfil 4/16/64 reduz o número de quadros em relação a 2/8/32 e mantém o teto de leitura seletiva em 64 KiB. As medições com pastas representativas, todos os custos da proteção e outras plataformas ficam no roadmap.

```powershell
cargo test --release --locked measure_chunk_profiles -- --ignored --nocapture
```
