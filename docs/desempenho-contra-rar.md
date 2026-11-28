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

Na candidata, a compactação estruturada automática já reduziu o próprio HOLO em **18,4%**, com p50 de pack de **68,56 ms** contra **78,97 ms** no perfil rápido, em sete rodadas da CLI. A comparação anterior indicou vantagem de tempo sobre o RAR normal, mas mediu o HOLO dentro do processo e o RAR como executável limitado a uma thread. Ainda falta medir a candidata e o RAR sob o mesmo protocolo. Em outra amostra, um binário de alta entropia de 100 MiB cresceu **47,3%** no perfil protegido do HOLO. [Perfil automático](structured-compression.md#perfil-automático-da-candidata) · [Tempos anteriores](stage-5-corpus-results.md) · [Alta entropia](stage-8-quality.md)

## O que impede a vitória

| Gargalo | Mecanismo e consequência |
| --- | --- |
| **Proteção com custo mínimo por grupo** | Os símbolos atuais têm 1.024 B e as cápsulas têm 1.102 B. Cada grupo recebe `ceil(K/3) + 4` reparos. Os quatro reparos fixos e o preenchimento pesam mais em grupos pequenos. Em conteúdo de alta entropia, sobra pouca compressão para compensar essa expansão. |
| **Deduplicação exige blocos exatamente iguais** | FastCDC e hits no hash ajudam quando reaparece o mesmo bloco. Um bloco parecido, com diferenças esparsas, ainda pode ser gravado inteiro. Isso é relevante em versões, backups e exportações. |
| **Blocos independentes perdem contexto** | O Zstd do HOLO recebe blocos separadamente. Campos e padrões compartilhados entre arquivos podem ficar fora de alcance. No ensaio misto anterior, agrupar por família quase não alterou o payload Zstd. Em versões próximas, o ganho do protótipo sólido foi grande. A seleção do grupo importa tanto quanto seu tamanho. |
| **A gravação faz vários trabalhos por bloco** | O empacotador lê, fatia, calcula hashes, avalia codecs e gera paridade. Cada parte compete pelo tempo total. A bancada ainda precisa atribuir custo de CPU e I/O a cada fase com a CLI real. Acelerar uma etapa pequena dificilmente acelera todo o pack. |
| **A extração saudável ainda tem custos de transporte** | A leitura seletiva atual já usa símbolos fonte e só tenta reconstrução quando necessário. Ainda há buscas por bloco, alocação e cópia do quadro, validação da cápsula e do conteúdo, além de sincronização individual dos arquivos na extração de pastas. Em arquivos curtos, esses custos podem dominar. O peso de cada um ainda precisa ser medido. |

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
