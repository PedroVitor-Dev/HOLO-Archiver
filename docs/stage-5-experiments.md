# Experimentos da Etapa 5

## 1. Proteção compartilhada

O protótipo grava arquivos experimentais com os mesmos payloads da v0.4 em grupos RaptorQ de até 64 ou 256 KiB. O índice protegido relaciona cada payload à posição dentro do grupo. A leitura sem dano lê somente as cápsulas fonte que intersectam o payload e verifica seu hash. Uma cápsula inválida aciona a leitura e reconstrução do grupo, com verificação do hash do grupo e do arquivo. A CLI de produção continua no formato v0.4.

### Tamanho e extração seletiva

Mesma pasta de 561.989 bytes do benchmark anterior, com 117.645 bytes de payload. Windows x64, Ryzen 7 5700X, modo release. Extração do arquivo main.rs após abrir o índice, para um destino em memória que descarta os bytes. A leitura seletiva íntegra é a mediana e o p95 de 11 execuções. A leitura após dano é uma observação em memória com perda de uma cápsula fonte que intersecta esse arquivo.

| Layout | Arquivo gravado | Grupos de dados | Leitura íntegra | Latência íntegra p50/p95 | Leitura após dano | Latência após dano |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| v0.4 | 372.482 B | 33 | 8.816 B | 44,20 / 87,40 µs | — | — |
| Compartilhado 64 KiB | 203.876 B | 2 | 4.408 B | 36,50 / 52,10 µs | 91.466 B | 410,40 µs |
| Compartilhado 256 KiB | 198.366 B | 1 | 3.306 B | 28,20 / 34,00 µs | 177.422 B | 731,50 µs |

O grupo de 256 KiB reduziu o arquivo em 46,7% frente à v0.4. Nesse corpus inteiro ele ficou com 117.645 bytes de payload. O perfil de 64 KiB ficou 5.510 bytes maior, mas leu aproximadamente metade dos bytes no reparo seletivo observado.

### Recuperação completa

Cada célula mostra arquivos restaurados com hashes conferidos em 12 tentativas, na ordem dano sorteado / rajada contígua / dano concentrado por grupo lógico. A perda se aplica às cápsulas da região de dados. Os percentuais são arredondados para cima e representam quantidades absolutas diferentes entre layouts. Metadados ficam íntegros nesse ensaio.

| Perda | v0.4 | Compartilhado 64 KiB | Compartilhado 256 KiB |
| ---: | --- | --- | --- |
| 5% | 12 / 12 / 0 | 12 / 12 / 12 | 12 / 12 / 12 |
| 10% | 12 / 3 / 0 | 12 / 12 / 12 | 12 / 12 / 12 |
| 20% | 10 / 0 / 0 | 12 / 1 / 0 | 12 / 12 / 12 |
| 30% | 6 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |

O grupo único favoreceu a amostra nos cenários de 20%. Ele também concentra o custo de reparo e, se falhar, pode afetar mais entradas. Antes de adotar um padrão, medir pastas maiores com vários grupos, apagamento pelo mesmo número absoluto de bytes, corrupção do índice, poder de resgate parcial e entrelaçamento de grupos compartilhados.

```powershell
cargo test --release --locked measure_shared_protection -- --ignored --nocapture
cargo test --release --locked shared_groups_read_selectively_and_repair_source_loss -- --nocapture
```

## 2. Perfil Zstd rápido e equilibrado

A bancada empacotou e restaurou os arquivos completos da v0.4. Ela usa a mesma deduplicação e as regras de roteamento atuais, alterando o nível usado nas tentativas Zstd. A pasta mista é a mesma da etapa anterior. A amostra do repositório inclui sete arquivos de código, licença e especificações. Foram sete repetições, com verificação byte a byte da saída.

| Corpus | Zstd | Payload | .holo | Pack p50/p95 | Unpack p50/p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Misto, 561.989 B | 3 | 117.645 B | 372.482 B | 40,13 / 43,87 ms | 29,92 / 31,02 ms |
| Misto, 561.989 B | 6 | 112.835 B | 366.972 B | 45,30 / 45,93 ms | 29,99 / 33,60 ms |
| Repositório, 82.183 B | 3 | 30.464 B | 109.104 B | 13,26 / 14,58 ms | 14,57 / 16,62 ms |
| Repositório, 82.183 B | 6 | 29.035 B | 105.798 B | 13,61 / 14,60 ms | 13,27 / 14,13 ms |

O nível 6 deixou o arquivo misto 1,5% menor, com compactação mediana 12,9% mais demorada. No recorte do repositório, reduziu o contêiner em 3,0%. A diferença menor de latência do recorte deve ser validada em conjuntos maiores. O nível 3 segue como padrão. O teste dá uma linha de base para o perfil equilibrado depois de medir o novo layout e um corpus maior.

```powershell
cargo test --release --locked measure_zstd_profiles_end_to_end -- --ignored --nocapture
```

## 3. Paralelismo e ajuste de viés

### Paralelismo entre blocos

A bancada codificou e restaurou 2 MiB do controle sintético correlacionado com o preditor aritmético adaptativo. Cada worker recebe blocos completos. Os resultados voltam na ordem de entrada. Benchmarks com sete repetições no mesmo Ryzen 7 5700X, sem SIMD, manifesto, disco ou execução RaptorQ no tempo medido. A coluna protegida soma o tamanho dos quadros no modelo de um quadro por bloco da v0.4.

| Bloco e workers | Payload | Bytes protegidos | Encode p50/p95 | Decode p50/p95 |
| --- | ---: | ---: | ---: | ---: |
| 64 KiB, 1 worker | 594.325 B | 1.055.716 B | 177,85 / 178,84 ms | 163,63 / 165,79 ms |
| 64 KiB, 4 workers | 594.325 B | 1.055.716 B | 45,89 / 49,60 ms | 42,40 / 43,78 ms |
| 64 KiB, 8 workers | 594.325 B | 1.055.716 B | 26,47 / 27,54 ms | 23,74 / 24,51 ms |
| 32 KiB, 8 workers | 603.685 B | 1.269.504 B | 26,62 / 27,91 ms | 24,42 / 25,35 ms |
| 16 KiB, 8 workers | 618.696 B | 1.551.616 B | 26,52 / 28,47 ms | 24,37 / 24,74 ms |
| 8 KiB, 8 workers | 642.675 B | 2.256.896 B | 27,62 / 28,16 ms | 25,11 / 26,46 ms |

Com 64 KiB e oito workers, a codificação acelerou 6,7× e a decodificação 6,9× pelas medianas, com o mesmo fluxo de bytes e verificação de todos os blocos. Dividir em fatias de 8 a 32 KiB não melhorou a mediana neste ensaio e ampliou tanto o payload quanto o custo protegido. O próximo caminho de implementação é paralelizar blocos existentes e limitar workers, buffers em trânsito e ordem de gravação. Os ganhos de ponta a ponta continuam dependentes de FastCDC, disco, recuperação e tamanho dos arquivos.

### Ajuste online a cada 64 bytes

Foi testada uma correção de frequência inteira por prefixo sobre a LUT congelada. Ela soma o erro de previsão dos símbolos já processados, atualiza o viés a cada 64 bytes, limita a magnitude e reinicia a cada bloco. O teste confere fluxo determinístico e restauração byte a byte. Esse fluxo experimental difere do fluxo congelado.

| Amostra | Modelo | Payload | Bytes protegidos | Encode p50/p95 | Decode p50/p95 |
| --- | --- | ---: | ---: | ---: | ---: |
| Logs retidos | LUT congelada | 56.919 B | 105.792 B | 14,28 / 15,61 ms | 14,39 / 14,92 ms |
| Logs retidos | LUT + viés | 56.649 B | 105.792 B | 14,92 / 15,53 ms | 12,82 / 14,24 ms |
| Logs deslocados | LUT congelada | 154.874 B | 238.032 B | 17,71 / 18,45 ms | 16,16 / 17,27 ms |
| Logs deslocados | LUT + viés | 124.365 B | 196.156 B | 17,70 / 19,00 ms | 14,23 / 15,05 ms |

Ambas as variantes precisam dos mesmos 4.616 bytes de pesos. O ajuste reduziu o payload dos logs deslocados em 19,7%, com a latência de codificação mediana praticamente igual. O Zstd 3 ainda ocupou 56.202 bytes protegidos nesse conjunto. O viés é útil para estudar robustez do modelo fora do treino e permanece experimental.

```powershell
cargo test --release --locked measure_parallel_block_profiles -- --ignored --nocapture
cargo test --release --locked measure_neural_bias_update -- --ignored --nocapture
```
