# Etapa 5 · Corpus congelado e comparação de codecs

## Corpus e protocolo

A revisão 1 tem 33 amostras e 10.897.676 bytes. Treino, validação, teste e dados fora do domínio são separados por origem, arquivos ou sementes conforme o tipo. O manifesto registra todos os hashes e as licenças. O corpus reúne snapshots de código real e documentação com textos, SQL, JSONL e logs gerados. Os resultados cobrem esse conjunto e servem como primeira referência ampliada. [Descrição do corpus](../benchmarks/stage5/v1/README.md)

As medições foram feitas em Windows x64 no Ryzen 7 5700X, build Rust release, com RAR 7.23 e 7-Zip 26.06 x64. Cada contêiner foi gravado e restaurado cinco vezes, com conferência byte a byte. Pack e unpack reportam p50/p95 por execução. A medição HOLO usa o núcleo no mesmo processo. Os tempos de RAR e 7-Zip incluem a inicialização do executável. RAR e 7-Zip foram limitados a uma thread para compactar. O registro de recuperação RAR usa 10% e cobre um cenário diferente do RaptorQ.

## Arquivos completos

| Divisão | Contêiner | Mediana do tamanho | Pack p50/p95 | Unpack p50/p95 |
| --- | --- | ---: | ---: | ---: |
| Teste, 3.516.567 B brutos | HOLO v0.5 | 714.102 B | 52,86 / 58,06 ms | 26,63 / 31,45 ms |
| Teste | RAR normal | 312.397 B | 173,95 / 184,55 ms | 96,13 / 101,32 ms |
| Teste | RAR máximo | 301.912 B | 243,30 / 247,23 ms | 98,94 / 99,79 ms |
| Teste | RAR máximo + recuperação 10% | 365.582 B | 249,42 / 251,71 ms | 98,09 / 101,65 ms |
| Teste | 7-Zip nível 9 | 264.555 B | 692,32 / 1.061,62 ms | 274,19 / 324,02 ms |
| Fora do domínio, 757.874 B brutos | HOLO v0.5 | 523.456 B | 15,51 / 19,09 ms | 11,75 / 12,71 ms |
| Fora do domínio | RAR normal | 319.037 B | 103,72 / 106,53 ms | 81,26 / 81,97 ms |
| Fora do domínio | RAR máximo | 317.115 B | 118,46 / 119,05 ms | 81,34 / 82,59 ms |
| Fora do domínio | RAR máximo + recuperação 10% | 382.305 B | 120,45 / 121,77 ms | 80,70 / 83,76 ms |
| Fora do domínio | 7-Zip nível 9 | 307.672 B | 365,91 / 541,96 ms | 258,30 / 319,39 ms |

O 7-Zip oscilou entre 264.555 e 264.556 bytes no teste. A meta de tamanho em relação ao RAR ainda está aberta. A diferença de latência dos comparadores inclui modos de execução distintos, portanto os tempos absolutos não isolam desempenho de codec. Os comandos e perfis ficam na bancada. [Código da comparação](../src/archive/codec/neural_experiment/corpus_benchmark.rs) · [Distribuição oficial do 7-Zip](https://www.7-zip.org/download.html)

## Segundo candidato neural

O candidato escolhe um especialista INT8 pela classe do penúltimo byte. Cada especialista usa o byte anterior e o prefixo binário atual. Se uma classe tiver pouco suporte no treino, o cache usa o modelo global. A variante adaptativa mistura a frequência treinada com a estimativa causal do bloco em inteiros. Os dois domínios foram treinados separadamente. O candidato contextual ocupa 27.696 bytes de pesos por domínio e usa 394.752 bytes de tabelas expandidas. O v1 ocupa 4.616 bytes de pesos e 65.792 bytes de tabela.

Cada ensaio em memória usa segmentos fixos de até 64 KiB e onze repetições. Todos os fluxos foram restaurados byte a byte. A coluna protegida agrega os payloads pela regra de grupos compartilhados de 256 KiB da v0.5 e acrescenta os pesos brutos. Ela não mede a execução RaptorQ, metadados do contêiner, FastCDC, disco ou cabeçalho de um pacote de pesos.

| Amostra de teste | Codec | Payload | Grupos protegidos + pesos | Pack p50/p95 | Unpack p50/p95 |
| --- | --- | ---: | ---: | ---: | ---: |
| Logs, 411.908 B | Zstd 3 | 68.598 B | 103.588 B | 1,30 / 1,45 ms | 0,29 / 0,30 ms |
| Logs | Zstd 19 | 48.953 B | 74.936 B | 124,39 / 127,88 ms | 0,23 / 0,27 ms |
| Logs | Aritmético adaptativo | 123.992 B | 184.034 B | 35,36 / 36,39 ms | 32,82 / 33,23 ms |
| Logs | INT8 v1 | 128.791 B | 194.160 B | 31,09 / 31,88 ms | 30,77 / 31,61 ms |
| Logs | INT8 contextual | 107.494 B | 186.384 B | 32,49 / 33,46 ms | 36,06 / 36,78 ms |
| JSONL, 454.575 B | Zstd 3 | 55.283 B | 83.752 B | 0,60 / 0,61 ms | 0,26 / 0,29 ms |
| JSONL | Zstd 19 | 35.459 B | 56.202 B | 172,88 / 174,06 ms | 0,19 / 0,24 ms |
| JSONL | Aritmético adaptativo | 126.796 B | 187.340 B | 38,34 / 42,45 ms | 35,17 / 37,32 ms |
| JSONL | INT8 v1 | 131.724 B | 198.568 B | 32,38 / 34,76 ms | 32,62 / 34,59 ms |
| JSONL | INT8 contextual | 107.637 B | 188.588 B | 33,47 / 35,09 ms | 37,89 / 39,56 ms |

O contexto reduziu o payload neural em 16,5% nos logs retidos e em 18,3% no JSONL retido. Com os pesos, Zstd 3 continuou menor e mais rápido nos dois. A mistura com adaptação diminuiu o custo fora do domínio em relação ao contextual congelado, com p50 de codificação de 26,44 ms nos logs deslocados e 38,68 ms no JSONL deslocado. Zstd 3 ficou em 0,38 ms e 0,41 ms respectivamente e também produziu menos bytes. A política automática continua usando os codecs já publicados.

## Compatibilidade e reprodução

O vetor de pesos congelados compara saída aritmética direta e cache, e exige restauração byte a byte. O workflow compila em Windows x64, Linux x64 e macOS ARM64, exporta um .holo em cada plataforma e exige que as três leiam, verifiquem e restaurem os três contêineres. O fluxo de referência e a leitura cruzada nativa passaram no commit 89284dc. [Execução da matriz](https://github.com/PedroVitor-Dev/HOLO-Archiver/actions/runs/46167934300). [Workflow](../.github/workflows/stage5-compatibility.yml) · [Runners do GitHub](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)

```powershell
cargo test --release --locked stage5_corpus_matches_frozen_manifest_and_splits
cargo test --release --locked stage5_frozen_integer_model_matches_reference_stream
cargo test --release --locked stage5_contextual_model_benchmarks -- --ignored --nocapture
$env:HOLO_BENCH_RAR = 'C:/Program Files/WinRAR/Rar.exe'
$env:HOLO_BENCH_7ZIP = 'C:/caminho/7za.exe'
cargo test --release --locked stage5_archive_benchmarks -- --ignored --nocapture
```

## Medições de fechamento

No Windows x64, o benchmark restaurou e conferiu 8.192 bytes a partir do fluxo aritmético congelado de 2.516 bytes. Foram 101 repetições por modo, com tempos em milissegundos.

| Modo | p50 | p95 |
| --- | ---: | ---: |
| Pesos incorporados, reconstruindo a LUT | 1,112 | 1,495 |
| Pesos externos, relendo o arquivo e reconstruindo a LUT | 1,277 | 1,629 |
| LUT preparada e reutilizada | 0,652 | 0,840 |

O ensaio externo usa o cache de arquivos normal do Windows. Os pesos ocupam 4.616 B, o modelo restaurado ocupa 4.616 B em memória e a LUT ocupa 65.792 B de alocação. O pico observado do processo foi de 18.636.800 B e inclui o executável de testes e o corpus carregado. A medição da LUT reutilizada vale para ambas as origens dos pesos.

A variante recorrente de bancada roteia seis especialistas INT8 com um estado inteiro que acumula e decai a frequência de bytes estruturais. Os especialistas foram treinados na divisão de treino, e os fluxos foram restaurados byte a byte na validação, no teste retido e nos dados fora de domínio. A tabela traz payload e p50 de codificação e decodificação dos testes retidos, sem FEC.

| Teste | Modo | Payload | Pesos | Encode / decode p50 |
| --- | --- | ---: | ---: | ---: |
| Logs | Zstd 3 | 68.598 B | 0 B | 0,80 / 0,30 ms |
| Logs | Contextual INT8 | 107.494 B | 27.696 B | 38,61 / 39,80 ms |
| Logs | Recorrente INT8 | 117.618 B | 13.848 B | 38,04 / 37,80 ms |
| JSONL | Zstd 3 | 55.283 B | 0 B | 0,90 / 0,42 ms |
| JSONL | Contextual INT8 | 107.637 B | 27.696 B | 40,04 / 41,47 ms |
| JSONL | Recorrente INT8 | 98.250 B | 23.080 B | 37,40 / 39,25 ms |

O estado recorrente reduziu o payload contextual do JSONL em 8,7% e aumentou o dos logs em 9,4%. Fora de domínio, aumentou o payload contextual em ambos. O Zstd 3 produziu payloads menores nas seis amostras da rodada. O perfil automático fica com os codecs atuais. RWKV, SSM e a ampliação com dados de produção redistribuíveis ficam registradas como pesquisa para uma futura seleção de codec neural.

```powershell
cargo test --release --locked stage5_model_startup_benchmark -- --ignored --nocapture
```
