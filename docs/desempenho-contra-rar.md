# Por que o HOLO ainda não supera o RAR em tamanho e velocidade

## A pergunta

Se um otimizador pudesse examinar milhares de maneiras de dividir, compactar, proteger e ler uma pasta, que organização escolheria para devolver **os mesmos bytes**, gastando menos espaço e menos tempo do que o RAR?

A aposta para o HOLO é escolher conjuntamente **o que compartilhar entre arquivos, onde colocar os dados e o que proteger em cada região**. Essa decisão determina quantos bytes o programa escreve, quantos precisa ler para abrir uma entrada e quanto trabalho fará para recuperar um dano.

## O que os testes já mostram

| Corpus misto congelado | Bytes |
| --- | ---: |
| Entrada original | 3.516.567 |
| HOLO automático, arquivo completo | 582.964 |
| Payload comprimido do HOLO antes da proteção | 356.859 |
| Cápsulas, símbolos de reparo e preenchimento da região de dados | 167.693 |
| Demais bytes do contêiner | 58.412 |
| RAR máximo sólido com recuperação de 10% | 364.842 |
| RAR máximo sólido sem registro de recuperação | 301.212 |

O HOLO terminou **218.122 B acima do RAR sólido com recuperação**, cerca de **59,8% maior**. Seu payload inteiro já consome **356.859 B**, deixando **7.983 B** para todos os demais custos se quisermos empatar com o RAR protegido mantendo o payload atual. O HOLO hoje gasta **226.105 B** além do payload. O desconto de um cabeçalho pequeno ou a troca isolada do tamanho do símbolo dificilmente fecha essa diferença. A capacidade de proteção dos perfis comparados é diferente. O tamanho do RAR sem recuperação também inclui sua estrutura de contêiner. [Decomposição do conjunto misto](schema-drift-and-solid.md)

Na candidata, a compactação estruturada automática já reduziu o próprio HOLO em **18,4%**, com p50 de pack de **68,56 ms** contra **78,97 ms** no perfil rápido, em sete rodadas da CLI. A comparação anterior indicou vantagem de tempo sobre o RAR normal, mas mediu o HOLO dentro do processo e o RAR como executável limitado a uma thread. A [linha de base pela CLI](#entrega-1--linha-de-base-pela-cli) mede agora os dois sob o mesmo protocolo. Em outra amostra, um binário de alta entropia de 100 MiB cresceu **47,3%** no perfil protegido do HOLO. [Perfil automático](structured-compression.md#perfil-automático-da-candidata) · [Tempos anteriores](stage-5-corpus-results.md) · [Alta entropia](stage-8-quality.md)

## O que impede a vitória

| Gargalo | Mecanismo e consequência |
| --- | --- |
| **Proteção com custo mínimo por grupo** | Os símbolos atuais têm 1.024 B e as cápsulas têm 1.102 B. Cada grupo recebe `ceil(K/3) + 4` reparos. Os quatro reparos fixos e o preenchimento pesam mais em grupos pequenos. Em conteúdo de alta entropia, sobra pouca compressão para compensar essa expansão. |
| **Deduplicação exige blocos exatamente iguais** | FastCDC e hits no hash ajudam quando reaparece o mesmo bloco. Um bloco parecido, com diferenças esparsas, ainda pode ser gravado inteiro. Isso é relevante em versões, backups e exportações. |
| **Blocos independentes perdem contexto** | O Zstd do HOLO recebe blocos separadamente. Campos e padrões compartilhados entre arquivos podem ficar fora de alcance. No ensaio misto anterior, agrupar por família quase não alterou o payload Zstd. Em versões próximas, o ganho do protótipo sólido foi grande. A seleção do grupo importa tanto quanto seu tamanho. |
| **A gravação faz vários trabalhos por bloco** | O empacotador lê, fatia, calcula hashes, avalia codecs e gera paridade. Cada parte compete pelo tempo total. A [linha de base](#entrega-1--linha-de-base-pela-cli) atribui o custo de cada fase com a CLI real. Acelerar uma etapa pequena dificilmente acelera todo o pack. |
| **A extração saudável ainda tem custos de transporte** | A leitura seletiva atual já usa símbolos fonte e só tenta reconstrução quando necessário. Ainda há buscas por bloco, alocação e cópia do quadro, validação da cápsula e do conteúdo, além de sincronização individual dos arquivos na extração de pastas. Em arquivos curtos, esses custos podem dominar. A [linha de base](#entrega-1--linha-de-base-pela-cli) mediu o peso de cada um, e a [entrega 2](#entrega-2--extração-de-pastas-com-gravação-paralela) atacou a gravação das saídas e as leituras. |

[Grupos RaptorQ do HOLO](format-v0.5.md) · [Leitura de grupos](../src/archive/shared.rs) · [Publicação dos arquivos](../src/archive/mod.rs)

## Proposta para o próximo contêiner experimental

**Plano de leitura e recuperação decidido no momento da compactação.** A hipótese é que o HOLO pode combinar um caminho de leitura saudável mais direto com proteção configurável e transformações escolhidas pelo custo físico final.

1. **Dados contíguos para leitura saudável.** Gravar as regiões fonte de forma que uma entrada possa ser lida com poucas operações de I/O. Guardar a paridade em regiões separadas e endereçáveis. Manter mapa de integridade por símbolo para identificar o que se perdeu, manifesto replicado ou fortemente protegido para localizar as regiões, e hash do conteúdo para confirmar a saída. Medir primeiro o efeito no contêiner e depois o efeito em leituras sequenciais e prévias. A perda de metadados, checksums e reparos entra na matriz de danos.
2. **Compartilhamento escolhido por arquivo.** Comparar quatro representações em amostras pequenas de cada região, armazenamento direto, Zstd, transformação de registros e referência a uma base semelhante com delta local. Agrupar sólidos somente onde o ganho sobreviver ao custo de checkpoints, índice e leitura seletiva. Limitar as dependências para que perder uma base não comprometa uma cadeia inteira de versões. Técnicas de transformação por tipo e de codificação delta têm precedentes. A hipótese do HOLO é escolher as duas junto com a disposição e a proteção do contêiner. [OpenZL, Meta Engineering](https://engineering.fb.com/2025/10/06/developer-tools/openzl-open-source-format-aware-compression-framework/) · [VCDIFF, RFC 3284](https://www.rfc-editor.org/info/rfc3284/)
3. **Paridade escolhida sob um contrato de recuperação.** Usar RaptorQ em regiões com orçamento explícito de reparo e simular a perda de cada região e rajadas que cruzam suas fronteiras. Ponderar dependências de alto impacto, como o manifesto e bases de delta. Um perfil só pode anunciar a recuperação demonstrada em testes. O RaptorQ fornece os símbolos de reparo. A distribuição física, o orçamento por região e a redundância dos metadados são decisões do formato HOLO. [RaptorQ, RFC 6330](https://www.rfc-editor.org/rfc/rfc6330)
4. **Um planejador barato e reprodutível.** Para cada alternativa, estimar bytes finais, tempo de CPU, leituras para prévia e extração, pico de memória e perda recuperável. Eliminar escolhas dominadas e selecionar, entre as restantes, a menor representação que respeite os limites do perfil. O escritor pode experimentar offline. O leitor recebe um plano explícito, versionado e com limites, e o executa em CPU comum. Começar com regras transparentes e busca clássica. Um modelo pequeno só entra se tomar decisões melhores em um corpus retido e pagar seu custo.

A pergunta inspirada por um computador quântico é útil porque expõe o problema combinatório. Podemos modelá-lo com restrições e comparar soluções por tamanho, tempo e risco de perda. Compressão de Schumacher trata fontes de estados quânticos. Para arquivos clássicos arbitrários, um esquema sem perda precisa distinguir todas as entradas possíveis, portanto algumas entradas não podem ficar menores. O ganho comercial está em aproveitar a estrutura dos arquivos reais e cobrar um custo de proteção coerente com o cenário de uso. [Schumacher, *Quantum coding*](https://doi.org/10.1103/PhysRevA.51.2738)

## Como transformar a proposta em código que melhora a candidata

| Entrega | Critério para continuar |
| --- | --- |
| **1. Medição de referência e perfis do motor** | Rodar ambos pela CLI nas mesmas pastas, incluindo pastas pequenas, versões, registros, mídias já comprimidas e binários de alta entropia. Separar arquivo saudável e danificado, caches quente e frio e configurações de threads. Medir p50/p95, RSS, tamanho final, bytes lidos para uma entrada e hashes da saída. Identificar a parcela de tempo de cada fase. |
| **2. Extração rápida no formato atual** | Reusar buffers e agrupar leituras de regiões adjacentes onde o perfil mostrar custo, mantendo as verificações, a publicação atômica e as garantias de escrita. Meta inicial proposta de **20% menos tempo p95** na extração de uma pasta com muitos arquivos pequenos, com memória limitada. Rodar regressões de prévia, extração seletiva e dano. |
| **3. Protótipo de formato em bancada** | Medir separadamente o layout com dados e paridade separados e o delta entre versões. Só então combinar os dois. Meta inicial proposta de **20% menos bytes** no corpus misto em relação aos 582.964 B atuais, com cobertura de recuperação medida equivalente e sem piorar mais de 10% o p95 do pack ou unpack nesse corpus. Medir também entradas fora dele e registrar regressões. |

O marco de engenharia é um resultado reproduzível, por família de entrada, no **arquivo completo** e no **tempo de ponta a ponta**. Os percentuais da tabela são metas de trabalho. A 1.0.0 só deve anunciar vantagem sobre o RAR nos cenários em que a comparação direta confirmar essa vantagem.

## Entrega 1 · Linha de base pela CLI

A bancada `cli_benchmark_against_rar` executa o HOLO e o RAR como processos, com o mesmo cronômetro, nas mesmas pastas e na mesma ordem. Cada rodada compacta a pasta, extrai tudo, extrai uma entrada do meio do arquivo e restaura uma cópia com 4 KiB alterados a 40% do tamanho. O HOLO lê através do dano com `unpack-dir`. O RAR precisa de `rar r` antes de `rar x`, e a medida soma os dois. Os tempos incluem a inicialização do processo. A bancada confere cada byte restaurado e registra o pico de working set e os bytes lidos pelo processo. Com cache frio, cada arquivo lido na operação é antes aberto sem buffer, o que faz o Windows descartar suas páginas do cache. As execuções do HOLO informam os tempos por fase com `HOLO_PROFILE`. [Bancada](../src/archive/codec/neural_experiment/cli_benchmark.rs) · [Fases](cli.md#medir-fases)

Ryzen 7 5700X com 8 núcleos e 16 threads, Windows 11 Pro 10.0.26300, NVMe WD Green SN350 de 2 TB com o Microsoft Defender em tempo real, Rust 1.99.1, RAR 7.23 x64 e HOLO no commit `37fe4e0`. Foram sete rodadas por operação e por cache. O p50 e o p95 usam o posto mais próximo, então o p95 é a pior das sete. O RAR rodou no padrão, `-m3 -s-`, e no máximo sólido com 10% de recuperação, `-m5 -s -rr10%`, com todas as threads ou com `-mt1`. O motor do HOLO usava uma thread.

| Família | Conteúdo | Arquivos | Bytes |
| --- | --- | ---: | ---: |
| Misto | Divisão de teste do corpus congelado da Etapa 5 | 12 | 3.516.567 |
| Arquivos pequenos | JSON, CSV, texto e Markdown de 300 B a 6 KB em 20 pastas | 2.000 | 6.233.079 |
| Versões | 30 revisões de `sqlite/expr.c`, cada uma com 12 linhas editadas | 30 | 7.768.291 |
| Registros | Log de 8 MiB e JSONL de 4 MiB | 2 | 12.582.992 |
| Mídia | Bytes aleatórios com assinaturas JPEG, PNG, MP4 e ZIP | 12 | 10.289.870 |
| Alta entropia | Binário aleatório | 1 | 33.554.432 |

### Tamanho final

| Família | HOLO | RAR m3 | RAR m5 sólido rr10 | HOLO / RAR m5 rr10 |
| --- | ---: | ---: | ---: | ---: |
| Misto | 582.964 B | 312.598 B | 364.842 B | 1,60× |
| Arquivos pequenos | 4.136.914 B | 2.082.205 B | 1.410.432 B | 2,93× |
| Versões | 2.583.094 B | 1.819.959 B | 75.914 B | 34,03× |
| Registros | 2.849.778 B | 1.872.200 B | 1.987.790 B | 1,43× |
| Mídia | 15.174.546 B | 10.291.214 B | 11.375.162 B | 1,33× |
| Alta entropia | 49.454.460 B | 33.554.598 B | 37.079.560 B | 1,33× |

O HOLO perdeu em tamanho nas seis famílias. Em mídia e alta entropia, a proteção acrescenta 47% a dados que não comprimem, contra 10% do registro de recuperação do RAR. Nas versões, a deduplicação exata eliminou só 31% dos bytes, porque as edições se espalham pelo arquivo e mudam a maioria dos blocos. O RAR sólido codificou as 30 revisões num fluxo só. A tabela usa o RAR m5 rr10 com `-mt1`. Com todas as threads, os tamanhos ficaram até 2,7% maiores.

### Tempo com cache quente

p50 / p95 em ms. As colunas do RAR m5 sólido rr10 usam todas as threads. Com `-mt1`, o pack desse perfil levou de 330 ms no misto a 4.698 ms na alta entropia. A extração ficou parecida, exceto em mídia e alta entropia, que levaram até o dobro.

| Família | Pack HOLO | Pack RAR m3 | Pack RAR m5 rr10 | Extração HOLO | Extração RAR m3 | Extração RAR m5 rr10 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Misto | 83,0 / 241,7 | 126,3 / 129,8 | 165,2 / 167,9 | 63,9 / 64,8 | 106,9 / 109,0 | 105,9 / 109,3 |
| Arquivos pequenos | 825,2 / 6.489,4 | 651,5 / 808,9 | 937,9 / 1.218,7 | 1.453,3 / 1.613,1 | 1.094,0 / 1.335,2 | 1.177,7 / 1.458,5 |
| Versões | 170,7 / 360,9 | 154,9 / 162,2 | 176,0 / 180,7 | 84,7 / 91,0 | 112,9 / 120,3 | 91,9 / 93,5 |
| Registros | 299,6 / 308,1 | 210,5 / 235,5 | 381,2 / 411,5 | 116,5 / 118,3 | 91,2 / 93,4 | 91,2 / 91,9 |
| Mídia | 133,0 / 194,8 | 209,7 / 219,6 | 332,2 / 350,5 | 80,5 / 82,3 | 91,3 / 95,2 | 103,7 / 105,2 |
| Alta entropia | 352,8 / 361,4 | 824,1 / 862,4 | 869,2 / 933,6 | 143,4 / 145,9 | 85,8 / 88,7 | 139,5 / 143,8 |

| Família | Uma entrada HOLO | Uma entrada RAR m3 | Uma entrada RAR m5 rr10 | Com dano HOLO | Com dano RAR m5 rr10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Misto | 30,8 / 33,0 | 89,1 / 90,3 | 92,9 / 96,0 | 65,9 / 76,8 | 196,6 / 201,1 |
| Arquivos pequenos | 38,6 / 41,1 | 87,5 / 111,4 | 93,3 / 120,1 | 1.538,1 / 1.836,7 | 1.276,6 / 1.562,7 |
| Versões | 28,0 / 28,8 | 75,3 / 80,2 | 76,4 / 80,1 | 82,0 / 91,4 | 167,3 / 173,3 |
| Registros | 89,8 / 94,7 | 86,5 / 90,9 | 86,3 / 89,0 | 120,3 / 129,0 | 178,2 / 183,1 |
| Mídia | 28,6 / 31,8 | 72,8 / 74,4 | 77,3 / 79,2 | 82,7 / 84,2 | 259,1 / 264,0 |
| Alta entropia | 140,6 / 148,5 | 87,9 / 89,5 | 141,2 / 147,1 | 150,6 / 154,5 | 722,8 / 734,0 |

O p95 de 6.489,4 ms no pack dos arquivos pequenos veio da primeira rodada, que abriu os arquivos recém-criados e pagou a varredura do antivírus. O RAR rodava depois e já os encontrava verificados. A bancada agora lê cada entrada uma vez antes de medir, e o [pack mais rápido](#pack-mais-rápido) usa essa versão. O RAR m3 não tem registro de recuperação e falhou nas sete restaurações com dano de cada família. O HOLO venceu a extração de uma entrada em quatro famílias. Nelas, levou de 28 a 39 ms, dos quais de 3 a 11 ms dentro da CLI. O resto foi criar e encerrar o processo. Também venceu a restauração com dano em cinco famílias, porque não precisa reconstruir o arquivo antes de extrair. O pico de working set do HOLO ficou entre 6,5 e 10,8 MiB. O RAR usou de 16 a 52 MiB na extração e de 27 a 597 MiB no pack.

### Cache frio

Com cache frio, a extração do HOLO subiu para 1.769,1 / 2.218,6 ms nos arquivos pequenos e para 253,6 / 292,9 ms na alta entropia. O RAR m3 ficou em 1.112,2 / 1.198,4 e 89,8 / 92,5 ms. O HOLO lia os símbolos fonte bloco a bloco e pulava os símbolos de reparo entre os grupos. Nesse padrão, a leitura antecipada do sistema não ajudava, e `archive-read` levou 114 ms para 37 MiB.

### Onde o HOLO gasta o tempo

Mediana dos tempos por fase com cache quente, em porcentagem do `total` informado pela CLI.

| Família | Pack | Extração |
| --- | --- | --- |
| Misto | `encode` 69%, `scan` 7%, `protect` 6% | `sync` 21%, `decode` 20%, `output-create` 12% |
| Arquivos pequenos | `encode` 45%, `scan` 39%, `source-read` 5% | `sync` 50%, `output-create` 31%, `output-write` 8% |
| Versões | `encode` 75%, `protect` 8%, `scan` 4% | `sync` 23%, `decode` 18%, `output-write` 13% |
| Registros | `encode` 85%, `protect` 4%, `chunk-hash` 3% | `decode` 56%, `output-write` 8%, `sync` 8% |
| Mídia | `protect` 62%, `chunk-hash` 8%, `sync` 7% | `capsule-check` 26%, `sync` 16%, `output-write` 12% |
| Alta entropia | `protect` 64%, `chunk-hash` 8%, `sync` 8% | `capsule-check` 36%, `content-check` 16%, `output-write` 16% |

O `encode` dos arquivos pequenos, das versões e do misto gasta a maior parte do tempo no codec aritmético, que não venceu em nenhum bloco dessas famílias. Blocos de texto de até 4 KiB pulam a sondagem e vão direto para a tentativa completa. Nos blocos maiores, a sondagem codifica 4 KiB antes de decidir. Um binário de teste que pula o codec aritmético gerou arquivos idênticos e mudou o p50 de cinco rodadas assim:

| Família | Tentativas completas | `encode` | Pack |
| --- | ---: | ---: | ---: |
| Misto | 0 | 35,8 → 14,9 ms | 102,7 → 81,8 ms |
| Arquivos pequenos | 314 | 368,1 → 47,2 ms | 858,0 → 500,4 ms |
| Versões | 0 | 109,6 → 22,0 ms | 198,3 → 107,9 ms |

Esses tempos de pack incluem um script intermediário que guardou o resumo da CLI. O [pack mais rápido](#pack-mais-rápido) aplica essa conclusão sem mudar nenhuma escolha. O `scan` abre os metadados de cada arquivo três vezes. Nos arquivos pequenos, o manifesto protegido ocupa 1.024.860 B, 24,8% do arquivo final. Na extração, ler, conferir e decodificar o `.holo` custou cerca de 3% do tempo. O resto foi criar, gravar e sincronizar 2.000 arquivos, um de cada vez. Nos dados incompressíveis, o `capsule-check` calcula o BLAKE3 de cada cápsula de 1.102 B. Nos blocos armazenados sem compressão, o hash do payload e o do conteúdo cobrem os mesmos bytes.

## Entrega 2 · Extração de pastas com gravação paralela

A thread principal continua lendo e conferindo cada bloco e o hash de cada arquivo. Os arquivos de até 1 MiB são restaurados em memória e entregues a quatro threads de saída, que os criam, gravam e sincronizam com o disco. No máximo 16 MiB ficam esperando na fila. Arquivos maiores continuam gravados em fluxo pela thread principal, e só a sincronização vai para uma thread de saída. A pasta temporária só é publicada depois que todas as sincronizações terminam. Se um hash não confere ou uma gravação falha, o trabalho pendente é descartado e nada é publicado. O resgate usa o mesmo caminho. [Gravação das saídas](../src/archive/output.rs) · [ADR-006](decisions.md#adr-006--saídas-da-extração-em-threads-auxiliares)

| Threads de saída | 1 | 2 | 4 | 8 | 16 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Arquivos pequenos, p50 | 1.419,5 ms | 804,0 ms | 577,5 ms | 581,6 ms | 557,5 ms |
| Arquivos pequenos, p95 | 1.432,1 ms | 820,4 ms | 592,3 ms | 586,0 ms | 567,4 ms |

Acima de quatro threads, o tempo somado de `output-create` cresceu de 0,9 s para 6,8 s, porque a criação de arquivos passou a disputar o sistema de arquivos. O padrão ficou em quatro.

### Leitura antecipada por grupo

Quando o leitor pede o próximo bloco novo na ordem do arquivo, a leitura também traz o restante dos símbolos fonte do grupo, até 282 KB. Os blocos seguintes saem dessa janela. As cápsulas, o hash do payload e a recuperação pelo grupo continuam iguais. A prévia não lê adiante. Com cache frio, o `archive-read` da alta entropia caiu de 113,7 para 27,3 ms, o da mídia de 41,0 para 11,1 ms e o dos registros de 23,9 para 1,7 ms. A extração completa leu menos bytes, porque não relê as cápsulas da fronteira entre blocos: 3,17 MiB em vez de 5,28 MiB nos arquivos pequenos. A extração de uma entrada com vários blocos pode ler até um grupo a mais. No misto, foram 0,22 MiB em vez de 0,08 MiB, sem mudança de tempo. [Leitura dos grupos](../src/archive/shared.rs)

### Resultado

p50 / p95 da extração completa, em ms. A coluna de depois inclui as duas mudanças. As colunas do RAR repetem a linha de base.

| Família | Cache | HOLO antes | HOLO depois | RAR m3 | RAR m5 sólido rr10 |
| --- | --- | ---: | ---: | ---: | ---: |
| Misto | quente | 63,9 / 64,8 | 45,0 / 45,5 | 106,9 / 109,0 | 105,9 / 109,3 |
| Arquivos pequenos | quente | 1.453,3 / 1.613,1 | 586,6 / 666,4 | 1.094,0 / 1.335,2 | 1.177,7 / 1.458,5 |
| Versões | quente | 84,7 / 91,0 | 55,8 / 56,5 | 112,9 / 120,3 | 91,9 / 93,5 |
| Registros | quente | 116,5 / 118,3 | 113,0 / 154,8 | 91,2 / 93,4 | 91,2 / 91,9 |
| Mídia | quente | 80,5 / 82,3 | 63,4 / 64,6 | 91,3 / 95,2 | 103,7 / 105,2 |
| Alta entropia | quente | 143,4 / 145,9 | 139,6 / 149,8 | 85,8 / 88,7 | 139,5 / 143,8 |
| Misto | frio | 64,6 / 75,6 | 39,8 / 41,1 | 105,7 / 110,3 | 105,9 / 112,3 |
| Arquivos pequenos | frio | 1.769,1 / 2.218,6 | 576,4 / 597,6 | 1.112,2 / 1.198,4 | 1.187,5 / 1.305,1 |
| Versões | frio | 96,2 / 103,7 | 52,2 / 55,4 | 113,6 / 125,0 | 92,3 / 99,4 |
| Registros | frio | 137,2 / 155,2 | 107,6 / 114,4 | 90,2 / 92,6 | 91,1 / 94,6 |
| Mídia | frio | 113,6 / 125,1 | 68,4 / 71,3 | 90,0 / 93,4 | 104,5 / 110,7 |
| Alta entropia | frio | 253,6 / 292,9 | 158,8 / 162,8 | 89,8 / 92,5 | 147,8 / 151,2 |

A meta da entrega era 20% menos tempo p95 na extração de uma pasta com muitos arquivos pequenos. O p95 caiu 58,7% com cache quente e 73,1% com cache frio, e a extração ficou mais rápida que a do RAR nos dois perfis. A restauração com dano dos arquivos pequenos caiu de 1.538,1 / 1.836,7 para 585,5 / 619,9 ms. O pico de working set da extração subiu de 9,3 para 14,8 MiB nos arquivos pequenos e não passou de 15,2 MiB em nenhuma família. A extração de uma entrada e o pack só variaram dentro do ruído entre rodadas.

Com sete rodadas, o p95 é a pior delas e varia bastante. Nas famílias de arquivos grandes, rodadas alternadas dos dois binários, com 11 medições cada, deram p50 igual ou melhor para a versão nova. O p95 oscilou na mesma faixa nos dois. O binário antigo marcou 94,6 e 173,9 ms em duas rodadas da extração de versões. O pack, cujo código não mudou, variou até 26% no p95 entre as sessões. Com cache quente, o HOLO continua atrás do RAR m3 em registros e alta entropia. Na alta entropia, `capsule-check` e `content-check` dominam a leitura saudável. Nos registros, domina o `decode`.

## Pack mais rápido

### Pack sem tentativas perdidas

Cada contexto binário do preditor começa em `[1, 1]` e soma um por bit. Uma sequência com `k` uns em `m` bits recebe, então, a probabilidade `k! (m - k)! / (m + 1)!`, em qualquer ordem. O comprimento ideal do bloco sai das contagens de pares de bytes, sem rodar o codificador. O cálculo é exato enquanto nenhum contexto chega à reescala de 4.096. Com uma margem de 16 bits para o arredondamento inteiro e o bit final, ele é um limite inferior do tamanho que o codificador devolve. Nos testes, ficou no máximo 4 bytes abaixo do real. O roteador pula a sondagem quando o limite já perde do Zstd no prefixo. Pula também a tentativa completa quando o limite não conseguiria reduzir, ao mesmo tempo, o payload e o quadro protegido, como a escolha exige. A escolha de cada bloco continua a mesma. Os contêineres das seis famílias e das quatro divisões do corpus da Etapa 5 saíram idênticos byte a byte, no perfil padrão e no rápido. Nos arquivos pequenos, as 314 tentativas completas caíram para zero. [Estimador](../src/archive/codec/arithmetic.rs) · [Roteamento](format-v0.4.md#roteamento-automático)

### Uma abertura a menos por arquivo

No Windows, consultar metadados pelo caminho custa uma abertura completa, e o pack fazia duas consultas por arquivo além da abertura para leitura. Agora a listagem da pasta identifica os arquivos comuns. Cada um é aberto sem seguir links, e o próprio handle fornece os metadados iniciais. Links e outros pontos de nova análise continuam recusados pelos atributos do handle. A conferência final pelo caminho, que detecta um arquivo trocado durante a leitura, continua igual. No Unix, a ordem `lstat` e depois abertura foi mantida, porque o `lstat` é barato e evita bloquear num FIFO. Com essa mudança, o `scan` dos arquivos pequenos caiu de cerca de 300 para 197 ms. [Empacotamento](../src/archive/writer.rs)

### Resultado do pack

p50 / p95 em ms, com cache quente e as entradas lidas uma vez antes de medir. Os tamanhos não mudaram.

| Família | HOLO antes | HOLO depois | RAR m3 | RAR m5 sólido rr10 | RAR m5 sólido rr10, 1 thread |
| --- | ---: | ---: | ---: | ---: | ---: |
| Misto | 75,6 / 81,4 | 53,9 / 55,1 | 107,4 / 110,4 | 142,7 / 145,4 | 286,4 / 311,2 |
| Arquivos pequenos | 818,8 / 831,3 | 419,4 / 436,9 | 639,7 / 656,4 | 916,4 / 944,6 | 1.228,8 / 1.267,2 |
| Versões | 163,2 / 168,0 | 88,7 / 91,9 | 149,7 / 152,0 | 166,3 / 169,5 | 359,8 / 391,8 |
| Registros | 290,6 / 306,9 | 289,0 / 295,7 | 197,2 / 210,6 | 322,9 / 374,8 | 1.871,7 / 1.991,2 |
| Mídia | 132,5 / 137,1 | 131,7 / 133,5 | 205,2 / 222,7 | 315,7 / 330,6 | 1.088,4 / 1.105,6 |
| Alta entropia | 354,9 / 364,0 | 352,9 / 371,4 | 779,6 / 816,8 | 814,3 / 850,1 | 4.542,3 / 4.611,8 |

O pack dos arquivos pequenos caiu 49% no p50 e 47% no p95. O do misto caiu 29%, e o das versões, 46%. O motor do HOLO continua usando uma thread, e mesmo assim ficou mais rápido que o RAR m3 com todas as threads em cinco famílias. Nos registros, o `encode` ainda leva 85% do pack. Ele inclui o Zstd de referência e 632 tentativas do codec colunar, que venceu em 592 blocos.

## Entrega 3 · Protótipo de formato em bancada

A bancada `format_prototype_against_release` planeja cada família como a CLI: a mesma ordem de varredura, o FastCDC, a deduplicação e o roteamento com a compactação estruturada automática. O plano é gravado no contêiner da release ou num contêiner de bancada. Cada variante compacta a partir do disco e restaura para o disco no mesmo processo, e a bancada confere cada byte restaurado. Sem delta, o contêiner atual escrito pela bancada reproduz byte a byte o arquivo de `pack_path_with_options`, então todas as variantes partem do mesmo payload. Nada mudou no formato gravado pelo `pack`. [Bancada](../src/archive/codec/neural_experiment/format_prototype.rs)

### Contêiner com regiões separadas

| Região | Conteúdo |
| --- | --- |
| Cabeçalho, 32 B | Marcador, posição da cópia A, comprimento do arquivo e checksum |
| Região fonte | Payloads dos blocos em sequência, sem cabeçalho nem preenchimento |
| Metadados, cópia A | Os K símbolos fonte dos metadados e dois de reparo |
| Região de paridade | Símbolos de reparo RaptorQ de cada grupo, em sequência |
| Metadados, cópia B | Outros K + 2 símbolos de reparo dos metadados |

A leitura saudável de um bloco é uma leitura contígua da região fonte, seguida da decodificação e do hash do conteúdo. Não há cápsula nem hash do payload para conferir antes. O mapa de integridade guarda 8 B do BLAKE3 de cada símbolo fonte e de reparo, e só entra quando um bloco não confere ou no `verify`. Os metadados reúnem o mapa e um manifesto binário com inteiros variáveis, caminhos com prefixo compartilhado e hashes brutos. O tamanho de cada arquivo vem dos blocos, e um arquivo de um bloco só reaproveita o hash do bloco. O conjunto é compactado com Zstd 9 e codificado em RaptorQ em cápsulas de 1.076 B, que se identificam sozinhas. Qualquer uma das cópias decodifica os metadados. Quando um símbolo não confere na posição esperada, o leitor tenta os deslocamentos que observou nas cópias e no comprimento do arquivo, o que cobre um deslocamento por arquivo. [Contêiner](../src/archive/codec/neural_experiment/format_prototype/split.rs)

A variante **layout** mantém a proteção da release: grupos de até 256 KiB de payload, com ceil(K/3) + 4 símbolos de reparo. A variante **agrupado** usa a mesma regra em grupos de até 4 MiB. Como a paridade fica longe dos dados, uma rajada atinge os símbolos fonte ou os de reparo de um grupo, quase nunca os dois.

### Delta entre versões

Para cada bloco novo e compressível, o delta procura um bloco anterior com os mesmos 64 bytes iniciais ou finais. Uma edição no meio do bloco preserva as duas bordas, porque o FastCDC corta onde os bytes anteriores coincidem. O bloco é compactado com Zstd 3, usando o conteúdo da base como dicionário. O delta só fica quando economiza 1/16 do payload roteado e pelo menos 32 B. A profundidade de um bloco conta as bases que o leitor decodifica antes dele. Quando o melhor candidato já está no limite de oito, o bloco começa uma cadeia nova, codificado sozinho. Recorrer a uma base mais antiga formaria uma estrela em torno da primeira versão, e perder um bloco dela derrubaria as 30 versões. Blocos armazenados sem compressão não usam nem viram base. A variante **delta** grava esse plano no contêiner atual, e a **combinado**, no agrupado. [Delta](../src/archive/codec/neural_experiment/format_prototype/delta.rs)

### Como foi medido

Mesma máquina da [entrega 1](#entrega-1--linha-de-base-pela-cli), com o HOLO no commit `547cf22`. Os tempos medem pack e extração no mesmo processo, com cache quente, sem os 20 a 25 ms de criar o processo da CLI. Os tempos do misto vêm de 21 rodadas, e os das outras famílias, de sete, em que o p95 é a pior rodada. A linha da release usa `pack_path_with_options` e `extract_directory`, que conferem também os metadados de cada arquivo de origem antes e depois da leitura. Isso custa cerca de 3 ms no misto, e por isso as variantes se comparam com o **atual**, o mesmo contêiner escrito pela bancada. A família `stage5`, com as 33 entradas do corpus, restaurou byte a byte em todas as variantes.

### Tamanho final

Bytes do arquivo completo. A última coluna compara o combinado com o RAR m5 sólido com 10% de recuperação da [linha de base](#tamanho-final), que ficava de 1,33× a 34,03× menor que o HOLO.

| Família | Atual | Layout | Agrupado | Delta | Combinado | Combinado / RAR m5 rr10 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Misto | 582.964 | 511.739 | 506.619 | 580.760 | 505.041 (−13,4%) | 1,38× |
| Arquivos pequenos | 4.136.914 | 3.104.035 | 3.066.147 | 4.136.914 | 3.066.147 (−25,9%) | 2,17× |
| Versões | 2.583.094 | 2.383.127 | 2.354.455 | 448.520 | 368.748 (−85,7%) | 4,86× |
| Registros | 2.849.778 | 2.548.663 | 2.517.839 | 2.849.778 | 2.517.839 (−11,6%) | 1,27× |
| Mídia | 15.174.546 | 14.189.502 | 14.009.070 | 15.174.546 | 14.009.070 (−7,7%) | 1,23× |
| Alta entropia | 49.454.460 | 46.257.232 | 45.661.768 | 49.454.460 | 45.661.768 (−7,7%) | 1,23× |

| Misto | Payload | Reparos, cabeçalhos e preenchimento | Metadados | Total |
| --- | ---: | ---: | ---: | ---: |
| Atual | 356.859 | 167.693 | 58.412 | 582.964 |
| Layout | 356.859 | 129.024 | 25.856 | 511.739 |
| Agrupado | 356.859 | 123.904 | 25.856 | 506.619 |
| Combinado | 356.305 | 122.880 | 25.856 | 505.041 |

No misto, o layout tirou 38.669 B de cabeçalhos de cápsula e preenchimento, porque cada símbolo de 1.024 B deixou de levar 78 B. Os metadados caíram de 58.412 para 25.856 B nas duas cópias, incluindo 3,7 KB de mapa. Juntar os dois grupos num só poupou mais cinco símbolos de reparo. Nos arquivos pequenos, os metadados foram de 1.031.478 para 221.688 B. Em mídia e alta entropia, o mapa duplicado fez os metadados crescerem, de 181.836 para 275.488 B e de 557.618 para 880.200 B, mas o fim dos cabeçalhos de cápsula reduziu a proteção em 4,1 MB na alta entropia. O delta só encontrou bases nas versões, e em um bloco do misto.

### Tempo

Misto, 21 rodadas, p50 / p95 em ms. A restauração com dano altera 4 KiB a 40% do arquivo, como na bancada da CLI. A extração de uma entrada decodificou 4 blocos em todas as variantes.

| Variante | Pack | Extração | Uma entrada | Com dano |
| --- | ---: | ---: | ---: | ---: |
| Release | 26,7 / 28,5 | 18,9 / 20,2 | 2,3 / 3,5 | 20,2 / 21,8 |
| Atual | 23,9 / 25,8 | 19,4 / 20,6 | 2,2 / 4,2 | 20,2 / 26,8 |
| Layout | 24,1 / 25,9 | 18,9 / 20,9 | 2,2 / 3,8 | 19,2 / 21,7 |
| Agrupado | 23,3 / 25,7 | 18,4 / 20,3 | 2,1 / 3,2 | 19,5 / 23,9 |
| Delta | 26,3 / 30,0 | 18,9 / 20,9 | 2,5 / 3,3 | 20,4 / 23,8 |
| Combinado | 24,8 / 25,8 | 18,2 / 19,1 | 2,0 / 3,5 | 18,9 / 21,0 |

Demais famílias, sete rodadas, p50 / p95 em ms.

| Família | Operação | Atual | Layout | Agrupado | Delta | Combinado |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Arquivos pequenos | pack | 292,1 / 329,0 | 287,0 / 299,8 | 292,2 / 325,5 | 288,1 / 309,2 | 282,0 / 292,0 |
| Arquivos pequenos | extração | 770,2 / 856,7 | 773,2 / 819,1 | 782,8 / 847,7 | 774,8 / 815,3 | 785,8 / 799,8 |
| Arquivos pequenos | com dano | 804,2 / 867,4 | 771,7 / 816,1 | 723,8 / 791,6 | 754,1 / 852,7 | 743,1 / 773,9 |
| Versões | pack | 54,2 / 65,5 | 53,5 / 57,1 | 56,4 / 66,6 | 63,1 / 70,1 | 64,7 / 81,4 |
| Versões | extração | 32,8 / 35,8 | 32,0 / 32,7 | 31,1 / 35,9 | 28,3 / 30,0 | 26,6 / 34,9 |
| Versões | com dano | 34,1 / 37,9 | 30,9 / 34,0 | 38,0 / 41,9 | 28,6 / 34,5 | 28,4 / 30,9 |
| Registros | pack | 229,8 / 254,8 | 227,6 / 253,6 | 222,1 / 237,7 | 231,0 / 249,1 | 229,6 / 255,5 |
| Registros | extração | 75,5 / 133,4 | 69,4 / 87,2 | 69,4 / 146,1 | 71,6 / 88,7 | 71,4 / 97,9 |
| Registros | com dano | 74,6 / 118,0 | 67,5 / 88,1 | 76,1 / 87,5 | 77,3 / 90,9 | 76,9 / 102,2 |
| Mídia | pack | 91,0 / 94,5 | 80,8 / 87,7 | 87,1 / 97,6 | 94,6 / 252,1 | 88,4 / 104,3 |
| Mídia | extração | 38,6 / 41,2 | 26,6 / 31,0 | 28,7 / 34,5 | 38,7 / 42,0 | 28,2 / 28,5 |
| Mídia | com dano | 37,1 / 41,0 | 29,0 / 33,4 | 51,0 / 63,3 | 37,9 / 39,2 | 50,3 / 60,0 |
| Alta entropia | pack | 323,5 / 406,5 | 291,8 / 324,0 | 330,7 / 387,7 | 352,6 / 419,3 | 323,4 / 355,4 |
| Alta entropia | extração | 130,9 / 135,4 | 84,0 / 89,5 | 85,1 / 99,2 | 120,4 / 128,6 | 91,5 / 212,1 |
| Alta entropia | com dano | 121,7 / 124,4 | 80,6 / 90,8 | 104,9 / 113,8 | 123,1 / 148,4 | 113,5 / 121,0 |

Sem cápsulas e sem o hash do payload, a extração caiu 31% na mídia e 36% na alta entropia, no p50. O pack do layout ficou 11% e 10% mais rápido nelas, por não calcular o checksum de cada cápsula. Nas outras famílias, sem delta, pack e extração variaram dentro do ruído entre rodadas, e alguns p95 de sete rodadas passaram do dobro do p50. O delta deixou o pack das versões 19% mais lento no p50, de 54,2 para 64,7 ms, e a extração 19% mais rápida. A extração de uma versão decodificou 59 blocos em vez de 12, e levou 4,1 ms em vez de 3,6 ms. Um grupo de 4 MiB custa mais para reconstruir: a restauração com dano da mídia subiu de 37,1 para 51,0 ms no agrupado, enquanto a do layout caiu para 29,0 ms.

### Cobertura de recuperação

A matriz repete os padrões da [v0.3](format-v0.3.md#matriz-de-danos-no-windows) e da [v0.5](format-v0.5.md#teste-integrado-com-vários-grupos) na área de dados: unidades sorteadas, uma rajada contígua e unidades concentradas grupo a grupo, com 5%, 10%, 20% e 30%. As unidades são cápsulas no atual e símbolos no protótipo. Cada padrão roda com dois orçamentos. O **absoluto** apaga os mesmos bytes que o atual perderia, como a v0.5 comparou layouts. O **relativo** apaga a mesma fração de cada arquivo, como a matriz da v0.3 e o registro de recuperação do RAR. Uma recuperação integral restaura todos os arquivos com os hashes conferidos. Foram 12 sementes por célula, e 4 em mídia e alta entropia. Para fugir da grade de 5 pontos, a bancada também acha, por bisseção, o maior dano que cada semente ainda restaura por inteiro. O leitor atual da bancada concordou com o leitor da release em todos os casos.

| Misto, orçamento absoluto | Atual | Layout | Agrupado | Combinado |
| --- | ---: | ---: | ---: | ---: |
| Sorteado 5%, 10% e 20% | 36/36 | 36/36 | 36/36 | 36/36 |
| Sorteado 30% | 0/12 | 0/12 | 0/12 | 0/12 |
| Contíguo 10% | 8/12 | 12/12 | 12/12 | 12/12 |
| Contíguo 20% | 0/12 | 3/12 | 12/12 | 12/12 |
| Concentrado 10% | 6/12 | 6/12 | 12/12 | 12/12 |
| Concentrado 20% | 0/12 | 0/12 | 12/12 | 12/12 |
| Rajada de 10% sobre cada fronteira de região ou grupo | 1/3 | 5/5 | 3/3 | 3/3 |
| Últimos 58.412 B, o manifesto e o rodapé atuais | 0/1 | 1/1 | 1/1 | 1/1 |
| Metade das cápsulas de metadados | 0/12 | 12/12 | 12/12 | 12/12 |
| Manifesto ou cópia A inteira | 0/1 | 1/1 | 1/1 | 1/1 |
| Todos os reparos | 1/1 | 1/1 | 1/1 | 1/1 |
| 777 B inseridos ou 433 B removidos no meio, 1.139 B a menos no início, 1.119 B a menos no fim | 4/4 | 4/4 | 4/4 | 4/4 |

Mediana, entre as sementes, do maior dano restaurado, em % da área de dados, com orçamento relativo. No combinado, o mínimo entre as sementes coincidiu com a mediana, exceto na mídia: 24,0% no sorteado e 4,5% no concentrado. No atual, os mínimos ficaram até 2,5 pontos abaixo, e 11,5 pontos no contíguo do misto, com 7,0%.

| Família | Sorteado, atual | Sorteado, combinado | Contíguo, atual | Contíguo, combinado | Concentrado, atual | Concentrado, combinado |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Misto | 25,5% | 25,5% | 18,5% | 25,0% | 7,5% | 25,5% |
| Arquivos pequenos | 22,5% | 25,0% | 3,0% | 25,0% | 3,0% | 25,0% |
| Versões | 23,5% | 25,5% | 3,5% | 25,5% | 3,5% | 25,5% |
| Registros | 22,5% | 25,0% | 3,5% | 25,0% | 3,5% | 25,0% |
| Mídia | 21,0% | 24,5% | 0,5% | 10,0% | 0,5% | 10,0% |
| Alta entropia | 19,5% | 24,0% | 0,0% | 3,0% | 0,0% | 3,0% |

Com a mesma razão de reparo, o agrupado manteve ou ampliou o limiar em todas as famílias e padrões. Na rajada e no dano concentrado, o ganho vem do tamanho do grupo: no atual, perder mais de 90 cápsulas de um mesmo grupo de 256 KiB já o torna irrecuperável. O layout com grupos de 256 KiB melhorou pouco nas rajadas, porque elas atingem os símbolos fonte ou os reparos de um grupo, não os dois. Com orçamento absoluto, o dano sorteado tolerado pelo combinado no misto caiu de 25,5% para 23,0%: o arquivo é 13% menor e a paridade acompanha o payload. Nas demais famílias, o agrupado ficou no máximo meio ponto abaixo do atual nessa leitura, ou acima. As versões com delta só suportam 3% nela, porque o arquivo ficou 7× menor. Em todas as famílias, o protótipo sobreviveu à perda da cópia A inteira e de metade das cápsulas de metadados, que derrubam o atual. A rajada de 10% sobre cada fronteira derrubou o atual em todas as fronteiras das outras cinco famílias, e o agrupado passou em 3 de 3 nos arquivos pequenos, nas versões e nos registros, 5 de 7 na mídia e 8 de 19 na alta entropia.

### Profundidade das cadeias

Versões no contêiner agrupado, com a profundidade máxima de cada cadeia de delta. Decodificados é o pior caso, entre as versões, de blocos decodificados por bloco da própria versão. As duas últimas colunas contam as versões perdidas quando um único bloco se perde, sozinho ou junto com os que dependem dele. [Bancada das cadeias](../src/archive/codec/neural_experiment/format_prototype/chains.rs)

| Profundidade | Arquivo | Blocos com delta | Decodificados | Versões perdidas, pior caso | Versões perdidas, média |
| ---: | ---: | ---: | ---: | ---: | ---: |
| Sem delta | 2.354.455 | 0 | 1,00× | 21 | 1,80 |
| 1 | 1.230.066 | 100 | 1,69× | 24 | 2,60 |
| 2 | 871.413 | 133 | 2,55× | 24 | 3,63 |
| 4 | 561.936 | 158 | 3,38× | 28 | 4,97 |
| 8 | 368.748 | 177 | 5,83× | 30 | 7,57 |
| 16 | 247.605 | 186 | 10,33× | 30 | 12,29 |
| Sem limite | 198.349 | 191 | 15,31× | 30 | 14,95 |

Sem delta, um bloco que não mudou entre 21 versões já leva as 21 quando se perde. O delta acrescenta as versões encadeadas depois dele, e o limite contém essa soma: com profundidade 8, a perda de um bloco custa 7,6 versões em média, contra 15 sem limite. Antes de a cadeia recomeçar no limite, a busca recuava para bases mais antigas. O arquivo com profundidade 4 ficava em 336.915 B, mas um bloco da primeira versão sustentava as 30. No misto, um bloco ganhou base, e nos arquivos pequenos e nos registros, nenhum.

### Tamanho do grupo

Grupos maiores toleram rajadas maiores, porque cerca de um terço de cada grupo é reparo, mas custam mais para reconstruir. A bancada repetiu as famílias com grupos de 1, 2 e 4 MiB. No misto, todos formam um grupo só e geram o mesmo arquivo. A primeira rodada mostrou outro problema. O fechamento guloso, o mesmo da release, pode deixar o último grupo com poucos KB e poucos reparos. Nos arquivos pequenos com grupos de 2 MiB, ele ficou com cerca de 35 KB, e no pior caso um dano concentrado de 0,5% já derrubava o arquivo. A variante **equilibrada** junta o último grupo ao anterior quando ele fica abaixo de metade do limite, e divide os dois ao meio, numa fronteira de bloco.

Grupos equilibrados, exceto os de 256 KiB, que seguem a regra da release. Os limiares são da pior semente, com orçamento relativo, e o sorteado é a mediana. A última coluna é o p50 da restauração com 4 KiB alterados.

| Família | Grupo | Arquivo | Rajada | Concentrado | Sorteado | Com dano |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Mídia | atual | 15.174.546 | 0,5% | 0,5% | 21,0% | 37,8 ms |
| Mídia | 256 KiB | 14.189.502 | 0,5% | 0,5% | 21,0% | 28,0 ms |
| Mídia | 1 MiB | 14.042.966 | 2,5% | 2,5% | 23,0% | 34,3 ms |
| Mídia | 2 MiB | 14.021.462 | 5,0% | 4,5% | 23,5% | 38,5 ms |
| Mídia | 4 MiB | 14.009.070 | 7,0% | 7,0% | 24,5% | 44,8 ms |
| Alta entropia | atual | 49.454.460 | 0,0% | 0,0% | 19,5% | 112,9 ms |
| Alta entropia | 256 KiB | 46.257.232 | 0,0% | 0,0% | 19,5% | 72,4 ms |
| Alta entropia | 1 MiB | 45.771.440 | 0,5% | 0,5% | 21,5% | 79,1 ms |
| Alta entropia | 2 MiB | 45.697.608 | 0,5% | 1,5% | 23,5% | 89,7 ms |
| Alta entropia | 4 MiB | 45.661.768 | 3,0% | 3,0% | 24,0% | 98,3 ms |
| Arquivos pequenos | atual | 4.136.914 | 3,0% | 0,5% | 22,5% | 701,1 ms |
| Arquivos pequenos | 256 KiB | 3.104.035 | 3,0% | 0,5% | 22,5% | 718,2 ms |
| Arquivos pequenos | 1 MiB | 3.074.339 | 9,0% | 6,0% | 23,5% | 684,2 ms |
| Arquivos pequenos | 2 MiB | 3.070.243 | 12,5% | 12,5% | 24,5% | 703,2 ms |
| Arquivos pequenos | 4 MiB | 3.066.147 | 25,0% | 25,0% | 25,0% | 710,9 ms |

Nas versões e nos registros, o payload forma dois grupos de 1 MiB ou um de 2 MiB. O pior caso da rajada foi de 9,5% e 10,5% com 1 MiB, e de 25% com 2 ou 4 MiB. A restauração com dano levou de 37,5 a 38,0 ms nas versões e de 78,5 a 83,7 ms nos registros, contra 32,9 e 72,3 ms do atual, porque o grupo reconstruído tem de 1 a 1,8 MB. O equilíbrio pesou mais que o tamanho. Sem ele, os arquivos pequenos com 2 MiB toleravam 0,5% de dano concentrado no pior caso. Com ele, 12,5%. Com 2 MiB equilibrados, a restauração com dano da mídia ficou no nível do atual e a da alta entropia, 21% mais rápida, e todo arquivo com até 2 MiB de payload forma um grupo só, com 25% de tolerância a rajadas. Os arquivos ficaram no máximo 0,13% maiores que com 4 MiB, nos arquivos pequenos. As tabelas anteriores usam 4 MiB sem equilíbrio.

### A meta da entrega

A meta era chegar a 466.371 B no misto, 20% abaixo dos 582.964 B atuais, com cobertura medida equivalente e no máximo 10% de piora no p95 do pack e da extração. O combinado ficou em 505.041 B, 13,4% abaixo. Sua cobertura ficou igual ou maior em todas as células e limiares da leitura relativa, e o p95 empatou no pack e caiu 7% na extração. A meta de tamanho não foi atingida. Acima do payload, sobram 122.880 B de paridade e 25.856 B de metadados. Para chegar à meta, faltariam 38.670 B. As duas alternativas medidas que chegam perto quebram outro critério.

| Misto | Arquivo | Sorteado, relativo | Contíguo, relativo | Pack p50 / p95 |
| --- | ---: | ---: | ---: | ---: |
| Atual | 582.964 | 25,5% | 18,5% | 24,9 / 25,5 ms |
| Combinado | 505.041 (−13,4%) | 25,5% | 25,0% | 25,2 / 33,1 ms |
| Agrupado com ceil(K/4) + 4 reparos | 476.923 (−18,2%) | 20,5% | 20,5% | 23,7 / 38,0 ms |
| Delta contra o bloco anterior do mesmo arquivo | 467.808 (−19,8%) | 25,5% | 25,0% | 38,7 / 40,3 ms |

Com ceil(K/4) + 4 reparos, o dano sorteado tolerado desceu de 25,5% para 20,5%, e a célula de 20% do orçamento absoluto passou de 12/12 para 0/12. Usar o bloco anterior do mesmo arquivo como base funciona como um bloco sólido curto: o payload caiu 8,0%, mas cada bloco de texto ganha uma tentativa de Zstd com dicionário, e o pack ficou 58% mais lento. Os tempos desta tabela vêm de uma rodada de sete repetições com a matriz, e o p95 do combinado oscilou nela.

### Limites e regressões

- A restauração com dano da mídia subiu 37% no agrupado, porque um grupo de 4 MiB tem até 4.096 símbolos fonte para reconstruir. Com [2 MiB equilibrados](#tamanho-do-grupo), ficou no nível do atual. Nas versões e nos registros, ainda levou de 9% a 16% a mais.
- Com um grupo maior, um dano além do limite perde mais arquivos de uma vez. No concentrado de 30% do misto, o combinado salvou 33% dos arquivos, e o atual, 58%. Nas versões, o agrupado salvou 20%, o atual, 45%, e o combinado, nada, porque o delta encolheu o arquivo a um grupo só.
- O mapa nas duas cópias pesa em dados incompressíveis: 700 KB na alta entropia. Com 4 B por símbolo, cairia à metade, com mais chance de aceitar um símbolo corrompido, que o hash do conteúdo ainda recusaria.
- Nos arquivos pequenos, os metadados ocupam 7% do arquivo e as duas cópias ficam separadas só pela paridade. Apagar o último 1.031.472 B, o manifesto e o rodapé atuais, leva as duas, e o atual também perde tudo.
- O leitor tolera um deslocamento por arquivo, que ele descobre nas cópias dos metadados e no comprimento. A v0.5 ressincroniza cada cápsula numa janela de 8 KiB, e reordena ou descarta duplicatas pelo ESI. No protótipo, símbolos trocados de lugar viram apagamentos.
- O escritor guarda a paridade até o fim da região fonte, e a cópia A só sai depois. Um escritor em fluxo precisa de um arquivo temporário para a paridade ou de regiões por segmento.
- O delta só considera blocos compressíveis. Versões de binários que não comprimem continuam dependendo da deduplicação exata.

As direções medidas aqui estão na [ADR-007](decisions.md#adr-007--regiões-separadas-e-delta-limitado-no-próximo-contêiner).

## Entrega 4 · Contêiner 0.7 na CLI

A 1.1.0 leva o contêiner da [ADR-007](decisions.md#adr-007--regiões-separadas-e-delta-limitado-no-próximo-contêiner) para o `pack`, com grupos de até 2 MiB equilibrados, delta pelas bordas e proteção escolhível. O padrão é a proteção normal, ceil(K/10) + 2 símbolos de reparo por grupo, perto do orçamento do registro de recuperação de 10% do RAR. A tabela repete o protocolo da [linha de base](#tamanho-final) com uma rodada, cache quente e o RAR 7.23. [Formato 0.7](format-v0.7.md)

| Família | HOLO 0.5 | HOLO 0.7 normal | RAR m3 | RAR m5 sólido rr10 | 0.7 / RAR m5 rr10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Misto | 582.964 B | 417.897 B | 312.598 B | 364.842 B | 1,15× |
| Arquivos pequenos | 4.136.914 B | 2.560.899 B | 2.082.205 B | 1.410.432 B | 1,82× |
| Versões | 2.583.094 B | 308.332 B | 1.819.959 B | 75.914 B | 4,06× |
| Registros | 2.849.778 B | 2.086.423 B | 1.872.200 B | 1.987.790 B | 1,05× |
| Mídia | 15.174.546 B | 11.569.054 B | 10.291.214 B | 11.375.162 B | 1,02× |
| Alta entropia | 49.454.460 B | 37.705.192 B | 33.554.598 B | 37.079.560 B | 1,02× |

O 0.7 ficou de 24% a 88% menor que o 0.5 nas seis famílias. O HOLO continua maior que o RAR sólido com recuperação em todas elas. Em mídia e alta entropia, a diferença caiu para 1,7%; nos registros, para 5%. Nas versões, o delta deixou o arquivo 5,9 vezes menor que o do RAR padrão, mas o RAR sólido ainda codifica as 30 revisões num fluxo só e fica 4 vezes menor. Os dois arquivadores protegem com orçamentos parecidos, mas a capacidade de recuperação não foi comparada nesta rodada. O pack do HOLO ficou mais rápido que o do RAR m5 sólido em todas as famílias e que o do RAR m3 em cinco delas, exceto nos registros. Com uma rodada, os tempos servem só como indicação.

## Próximos passos

| Frente | Evidência | Direção |
| --- | --- | --- |
| Pack de registros | `encode` 85%, com o codec colunar escolhido em 592 de 632 blocos | Medir o custo de cada etapa do codec colunar e da tentativa de esquema variável. |
| Scan de muitos arquivos pequenos | `scan` ainda leva 50% do pack dos arquivos pequenos | Medir a conferência final pelo caminho contra uma checagem pela identidade do arquivo no handle. |
| Próximo contêiner | Entrega 3: −13,4% no misto, −25,9% nos arquivos pequenos e −85,7% nas versões, com cobertura igual ou maior | Especificar o formato da [ADR-007](decisions.md#adr-007--regiões-separadas-e-delta-limitado-no-próximo-contêiner), com grupos de até 2 MiB e o último equilibrado, e um escritor em fluxo. Medir a memória da reconstrução. |
| Paridade | No misto, acima do payload sobram 122.880 B de reparo e 25.856 B de metadados | A meta de 20% exige menos reparo. Definir um contrato de recuperação por perfil e anunciar só o que a matriz demonstrar. |
| Contexto entre blocos | O bloco anterior como base reduziu o payload do misto em 8,0%, com pack 58% mais lento | Agrupar sólidos onde o ganho pagar o custo, com uma tentativa mais barata que o Zstd com dicionário por bloco. |
| Versões | 4,86× o RAR sólido com cadeias de até oito deltas | Escolher a profundidade por perfil com a tabela de cadeias, e medir versões de binários. |

## Reproduzir

```powershell
cargo build --release --locked --bin holo
$env:HOLO_BENCH_RAR = 'C:/Program Files/WinRAR/Rar.exe'
$env:HOLO_BENCH_CACHE = 'both'
$env:HOLO_BENCH_OUT = 'resultado.json'
cargo test --release --locked cli_benchmark_against_rar -- --ignored --nocapture
```

`HOLO_BENCH_RUNS` muda o número de rodadas. `HOLO_BENCH_FAMILIES`, `HOLO_BENCH_TOOLS` e `HOLO_BENCH_OPERATIONS` aceitam listas separadas por vírgula. `HOLO_BENCH_BIN` aponta outro executável do HOLO. O cache frio exige Windows. Sem `HOLO_BENCH_RAR`, a bancada mede só o HOLO. A família opcional `stage5`, com todas as divisões do corpus congelado, só roda quando aparece em `HOLO_BENCH_FAMILIES`.

A entrega 3 roda no mesmo processo, sem o executável nem o RAR:

```powershell
$env:HOLO_BENCH_OUT = 'prototipo.json'
cargo test --release --locked format_prototype_against_release -- --ignored --nocapture
cargo test --release --locked format_prototype_delta_depth -- --ignored --nocapture
```

`HOLO_BENCH_VARIANTS` acrescenta variantes ao atual: `layout`, `agrupado`, `delta` e `combinado` por padrão, e também `combinado-256k`, `delta-amostrado`, `contexto`, `agrupado-k4`, `agrupado-1m`, `agrupado-2m` e `equilibrado-1m`, `equilibrado-2m` e `equilibrado-4m`. `HOLO_BENCH_RUNS` vale 7 por padrão, e 3 na bancada das cadeias. `HOLO_BENCH_SEEDS` muda as sementes da matriz, 12 por padrão. `HOLO_BENCH_MATRIX=0` e `HOLO_BENCH_THRESHOLDS=0` pulam a matriz e os limiares. A bancada das cadeias mede as versões, a menos que `HOLO_BENCH_FAMILIES` diga outra coisa. As tabelas desta página usaram sete rodadas, 21 nos tempos do misto, e 4 sementes em mídia e alta entropia, cada família num processo.
