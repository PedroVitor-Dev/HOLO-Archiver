# Viabilidade de um modelo próprio para o HOLO

## Linha de base da Etapa 4

O benchmark usa quatro amostras sintéticas de até 64 KiB, em Windows e modo release. A tabela mede codificação do payload em memória, sem FastCDC, manifesto, RaptorQ ou acesso a disco. A etapa confirmou a decodificação dos fluxos aritméticos e rANS byte a byte.

| Amostra | Entrada | Zstd nível 3 | Aritmético estatístico | rANS experimental |
| --- | ---: | ---: | ---: | ---: |
| Código gerado | 65.536 B | 2.586 B / 0,23 ms | 12.910 B / 5,41 ms | 12.910 B / 6,52 ms |
| Logs gerados | 65.536 B | 3.530 B / 0,18 ms | 12.780 B / 5,51 ms | 12.780 B / 6,99 ms |
| CSV gerado | 36.066 B | 13.051 B / 0,27 ms | 14.236 B / 3,27 ms | 14.236 B / 3,70 ms |
| Símbolos com dependência do byte anterior | 65.536 B | 26.968 B / 0,42 ms | 18.528 B / 5,70 ms | 18.528 B / 6,50 ms |

O preditor de primeira ordem reduziu o payload em cerca de 31% na amostra correlacionada. Nela, um quadro protegido isolado cairia de 44.080 para 33.060 bytes. Zstd teve melhor tamanho e tempo nas outras três amostras. No experimento, rANS precisou guardar 2 bytes de frequência por bit para codificar na ordem inversa, até 1 MiB por bloco além do preditor e do payload. O codificador aritmético avança na mesma ordem do modelo e usa um orçamento menor de memória. Ele foi escolhido para o primeiro codec de predição do formato.

```powershell
cargo test --release --locked measure_predictor_baselines -- --ignored --nocapture
```

## Modelo candidato da Etapa 5

Vale testar um micro-modelo próprio e especializado offline, começando por um único domínio e um baseline estático de n-gramas. Os dados desta etapa justificam testar a hipótese de que previsões melhores podem ganhar de Zstd em alguns blocos. O ganho de um modelo neural em corpus real ainda precisa ser demonstrado.

1. Escolher um primeiro corpus de logs ou texto estruturado com licença redistribuível. Separar por projeto, fonte e data antes de treinar, com um subconjunto fora de distribuição e detecção de duplicatas entre conjuntos.
2. Medir Zstd, RAR, o preditor aritmético atual e um modelo estatístico de ordem maior. Registrar entropia empírica, bits por byte, tamanho final protegido, licença e tamanho dos pesos, e p50/p95 de compactação e restauração.
3. Treinar um candidato causal de bytes com estado pequeno e saída binária hierárquica. Como estimativa de projeto, uma recorrência densa de 16 elementos seguida de 256 logits custa 4.352 MAC por byte apenas nessas duas operações. Oito decisões binárias com estado de 16 elementos reduzem esse subtotal para 384 MAC por byte. A implementação ainda precisa medir o custo de embutimentos, normalização, memória e codificação, especialmente na decodificação sequencial.
4. Quantizar pesos em INT8 ou INT16. Definir acumuladores, deslocamentos, saturação, frequências mínimas, ordem de atualização e reset por bloco. Criar uma implementação escalar de referência e vetores cruzados antes de habilitar otimizações SIMD.
5. Testar primeiro como codec experimental opt-in. Promover para o automático após demonstrar ganho líquido consistente contra o melhor codec atual no domínio, respeitar o orçamento de latência do roadmap e validar a mesma saída em cada plataforma. Como porta de entrada para o automático, medir pelo menos 5% de redução no tamanho final do corpus do domínio já contando os pesos e a proteção. A meta competitiva de 25% abaixo de RAR continua separada.
6. Empacotar pesos como dados em uma arquitetura `.hdict` versionada futura. A v0.4 só admite dicionários Zstd; o formato do modelo e sua execução devem ser definidos e auditados na Etapa 5.

O aplicativo escolherá entre codecs por critérios determinísticos. O treino pode usar ferramentas de IA, e os modelos aprovados entram pré-treinados. Na rotina de compactação e leitura, o formato depende dos pesos versionados e das regras publicadas.

## Etapa 5 · Primeiro treino e medições

Foi treinado um micro-modelo causal de bytes em Rust com oito unidades por contexto. A transformação tanh da representação do byte anterior é incorporada aos pesos quantizados durante o treino. A inferência usa produtos INT8 com acumulador i32, viés i16 e LUT inteira para gerar frequências entre 1 e 255, de um total de 256. Cada bloco reinicia no contexto 256. O treinamento usa ponto flutuante offline. A restauração usa apenas os pesos finais e operações inteiras.

O modelo de logs foi treinado com 397.113 bytes sintéticos. O conjunto retido usa a mesma estrutura com IDs e semente distintos. O conjunto deslocado muda idioma e formato. A CLI Rust do repositório oferece uma observação fora do domínio. Um segundo modelo foi treinado em 360.000 bytes de um gerador com dependência de primeira ordem e testado com outra semente. O benchmark informa os hashes do corpus e dos pesos. Os dois modelos têm 4.616 bytes de pesos brutos cada. O cache expandido usa 65.792 bytes, foi construído em aproximadamente 0,48 ms e produziu as mesmas frequências para todos os contextos válidos e o mesmo fluxo codificado do modelo direto no teste automatizado.

### Tamanho e latência em memória

Windows x64, AMD Ryzen 7 5700X, modo release. Cada amostra é dividida em blocos fixos de até 64 KiB. São 11 repetições, com p50/p95 em milissegundos para codificação e decodificação verificadas. A coluna protegida aplica a fórmula da v0.3 por bloco. Os pesos são listados à parte. Essa coluna exclui manifesto, rodapé, disco e execução do RaptorQ.

| Amostra | Codec | Payload | Protegido + pesos | Enc. p50/p95 | Dec. p50/p95 |
| --- | --- | ---: | ---: | ---: | ---: |
| Logs retidos | Zstd 3 | 28.394 B | 66.120 B | 0,36 / 0,52 | 0,18 / 0,20 |
| Logs retidos | Zstd 6 | 26.958 B | 59.508 B | 1,60 / 1,75 | 0,16 / 0,19 |
| Logs retidos | Zstd 9 | 25.750 B | 59.508 B | 2,72 / 3,06 | 0,13 / 0,14 |
| Logs retidos | Zstd 19 | 21.673 B | 52.896 B | 62,67 / 68,05 | 0,14 / 0,16 |
| Logs retidos | Neural direto | 56.919 B | 105.792 + 4.616 B | 19,58 / 20,09 | 20,49 / 21,58 |
| Logs retidos | Neural em cache | 56.919 B | 105.792 + 4.616 B | 14,52 / 14,77 | 14,49 / 15,35 |
| Logs retidos | LZ + literais neurais | 33.706 B | 69.426 + 4.616 B | 1,26 / 1,57 | 0,70 / 0,89 |
| Logs deslocados | Zstd 3 | 27.565 B | 56.202 B | 0,32 / 0,34 | 0,14 / 0,16 |
| Logs deslocados | Zstd 9 | 21.494 B | 46.284 B | 2,65 / 2,72 | 0,10 / 0,11 |
| Logs deslocados | Neural em cache | 154.874 B | 238.032 + 4.616 B | 18,01 / 20,38 | 16,23 / 18,95 |
| Logs deslocados | LZ + literais neurais | 33.612 B | 63.916 + 4.616 B | 1,24 / 1,32 | 0,74 / 0,81 |
| Controle correlacionado | Zstd 3 | 80.489 B | 131.138 B | 0,99 / 1,14 | 0,23 / 0,26 |
| Controle correlacionado | Aritmético adaptativo | 55.252 B | 96.976 B | 16,41 / 16,50 | 15,28 / 15,38 |
| Controle correlacionado | Neural em cache | 69.456 B | 115.710 + 4.616 B | 15,45 / 15,61 | 15,17 / 15,24 |

O modelo ficou experimental. O Zstd ganhou nos logs, e o aritmético adaptativo da v0.4 ganhou do neural no controle correlacionado. No conjunto retido, Zstd 6 reduziu os bytes protegidos em 10% frente ao nível 3, com decodificação na mesma faixa, e empatou com o nível 9 após a proteção. O teste de sondagem 3→6 produziu o mesmo tamanho protegido do nível 6 nas amostras de logs, com mais tempo de compactação. Um nível intermediário por perfil é um candidato mais simples para testar em corpus maior.

### LZ antes da rede e seleção por amostra

O protótipo LZ usa uma janela de até 65.535 bytes e separa os pares distância/comprimento dos bytes literais. A estrutura usa Zstd nível 1 e os literais usam um modelo neural treinado especificamente nos resíduos do filtro. O fluxo restaura repetições sobrepostas e bytes literais. Nos logs retidos, o híbrido reduziu o payload neural de 56.919 para 33.706 bytes e o p50 de codificação de 14,52 para 1,26 ms. O Zstd 3 continuou menor e mais rápido. O protótipo usa um buscador simples e mede especificamente essa implementação.

A sondagem de 4 KiB com exigência de 15% de ganho rejeitou os 10 blocos cujo híbrido perderia no quadro completo. No controle adicional, detectou os três blocos em que o aritmético adaptativo venceu o Zstd e rejeitou os sete blocos de logs em que ele perderia. A amostra é pequena e o custo da sondagem híbrida ficou entre 0,57 e 0,95 ms por conjunto, suficiente para superar o tempo de uma passagem Zstd 3 inteira em alguns casos. A estimativa de H1−H2, ajustada por um embaralhamento determinístico dos pares, foi de 2,61, 2,67 e 2,57 bits por byte nos logs retidos, nos logs deslocados e no controle. Os três valores são próximos, apesar de codecs vencedores diferentes. O gap serve como sinal auxiliar junto de densidade de repetições longas, custo do candidato e ganho de amostra.

### Contêineres reais e sobrecarga

A pasta mista tem 561.989 bytes. Foram feitas sete compactações e restaurações completas com verificação byte a byte. No HOLO, a medição chama o núcleo no mesmo processo. No RAR 7.23 x64, chama o executável a cada operação, com uma thread e os presets indicados. Os tempos do RAR incluem a inicialização do processo. O registro RAR de 10% e a configuração RaptorQ do HOLO têm custos e níveis de recuperação distintos.

| Contêiner | Tamanho real | Pack p50/p95 | Unpack p50/p95 |
| --- | ---: | ---: | ---: |
| HOLO v0.4 | 372.482 B | 40,57 / 45,36 ms | 29,47 / 30,52 ms |
| RAR padrão, nível 3 | 120.609 B | 101,26 / 104,20 ms | 76,70 / 87,38 ms |
| RAR máximo, nível 5 | 117.798 B | 116,99 / 118,63 ms | 78,03 / 83,00 ms |
| RAR máximo, registro de recuperação 10% | 140.004 B | 121,97 / 128,24 ms | 80,53 / 82,89 ms |

O HOLO armazenou 117.645 bytes de payload em 33 blocos. Os quadros de dados ocuparam 349.334 bytes e o restante 23.148 bytes. Uma simulação com os mesmos payloads e metadados estimou 202.774 bytes com quadros compartilhados de até 64 KiB e 197.264 bytes com até 256 KiB. O segundo cenário representa cerca de 47% de redução frente ao HOLO real da amostra. A estimativa usa a fórmula de cápsulas existente e não inclui mudanças de índice, desempenho, capacidade de recuperação ou custo de acesso seletivo.

### Prioridades

1. Prototipar proteção compartilhada com offsets por payload. Avaliar leitura direta dos dados íntegros e decodificação do grupo de reparo sob demanda. Medir tempo de acesso seletivo e repetir a matriz da Etapa 3 antes de alterar o formato.
2. Manter Zstd 3 para velocidade e avaliar um perfil intermediário quando ele reduzir o tamanho protegido. Ampliar o corpus antes de adicionar sondagens mais caras ao modo automático.
3. Manter o híbrido como bancada. Comparar um filtro LZ mais eficiente e modelos sobre literais, tipos de token ou comprimentos com o mesmo conjunto de treino e teste. Antes da tentativa pesada, avaliar custo e sinal de repetição longa. Exigir redução real do quadro completo antes da adoção.
4. Paralelizar primeiro os blocos independentes existentes, com limite de memória e ordem de gravação determinística. Medir fatias de 8, 16 e 32 KiB separadamente. Reiniciar o contexto pode aumentar tamanho e metadados. SIMD e múltiplos núcleos têm efeitos diferentes e os ganhos sugeridos de 8×–12× e 0,5% de perda ainda precisam ser medidos.
5. Avaliar correção de viés como um ajuste inteiro pequeno sobre a frequência armazenada na LUT. Reiniciar por bloco e comparar a cada 64 bytes com a referência congelada. A atualização deve depender só de símbolos já restaurados e precisa de vetores cruzados. O cache cobre todos os estados do modelo atual. Uma arquitetura recorrente maior poderá usar LUT para ativações e manter o estado explícito.

### Reproduzir

```powershell
cargo test --release --locked measure_own_neural_model -- --ignored --nocapture
cargo test --release --locked measure_lz_neural_hybrid -- --ignored --nocapture
$env:HOLO_BENCH_RAR = 'C:/Program Files/WinRAR/Rar.exe'
cargo test --release --locked measure_archive_tools -- --ignored --nocapture
```

Os candidatos vivem no código de teste. Os números deste corpus pequeno orientam os próximos experimentos. A Etapa 5 segue aberta para corpus maior, comparação com outros modelos, exportação de pesos, medição cruzada e critérios de promoção. Para contexto sobre predição neural seguida de codificação aritmética, veja o trabalho original do [NNCP](https://bellard.org/nncp/nncp.pdf).

## Segunda rodada

As prioridades acima foram retomadas com um protótipo de proteção compartilhada, medições Zstd em contêineres reais, paralelismo e adaptação de viés. [Resultados e reprodução](stage-5-experiments.md)
