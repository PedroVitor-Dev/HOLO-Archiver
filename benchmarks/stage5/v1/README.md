# Corpus HOLO da Etapa 5 · revisão 1

O arquivo [manifest.json](manifest.json) congela os 33 itens por caminho, tamanho e BLAKE3. Os snapshots são armazenados byte a byte. A bancada Rust materializa as amostras sintéticas offline, com sementes, quantidades e formatos registrados no manifesto. O teste regular recalcula cada hash e rejeita amostras idênticas por hash de arquivo inteiro.

| Divisão | Amostras | Bytes | Uso |
| --- | ---: | ---: | --- |
| Treino | 9 | 4.322.120 | Ajuste das frequências e dos pesos. |
| Validação | 9 | 2.301.115 | Diagnóstico separado do treino. |
| Teste | 12 | 3.516.567 | Comparação final dos arquivadores e do preditor. |
| Fora do domínio | 3 | 757.874 | JSON e logs com esquema diferente e controle binário de alta entropia. |

São 10.897.676 bytes ao todo. Os formatos cobrem código C e Rust, JSONL, SQL, logs e texto em português e inglês. Os snapshots do SQLite são do commit `8ed5e7365e6f12f427910188bbf6b254daad2ef6`, versão 3.50.4. A dedicação ao domínio público e as condições relacionadas constam no texto upstream preservado nesta pasta. [Mirror do SQLite](https://github.com/sqlite/sqlite/tree/8ed5e7365e6f12f427910188bbf6b254daad2ef6) · [Licença do snapshot](snapshots/sqlite/LICENSE.md)

Os snapshots do HOLO são do commit `98f3042e2b9cb13d33c6ce9b25c43be2204261fb`. O gerador, os textos sintéticos e os vetores experimentais seguem a licença do projeto. O manifesto registra a GPL-3.0-only, a licença do HOLO quando o corpus foi congelado. O projeto passou depois para a AGPL-3.0-only, e o manifesto continua igual porque qualquer alteração exige uma revisão nova do corpus. [Licença do HOLO](../../../LICENSE)

Os arquivos de código são separados por arquivo e subsistema. Há linguagem, projetos, documentação e convenções em comum entre divisões. Os conjuntos sintéticos da mesma família compartilham o esquema, com sementes e intervalos de IDs distintos. Os controles deslocados mudam o esquema e mantêm o tema operacional. O bloqueio por BLAKE3 detecta arquivos inteiros iguais. A revisão ainda pode conter trechos ou padrões semelhantes. Logs, JSONL e SQL são gerados. A revisão não contém logs de produção nem dados privados.

## Vetor inteiro congelado

O arquivo `neural-weights.bin` tem os 4.616 bytes do modelo de logs INT8 v1 treinado na divisão de treino. São 257 × 8 valores i8 da representação, 256 × 8 valores i8 da saída e 256 vieses i16 little-endian, nesta ordem. O arquivo `neural-reference.bin` tem os 2.516 bytes do fluxo aritmético dos primeiros 8.192 bytes de `test/synthetic/logs.log`.

| Artefato | SHA-256 |
| --- | --- |
| Pesos | `1f0fe07c5df8d510f16d8b16896ce7676f0a2d10b2bdb41ceed93ecaedfc1080` |
| Fluxo de referência | `eaee3abec8ff40f7494d49ff1b1ae24f7f7218ea20868a6d20f9e96906886f50` |

O teste recarrega os pesos congelados, compara a saída da inferência inteira direta e da LUT com o fluxo de referência e restaura os bytes originais. Os pesos ficam no corpus de teste. O treino em ponto flutuante ocorre apenas para produzir novas variantes. [Método e resultados](../../../docs/stage-5-corpus-results.md)
