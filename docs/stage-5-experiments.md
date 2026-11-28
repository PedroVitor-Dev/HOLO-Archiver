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
