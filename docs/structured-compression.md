# Compactação estruturada no HOLO 0.5.1

Na v0.5.1, a opção experimental `--structured` transforma blocos regulares de JSONL, NDJSON, logs e SQL antes do Zstd. O seletor usa regras determinísticas. A inversão depende do codec gravado no manifesto e o codec colunar é autocontido.

O OpenZL v0.3 descreve um seletor neural de grafos. Em seu benchmark de 868 famílias de fluxos numéricos, o Compression Transformer reportou uma taxa de compressão agregada 34,9% maior que a do Zstd 19. Os resultados abaixo vêm do corpus do HOLO e medem blocos textuais e contêineres completos. [OpenZL Compression Transformer](https://openzl.org/blog/2026-09-24-compression-transformer/)

## Uso

```powershell
cargo run --release --locked -- pack Relatorios relatorios.holo --structured
cargo run --release --locked -- verify relatorios.holo
cargo run --release --locked -- unpack relatorios.holo Relatorios.recuperados
```

O resumo informa blocos colunares selecionados e tentativas. A opção funciona junto de `--dict`. Arquivos que usam o codec 4 exigem HOLO 0.5.1 ou posterior para leitura e reparo. Sem a opção, o empacotador usa a política existente.

## Transformação e fallback

O roteador verifica extensão, tamanho mínimo de 4 KiB e sinal de texto. O primeiro trecho até a quebra de linha e o sufixo parcial permanecem literais. O trecho interno precisa ter pelo menos 12 linhas com tipos de token e separadores compatíveis. O candidato colunar exige redução no payload de pelo menos 128 bytes e aproximadamente 10% frente ao candidato atual. Linhas irregulares e ganhos insuficientes seguem pelo roteador existente. O ganho físico depende do encaixe nos grupos de proteção.

A transformação separa sequências ASCII de letras e dígitos e preserva pontuação, espaços, escapes, zeros à esquerda e UTF-8. Colunas constantes guardam o valor uma vez. Colunas categóricas podem usar até 16 valores. Colunas numéricas de até nove dígitos tentam offsets compactados em bits relativos à base, delta ZigZag ou XOR. Zstd comprime o fluxo resultante. O leitor limita tamanhos, reconstrói os bytes e verifica os hashes do contêiner.

## Extensão do formato 0.5

O campo codec aceita o ID 4 para columnar-zstd v1. O payload começa com um uint32 little-endian que indica o tamanho intermediário, seguido de um frame Zstd. O intermediário é limitado a 196.608 bytes, a janela Zstd a 256 KiB e o bloco restaurado a 64 KiB. O layout e a proteção RaptorQ seguem a [v0.5](format-v0.5.md).

No intermediário, inteiros variáveis são LEB128 sem sinal de até 32 bits e sequências de bytes são precedidas pelo comprimento em LEB128. A ordem é contagem de linhas, contagem de colunas, prefixo literal, sufixo literal, separador final das linhas e, para cada coluna, separador literal e modo. O modo define os dados seguintes.

| Modo | Dados |
| ---: | --- |
| 0 | Valor literal constante. |
| 1 | Um valor literal por linha. |
| 2 | Largura decimal em um byte e sequência com base LEB128, largura de bits em um byte e offsets empacotados a partir dos bits menos significativos. |
| 3 | Largura decimal e sequência de deltas LEB128 ZigZag com valor anterior inicial zero. |
| 4 | Largura decimal e sequência de XORs LEB128 com valor anterior inicial zero. |
| 5 | Tamanho da tabela em um byte, valores literais da tabela e um índice de um byte por linha. |

Largura decimal zero indica a forma sem zeros adicionais. Os modos numéricos prefixam a sequência por seu comprimento em LEB128.

## Resultado no corpus congelado

Os testes em memória usam blocos de até 64 KiB e estimam bytes protegidos com grupos compartilhados, sem incluir manifesto. A tentativa estruturada inclui uma passagem Zstd 3 de referência para aplicar fallback.

| Teste | Zstd 3 protegido | Zstd 19 protegido | Estruturado protegido | Compactação p50 estruturada / Zstd 19 |
| --- | ---: | ---: | ---: | ---: |
| JSONL | 83.752 B | 56.202 B | 37.468 B | 3,27 / 179,21 ms |
| SQL | 82.650 B | 68.324 B | 38.570 B | 4,21 / 459,54 ms |
| Logs | 103.588 B | 74.936 B | 42.978 B | 3,75 / 129,21 ms |

O estruturado ficou entre 33% e 44% menor que o Zstd 19 nessas três amostras. A mediana de compactação ficou acima da do Zstd 3 e abaixo da do Zstd 19. Nenhum dos quatro blocos do controle de alta entropia usou a transformação. Logs, JSONL e SQL do corpus são gerados.

Nos arquivos completos abaixo, foram cinco compactações e restaurações por perfil no Windows x64. O pacote misto inclui código e documentação além dos formatos elegíveis. Todos os bytes restaurados foram conferidos.

| Conjunto | HOLO padrão | HOLO estruturado | Redução | Pack p50 padrão / estruturado | Unpack p50 padrão / estruturado |
| --- | ---: | ---: | ---: | ---: | ---: |
| Teste misto | 714.102 B | 582.964 B | 18,4% | 55,28 / 47,25 ms | 29,18 / 31,77 ms |
| Fora do domínio | 523.456 B | 467.254 B | 10,7% | 15,48 / 13,82 ms | 13,23 / 14,19 ms |

O RAR máximo com registro de recuperação de 10% ficou em 365.582 bytes na rodada anterior do mesmo conjunto misto. Os empacotadores usam perfis de proteção distintos. A decisão sobre ativação automática depende de amostras reais redistribuíveis e mais variação de esquema. [Benchmark anterior](stage-5-corpus-results.md) · [Roadmap](roadmap.md)

```powershell
cargo test --release --locked stage5_structure_benchmark -- --ignored --nocapture
cargo test --release --locked stage5_archive_benchmarks -- --ignored --nocapture
```

A [v0.5.2](schema-drift-and-solid.md) estende o perfil para janelas com múltiplos esquemas e linhas raras literais.

## Perfil automático da candidata

Na CLI do Windows, sete execuções alternadas no corpus misto congelado produziram 582.964 B no automático e 714.102 B com --no-structured. O p50 de pack foi 68,56 ms contra 78,97 ms, e o p95 foi 72,78 ms contra 80,74 ms. Os tempos incluem inicialização da CLI. A melhoria foi medida neste corpus. O modo rápido permanece disponível no Studio e na CLI.
