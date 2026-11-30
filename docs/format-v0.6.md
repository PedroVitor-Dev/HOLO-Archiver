# Formato v0.6 e busca semântica offline

Desde a 1.0.0, a cópia v0.6 com índice opcional faz parte do formato estável. [Contrato de compatibilidade](release-format.md)

O comando `pack` mantém a saída v0.5. `holo index ORIGEM.holo DESTINO.holo` escreve uma cópia com magic `HOLO 00 06` a partir de v0.5 ou v0.6. A origem fica intacta. Leitores anteriores à v0.6 só abrem a cópia sem índice.

## Layout e integridade

A ordem física é cabeçalho, grupos de dados v0.5, segmentos protegidos do manifesto, grupo RaptorQ do índice e rodapé protegido. Os dados e os codecs seguem a v0.5. O rodapé mantém seus 50 bytes e aponta para o manifesto. O campo canônico `index` contém `size` e `digest` (BLAKE3 hexadecimal). O índice começa imediatamente após o manifesto protegido e ocupa um grupo próprio de até 256 KiB de payload. O digest vincula o grupo ao manifesto verificado pelo hash do rodapé.

O payload JSON v1 contém a versão, o BLAKE3 do vocabulário canônico, a identificação do tokenizador e a lista de trechos. Cada trecho contém o índice zero-based da entrada no manifesto, o deslocamento e o comprimento em bytes na entrada original, e os bits das dimensões de embedding. O payload guarda vetores e coordenadas. A prévia lê os bytes originais por essas coordenadas.

`list`, `preview` e `extract` funcionam sem carregar o grupo semântico. `verify` relata o estado do grupo `semantic-index` separadamente dos grupos de dados. `heal` preserva o índice quando ele é recuperável e gera uma cópia v0.5 sem índice quando o grupo se perdeu. A extração também funciona com um modelo incompatível.

## Modelo, formatos e limites

O modelo v1 vem incorporado ao binário. Usa um vocabulário bilíngue fixo de conceitos e sinônimos, normalização Unicode NFKD, remoção de marcas combinantes, caixa baixa e separação alfanumérica. Projeta o texto em um vetor binário e ranqueia por similaridade de cosseno. A cobertura depende do vocabulário incorporado. Esta versão usa um modelo de conceitos, com cobertura limitada para linguagem geral.

Os formatos aceitos são TXT, Markdown, logs, CSV, JSON e JSONL em UTF-8. A segmentação preserva offsets no texto original, divide em trechos de até 2.048 bytes em fronteiras UTF-8 e prioriza espaços próximos ao fim da janela. A geração cobre até 64 KiB por arquivo, 8 MiB no total e 1.024 trechos. Arquivos acima do limite são ignorados. O orçamento de 30 segundos para processamento de texto é conferido entre arquivos. A recriação dos grupos protegidos e a publicação da cópia têm custo adicional conforme o tamanho do contêiner.

O índice é opcional e os textos são processados localmente em memória. A geração usa uma cópia temporária do contêiner protegido para publicar a saída de forma atômica. Os trechos em texto puro ficam na memória durante o processamento.

## Validação local

A amostra controlada tem quatro documentos e quatro consultas em português e inglês, com um primeiro resultado esperado por consulta. O modo semântico acertou **4/4** em primeiro lugar e o modo exato encontrou **0/4** para essas paráfrases. O ensaio confirmou que a busca semântica lê apenas a área do índice e que as coordenadas abrem o trecho em memória.

Na execução Windows x64 em release, gerar a cópia levou cerca de **2,43 ms**, a consulta média levou **35,3 µs** e o contêiner cresceu **6.612 bytes**. Os tempos medem essa amostra pequena e excluem a prévia. O teste cobre perda de uma cápsula, sobrescrita e remoção total do grupo, extração e reparo sem índice, e incompatibilidade do modelo. A matriz de troca inclui um contêiner v0.6 com consulta cruzada.

```powershell
cargo test --release --locked semantic_index_ranks -- --nocapture
```
