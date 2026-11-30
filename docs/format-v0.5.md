# Formato HOLO 0.5

A v0.5 é o formato estável da série 1.x. Na 1.0, era o que o `pack` gravava; desde a 1.1.0, sai com `holo pack --format 0.5`. [Contrato de compatibilidade](release-format.md)

A v0.5 usa grupos RaptorQ compartilhados de até 256 KiB de payload como layout padrão. Os codecs, os limites dos blocos de conteúdo e as dependências .hdict permanecem definidos pela [v0.4](format-v0.4.md). O marcador externo e o marcador interno do rodapé são ASCII HOLO seguido de 00 05. O rodapé e os quadros de manifesto mantêm a forma da [v0.3](format-v0.3.md).

## Organização

Os payloads de blocos únicos são concatenados, em ordem de primeira referência, sem preenchimento entre blocos. Antes de um payload fazer o grupo passar de 262.144 bytes, o escritor sela o grupo e começa o próximo. Cada grupo contém todos os símbolos fonte em ordem de ESI, seguidos dos símbolos de reparo. O preenchimento necessário para o último símbolo é interno ao RaptorQ e não entra no hash do payload. Dentro da região de dados, os grupos são contíguos.

O manifesto ganha o campo obrigatório protection_groups, após o campo opcional dictionary. É uma lista de hashes BLAKE3 hexadecimais minúsculos, na ordem física dos grupos. Um arquivo sem blocos tem uma lista vazia. O hash cobre a concatenação exata dos payloads de cada grupo. O campo offset de cada bloco continua um offset lógico, calculado como se os quadros individuais fossem contíguos e começassem depois do marcador de seis bytes. O leitor deriva a posição física de cada grupo e a posição de cada payload pela regra de agrupamento e pelos tamanhos stored. A extensão física derivada deve terminar no offset do manifesto informado pelo rodapé.

O quadro compartilhado reutiliza a [geometria das cápsulas v0.1](format-v0.1.md), com símbolos de 1.024 bytes e cápsulas de 1.102 bytes. Um grupo de K símbolos fonte recebe teto(K/3) + 4 símbolos de reparo. O BLAKE3 por cápsula detecta dados inválidos. O processo verifica ainda os hashes do grupo, do payload solicitado e dos dados restaurados conforme o caminho de leitura.

## Leitura e recuperação

- Em arquivos íntegros, a extração seletiva busca apenas as cápsulas fonte que intersectam o payload solicitado. Ela valida ESI, identidade do grupo e hash do payload antes da decodificação.
- Se alguma das cápsulas fonte necessárias falhar, o leitor tenta recuperar o grupo inteiro. A busca local por cápsulas usa a mesma janela de 8 KiB da v0.3. O leitor mantém no máximo um grupo reconstruído por operação.
- O comando verify examina também os símbolos de reparo, mesmo quando a extração direta funcionaria. O relatório inclui os grupos físicos e o estado do conteúdo por bloco e arquivo.
- O comando heal regenera os grupos em um novo contêiner e verifica o resultado antes de publicar. O comando salvage pode exportar as entradas íntegras de um grupo irrecuperável quando os seus próprios símbolos fonte sobreviveram e todos os hashes conferem.
- A CLI grava v0.5 e lê v0.2, v0.3 e v0.4. O comando unpack também aceita v0.1. O heal preserva a versão de origem.

Grupos maiores reduzem cabeçalhos e reparos mínimos por bloco. Uma falha local pode exigir ler o quadro inteiro de um grupo com até 256 KiB de payload para reconstruí-lo. Danos concentrados ainda podem exceder a reserva de um grupo. O tamanho dos grupos aqui é fixo no perfil da v0.5.

## Teste integrado com vários grupos

O corpus sintético tem 1.970.980 bytes. Em Windows x64, Ryzen 7 5700X e modo release, foram gravados os dois formatos e conferida a restauração dos cinco arquivos byte a byte. A v0.4 produziu 3.420.614 bytes em 98 grupos de dados. A v0.5 produziu 2.915.898 bytes em oito grupos, **14,8% menor**, usando os mesmos codecs. A maior parte do corpus tem alta entropia, então ambos os contêineres ficaram maiores que a entrada.

A matriz apaga o mesmo número absoluto de cápsulas de dados em ambos os formatos, mantendo índice e rodapé íntegros. Há seis sementes por célula. Os layouts têm geometrias diferentes, então os offsets são sorteados dentro da região de dados de cada um. Cada célula indica recuperações integrais em seis tentativas.

| Cápsulas apagadas | v0.4 sorteadas | v0.5 sorteadas | v0.4 rajada | v0.5 rajada |
| ---: | ---: | ---: | ---: | ---: |
| 32 | 6/6 | 6/6 | 4/6 | 6/6 |
| 64 | 6/6 | 6/6 | 0/6 | 6/6 |
| 128 | 6/6 | 6/6 | 0/6 | 0/6 |

Um segundo teste confere que a leitura seletiva evita grupos alheios, e que a perda de uma cápsula fonte e de uma cápsula exclusivamente de reparo é detectada. Outro teste confirma o resgate de uma entrada íntegra do mesmo grupo em que uma entrada vizinha se perdeu. A comparação de 64 e 256 KiB da bancada permanece disponível. [Experimentos da Etapa 5](stage-5-experiments.md)

```powershell
cargo test --release --locked measure_v05_multigroup -- --ignored --nocapture
```

A release 0.5.1 reserva o ID 4 para o codec colunar opcional. O layout de grupos e o marcador 00 05 são os mesmos. [Extensão, compatibilidade e benchmarks](structured-compression.md)

A release 0.5.2 acrescenta o ID 5 para janelas com esquemas variáveis. O leitor da 0.5.2 aceita o codec 4 da 0.5.1. [Extensão e benchmarks](schema-drift-and-solid.md)
