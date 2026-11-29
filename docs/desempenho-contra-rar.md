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

## Próximos passos

| Frente | Evidência | Direção |
| --- | --- | --- |
| Pack de registros | `encode` 85%, com o codec colunar escolhido em 592 de 632 blocos | Medir o custo de cada etapa do codec colunar e da tentativa de esquema variável. |
| Scan de muitos arquivos pequenos | `scan` ainda leva 50% do pack dos arquivos pequenos | Medir a conferência final pelo caminho contra uma checagem pela identidade do arquivo no handle. |
| Manifesto | 24,8% do arquivo nos arquivos pequenos | Entrega 3: manifesto binário e compactado, com os hashes em formato bruto. |
| Hashes na leitura saudável | `capsule-check` 36% e `content-check` 16% na alta entropia | Evitar o segundo hash quando payload e conteúdo são os mesmos bytes. Medir o checksum por cápsula contra um mapa de integridade por grupo. |
| Tamanho em dados incompressíveis | 1,33× o RAR em mídia e alta entropia | Entrega 3: contrato de recuperação por perfil, cabeçalho menor por símbolo e manifesto binário. |
| Versões | 34× o RAR sólido | Entrega 3: delta contra uma base semelhante, com cadeias limitadas. |

## Reproduzir

```powershell
cargo build --release --locked --bin holo
$env:HOLO_BENCH_RAR = 'C:/Program Files/WinRAR/Rar.exe'
$env:HOLO_BENCH_CACHE = 'both'
$env:HOLO_BENCH_OUT = 'resultado.json'
cargo test --release --locked cli_benchmark_against_rar -- --ignored --nocapture
```

`HOLO_BENCH_RUNS` muda o número de rodadas. `HOLO_BENCH_FAMILIES`, `HOLO_BENCH_TOOLS` e `HOLO_BENCH_OPERATIONS` aceitam listas separadas por vírgula. `HOLO_BENCH_BIN` aponta outro executável do HOLO. O cache frio exige Windows. Sem `HOLO_BENCH_RAR`, a bancada mede só o HOLO. A família opcional `stage5`, com todas as divisões do corpus congelado, só roda quando aparece em `HOLO_BENCH_FAMILIES`.
