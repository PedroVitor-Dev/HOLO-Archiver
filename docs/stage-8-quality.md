# Etapa 8 · Qualidade, desempenho e compatibilidade

## Execução e limites

A matriz de CI executa formatação, Clippy, build release, testes de recuperação e leitura cruzada entre Windows x64, Linux x64 e macOS ARM64. Cada plataforma confirma o target nativo. As novas verificações executam 352 mutações determinísticas em arquivos, cápsulas, manifestos, dicionários e blocos Zstd, além de testar expansão limitada, profundidade de caminhos e leituras concorrentes. A suíte também cobre cancelamento de leitura e links em Unix. O smoke do Studio valida cancelamento com remoção de temporários e reparo pelo fluxo offline.

O conjunto de mutações roda na suíte regular. Fuzzing contínuo guiado por cobertura, incluindo a ponte do Studio, permanece fora desta medição. A matriz ampliada passou em Windows x64, Linux x64 e macOS ARM64 no commit 647ebb6. O teste do Studio no Windows também passou. [Matriz Rust](https://github.com/PedroVitor-Dev/HOLO-Archiver/actions/runs/46191624394) · [Studio Windows](https://github.com/PedroVitor-Dev/HOLO-Archiver/actions/runs/46191624418). A versão mínima de cada sistema continua em avaliação.

## Medições de referência

Ryzen 7 5700X, Windows x64, Rust 1.99.1, pasta temporária no volume local, cache de arquivos normal. Cada conjunto tem 100 MiB e foi executado sete vezes no perfil padrão. Os arquivos e as sementes são gerados pelo script. Cada reparo foi iniciado após alterar um byte da primeira cápsula de dados e conferido por SHA-256 contra o arquivo anterior ao dano. A coluna de RSS mostra o maior pico observado no processo de compactação. A memória do cache do sistema operacional fica fora da medida.

| Corpus | Arquivo final | Ganho líquido | Pack p50 / p95 | Verify p50 / p95 | Heal p50 / p95 | RSS pack |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Pasta mista sintética | 38.816.854 B | 63,0% menor | 0,493 / 1,072 s | 0,232 / 0,252 s | 0,636 / 0,678 s | 10,14 MiB |
| Versões quase idênticas | 5.010.800 B | 95,2% menor | 0,264 / 0,785 s | 0,267 / 0,328 s | 0,346 / 0,441 s | 8,08 MiB |
| Binário de alta entropia | 154.503.712 B | 47,3% maior | 1,537 / 2,573 s | 0,639 / 0,668 s | 2,250 / 2,606 s | 13,58 MiB |

As taxas medianas de entrada no pack foram 203,0, 379,3 e 65,1 MiB/s, respectivamente. As taxas de verificação calculadas sobre bytes físicos do arquivo foram 159,6, 17,9 e 230,6 MiB/s. Os três p95 de pack ficaram abaixo de 5 s. Com sete amostras, o p95 pelo método do posto mais próximo é a maior observação. O teto de regressão de 10% fica para comparações repetidas na mesma máquina com esta rodada como referência inicial.

A rodada de memória usou 160 arquivos zerados de 64 MiB, totalizando 10 GiB lógicos. O pack levou 11,68 s e chegou a 9,33 MiB de RSS. A verificação levou 4,26 s e chegou a 8,13 MiB. O resultado atende ao orçamento de 512 MiB nesse conjunto altamente deduplicável. Uma carga de 10 GiB de dados únicos continua sem medição.

### Proteção

No corpus congelado de 3.516.567 bytes, o contêiner estruturado mede 582.964 B. A simulação mantém fixos os metadados e reconta cápsulas somente nos dois grupos de dados. Símbolos de 2 KiB dariam 572.904 B. Com símbolos atuais de 1 KiB, a troca da reserva de `ceil(fonte/3)+4` para `ceil(fonte/4)+4` ou `ceil(fonte/5)+4` estima 549.904 B ou 531.170 B. A economia simulada ainda exige medir a taxa de recuperação sob os mesmos danos. O perfil padrão permanece com a geometria e a redundância atuais.

## Reproduzir

```powershell
cargo build --release --locked --bin holo
pwsh -File benchmarks/stage8.ps1 -Runs 7 -LargeMemory
cargo test --release --locked stage8_
cargo test --release --locked stage5_solid_and_geometry_benchmark -- --ignored --nocapture
pwsh -File benchmarks/components.ps1 -Check
```

O [inventário](../benchmarks/components-v1.json) registra versões, licenças declaradas e SHA-256 das dependências do lockfile, além de hashes dos artefatos locais de modelo e do manifesto do corpus. [Avisos e origens](components.md)
