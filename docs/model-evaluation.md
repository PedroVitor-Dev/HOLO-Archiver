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
