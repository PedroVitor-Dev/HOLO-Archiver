# Formato experimental HOLO 0.3 e recuperação

A v0.3 acrescenta entrelaçamento dos blocos de dados e recuperação de offsets deslocados. A CLI continua lendo a v0.2. O comando unpack também aceita a v0.1 de arquivo único.

## Layout e símbolos

O layout mantém o cabeçalho de 6 bytes, os dados, os segmentos de manifesto e o rodapé de 6.612 bytes da [v0.2](format-v0.2.md). O marcador externo e o marcador interno do rodapé passam a ser ASCII HOLO seguido de 00 03. O tamanho do rodapé decodificado continua em 50 bytes. O manifesto ganha, após hash de cada bloco, o campo payload_hash com o BLAKE3 hexadecimal minúsculo dos bytes armazenados antes do RaptorQ.

Cada grupo tem seu próprio objeto RaptorQ. As cápsulas internas são da [v0.1](format-v0.1.md), com símbolo de 1.024 bytes, 1.102 bytes por cápsula e SBN igual a zero. Para K = teto(máx(1, tamanho do payload) / 1024), os ESI de 0 a K−1 identificam os símbolos fonte. Os ESI seguintes identificam teto(K/3) + 4 símbolos de reparo. O número de símbolos válidos disponíveis deve atingir K e o conjunto recebido precisa ser decodificável. O hash confirma se a reconstrução corresponde aos bytes esperados. [RFC 6330](https://www.rfc-editor.org/rfc/rfc6330.html)

Na região de dados, blocos lógicos consecutivos formam faixas de até quatro grupos. O escritor emite primeiro o ESI 0 de cada grupo da faixa, em ordem, depois o ESI 1 de cada grupo e assim por diante. Grupos que terminam são omitidos das rodadas seguintes. O começo de cada faixa conserva o offset nominal do primeiro grupo. Os demais offsets do manifesto são lógicos. A posição física de um símbolo é o começo da faixa somado a 1.102 vezes o número de símbolos nas rodadas anteriores e nas colunas anteriores da mesma rodada. O manifesto e o rodapé mantêm quadros contíguos e proteção própria.

A leitura normal de uma entrada usa as posições de suas cápsulas. Quando uma posição esperada falha, o leitor procura a assinatura em uma janela com margem de 8 KiB em cada extremidade. Só admite cápsulas com versão, checksum, tamanho, ESI, posição admissível e identidade compatíveis. Para grupos de dados da v0.3, a identidade também precisa corresponder a payload_hash. Rodapé e manifesto são validados pelos marcadores, limites e verificações internas de hash. Essa regra valida integridade de conteúdo. A autenticidade perante um terceiro requer uma referência confiável externa.

Uma janela admite até 16 identidades e procura símbolos apenas a até 8 KiB da posição esperada. A maior janela para uma faixa de quatro grupos de 64 KiB tem 413.104 bytes. O buffer de alinhamento, o manifesto, a tabela de verificação e a memória interna do decodificador somam-se a essa janela. O reparo pode falhar com deslocamentos maiores, perda de símbolos além da capacidade do grupo ou dano suficiente no rodapé ou manifesto. A leitura de arquivos de dados depende da recuperação desses metadados.

## Operação

| Comando | Resultado |
| --- | --- |
| verify | Mostra o estado do cabeçalho, do rodapé, dos segmentos do manifesto, de cada bloco e de cada arquivo. Conta símbolos válidos únicos, faltantes e duplicados observados na busca. Código de saída 0 para íntegro ou recuperável e 1 para dados faltantes ou erro. |
| heal | Grava um novo contêiner, regenera os símbolos e verifica todos os arquivos antes de publicar. Preserva o original, o formato de origem v0.2 ou v0.3 e o conteúdo dos blocos. |
| salvage | Exporta arquivos completos com hash conferido e lista os omitidos, incluindo IDs dos blocos faltantes quando identificados. A operação pode terminar com código 0 e relatar omissões. |

Intact indica cápsulas válidas nas posições esperadas e conteúdo verificado. Recovered indica reconstrução verificada após dano, duplicação ou desalinhamento. Missing indica que o conteúdo correspondente não passou pela reconstrução ou pelas verificações de integridade. O contador de faltas é a diferença entre o total esperado e o número de ESI únicos aceitos. Símbolos com checksum inválido entram como faltantes se não houver uma cópia válida. Repetições só entram no contador de duplicatas quando a busca detecta mais de uma cápsula válida com o mesmo ESI. Danos irrecuperáveis no manifesto ou rodapé são reportados como erro de abertura, pois faltam metadados para mapear arquivos.

## Matriz de danos no Windows

A amostra sintética tem quatro arquivos totalizando 92.000 bytes. O Zstd não reduziu os dados dessa amostra e o arquivo final ocupou 190.652 bytes, cerca de 107% de sobrecarga sobre os bytes armazenados. São 159 cápsulas de dados em oito grupos, com 94 símbolos fonte e 65 de reparo. A matriz apaga cápsulas completas da região de dados, arredondando a contagem para cima. Cada célula usa 12 sementes. Os tempos são totais para 12 verificações em memória em modo release. Uma amostragem do pico do conjunto de trabalho do processo de teste no Windows registrou 7,46 MiB, incluindo o processo e a amostra. Esses valores descrevem apenas essa execução e esse perfil.

| Dano nas cápsulas de dados | Distribuição | Recuperações | Maior perda em um grupo | Menor margem de símbolos | Tempo total |
| ---: | --- | ---: | ---: | ---: | ---: |
| 5% | Sorteada | 12/12 | 4 | 3 | 34 ms |
| 5% | Contígua | 12/12 | 4 | 3 | 24 ms |
| 5% | Concentrada por grupo | 6/12 | 8 | −2 | 14 ms |
| 10% | Sorteada | 12/12 | 7 | 3 | 40 ms |
| 10% | Contígua | 12/12 | 10 | 1 | 23 ms |
| 10% | Concentrada por grupo | 0/12 | 16 | −6 | 12 ms |
| 20% | Sorteada | 10/12 | 13 | −1 | 37 ms |
| 20% | Contígua | 1/12 | 17 | −5 | 15 ms |
| 20% | Concentrada por grupo | 0/12 | 32 | −21 | 8 ms |
| 30% | Sorteada | 4/12 | 19 | −7 | 28 ms |
| 30% | Contígua | 0/12 | 26 | −14 | 16 ms |
| 30% | Concentrada por grupo | 0/12 | 35 | −23 | 11 ms |

A margem é símbolos válidos menos K para o grupo. Um valor negativo torna o grupo irrecuperável. Essa amostra teve margem mais baixa de pelo menos 1 nos cenários que recuperaram as 12 tentativas. Os resultados também dependem da configuração e dos ESI que sobreviveram. Os demais testes exercitam corrupção de cabeçalho e metadados, dano esparso, duplicação e reordenação locais, perda de prefixo ou sufixo e inserções ou remoções parciais.

```powershell
cargo test --release --locked measure_recovery_patterns -- --ignored --nocapture
```

A proteção atual penaliza especialmente arquivos pequenos e dados que já têm alta entropia. As próximas medições de compactação devem contabilizar Zstd ou codec neural, pesos necessários, índice e proteção usando o tamanho final no disco.

### Comparação direta com o layout contíguo da v0.2

A comparação reconstrói uma v0.2 com os mesmos oito grupos, payloads e símbolos de reparo da v0.3. Para cada taxa, o teste apaga a rajada em todas as posições iniciais possíveis nas 159 cápsulas de dados. O rodapé e o manifesto ficam intactos. A diferença de tamanho foi 1.102 bytes, uma cápsula adicional para o manifesto da v0.3 nesta amostra.

| Cápsulas apagadas | Posições testadas por versão | v0.2 contígua | v0.3 entrelaçada |
| ---: | ---: | ---: | ---: |
| 8 (5%) | 152 | 134 | 152 |
| 16 (10%) | 144 | 10 | 144 |
| 32 (20%) | 128 | 0 | 9 |
| 48 (30%) | 112 | 0 | 0 |

Na amostra, o maior ganho ocorreu na rajada de 16 cápsulas. A partir de 32, a maioria das posições ainda excede a capacidade de pelo menos um grupo. Um teste distinto apaga integralmente o manifesto ou o rodapé e confirma que o leitor identifica o grupo ausente antes que o resgate possa começar.

```powershell
cargo test --release --locked measure_interleaving_bursts -- --ignored --nocapture
```
