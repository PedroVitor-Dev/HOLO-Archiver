# Esquema variável, modo sólido e geometria RaptorQ

## v0.5.2 · Registros com campos opcionais

A opção `pack --structured` mantém o codec de molde único quando funciona. Se o molde falhar, a v0.5.2 tenta um codec de esquema variável em janelas de até 1.024 linhas. A sondagem olha até 4 KiB e 16 linhas completas em busca de sinal numérico. Prefixos inconclusivos com linhas longas podem seguir para a tentativa. A decisão final continua exigindo o ganho mínimo de payload do perfil. [Perfil estruturado](structured-compression.md)

Cada janela reconhece até oito formatos de linha pela sequência de separadores. Colunas com tipos mistos e separadores estáveis usam literais ou dicionário. Formatos com campos opcionais podem virar grupos separados. Linhas raras, dentro de janelas tratadas, continuam literais na ordem original. Uma janela sem molde aproveitável permanece literal. Colunas categóricas podem gravar sequências de pares índice/comprimento quando a representação dos índices fica menor com RLE. Espaçamento, caracteres UTF-8, números em texto, CRLF e a posição de cada linha são restaurados byte a byte.

O ID 5 exige HOLO 0.5.2 ou posterior. Seu payload reutiliza o comprimento intermediário uint32 little-endian e o frame Zstd do ID 4. O fluxo descomprimido começa pela contagem LEB128 de janelas. Cada janela usa modo 0 seguido de uma sequência literal, ou modo 1 seguido do comprimento restaurado e de uma sequência intermediária. A sequência estruturada guarda contagem de linhas em LEB128, número de esquemas em um byte, prefixo e sufixo, e cada esquema como comprimento restaurado em LEB128 seguido do fluxo colunar. Ao final, uma etiqueta por linha seleciona o próximo registro de um esquema ou, com etiqueta zero, uma sequência literal imediata. O modo 6 do fluxo colunar representa dicionário com RLE. Depois da tabela, guarda uma sequência de pares índice em um byte e comprimento em LEB128.

O teste sintético de 518.612 bytes tem campos opcionais aninhados, números e null na mesma coluna, categorias em sequências e registros raros com UTF-8. O molde único recusou os oito blocos. O codec de esquema variável compactou os oito. O ensaio usa blocos fixos de até 64 KiB e calcula a proteção compartilhada pela geometria atual. A latência inclui a passagem Zstd 3 para selecionar o candidato.

| Candidato | Payload | Protegido estimado | Pack p50/p95 | Unpack p50/p95 |
| --- | ---: | ---: | ---: | ---: |
| Zstd 3 | 60.978 B | 92.568 B | 1,63 / 1,83 ms | 0,32 / 0,43 ms |
| Zstd 19 | 42.951 B | 66.120 B | 160,03 / 167,22 ms | 0,34 / 0,47 ms |
| Colunar variável | 26.839 B | 44.080 B | 6,87 / 7,59 ms | 1,79 / 2,25 ms |

A CI inclui um contêiner com o ID 5, além dos contêineres padrão e estruturado regular. A ativação automática depende de dados reais com esquemas mais diversos. [Validação entre plataformas](../.github/workflows/stage5-compatibility.yml)

## Quanto o modo sólido explicou no conjunto misto

O benchmark anterior do RAR usava o nível máximo sem solicitar modo sólido. O experimento abaixo usa RAR 7.23, nível máximo, uma thread e dicionário de 4 MiB para ambos os modos. Os comandos usam `-s-` ou `-s` explicitamente. Os arquivos de saída foram verificados após restauração. O nível máximo e o modo sólido são opções separadas no RAR. [Formato RAR](https://www.rarlab.com/technote.htm)

| RAR, conjunto misto | Sem sólido | Sólido |
| --- | ---: | ---: |
| Máximo, sem recuperação | 301.912 B | 301.212 B |
| Máximo, recuperação 10% | 365.582 B | 364.842 B |

No mesmo conjunto misto, o HOLO estruturado ficou em 582.964 bytes. Seus payloads ocuparam 356.859 bytes antes da proteção. Os quadros de dados acrescentaram 167.693 bytes em cápsulas, reparos e padding. O restante do contêiner ocupou 58.412 bytes. A decomposição mostra onde pesquisar o custo do HOLO. Os perfis de proteção dos dois formatos têm capacidades diferentes.

No protótipo em memória, concatenei entradas por família em um frame Zstd 3 independente por grupo. No conjunto misto, o payload passou de 398.899 bytes com um frame por arquivo para 398.185 bytes com grupos por família. Os limites de 4 e 16 MiB produziram os mesmos grupos nessa amostra. Em 30 versões sintéticas quase idênticas, de 7.736.910 bytes ao todo, o efeito foi maior.

| 30 versões quase idênticas | Payload Zstd | Maior frame restaurado |
| --- | ---: | ---: |
| Frame por arquivo | 2.118.316 B | 257.897 B |
| Sólido por família, 4 MiB | 141.989 B | 4.126.352 B |
| Sólido por família, 16 MiB | 71.461 B | 7.736.910 B |

O HOLO v0.5.2 com FastCDC gerou 706.388 bytes protegidos nessa pasta de versões, com 462.640 bytes de payload. O protótipo sólido mede payload Zstd, sem manifesto ou proteção. Um índice encontra a faixa de uma entrada dentro do frame. A restauração seletiva ainda precisa decodificar desde o checkpoint anterior. Para versões muito parecidas, vale testar um perfil sólido com pontos de reinício. Para o pacote misto atual, o benefício pequeno não compensa promover superblocos sem outra evidência.

## Simulação de símbolos

Foram usados os dois grupos de dados do HOLO estruturado no pacote misto. A simulação recalcula padding, cabeçalhos de 78 bytes e a regra de reparo teto(K/3) + 4, com metadados fixos.

| Tamanho de símbolo | Tamanho total simulado |
| ---: | ---: |
| 512 B | 613.012 B |
| 1.024 B, atual | 582.964 B |
| 2.048 B | 572.904 B |
| 4.096 B | 584.336 B |
| 8.192 B | 612.502 B |

2 KiB deu o melhor tamanho na simulação, 1,7% abaixo do atual. Símbolos maiores alteram o custo de recuperar perdas esparsas e o número de símbolos de reparo. O formato atual continua com 1 KiB. Uma mudança deve repetir a matriz de danos com perdas absolutas equivalentes e medir leitura seletiva.

```powershell
cargo test --release --locked stage5_schema_drift_benchmark -- --ignored --nocapture
cargo test --release --locked stage5_solid_and_geometry_benchmark -- --ignored --nocapture
$env:HOLO_BENCH_RAR = 'C:/Program Files/WinRAR/Rar.exe'
cargo test --release --locked stage5_archive_benchmarks -- --ignored --nocapture
```
