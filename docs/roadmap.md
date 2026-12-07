# Roadmap do HOLO Archiver

O HOLO é um arquivador desktop voltado ao uso cotidiano. A 1.0.0 entregou um formato aberto documentado, CLI, HOLO Studio para Windows e recuperação de danos verificável. A compactação padrão preserva os bytes originais. O roteador considera o tipo de conteúdo e o custo de armazená-lo.

## Situação na 1.3.0

- **Formatos externos.** O Studio abre e extrai arquivos de outros compactadores. A CLI adiciona teste, exportação ZIP/7z, senha pela entrada padrão e volumes. A validação dos formatos menos comuns e a manipulação de contêineres externos seguem na [matriz de compatibilidade](compatibilidade.md).
- **Unidade virtual.** O Studio monta .holo para leitura no Windows. A CLI permite gravar por WinFsp e FUSE, com publicação incremental no formato 0.8. A navegação por gerações anteriores ainda é uma proposta. [Edição incremental](format-v0.8.md)
- **Integração no Windows.** A instalação oferece o submenu clássico HOLO. A extensão para o menu principal do Windows 11 precisa do pacote de identidade assinado. [Comandos do Explorador](studio.md#usar-pelo-explorador-de-arquivos)
- **Histórico e proteção.** O arquivo guarda snapshots incrementais. O modo Camaleão ajusta a redundância RaptorQ por tipo de conteúdo. [Snapshots](snapshots.md) · [Modo Camaleão](chameleon.md)
- **Recompilação de jogos.** O Studio oferece exportação offline para cartuchos de GBA e Nintendo 64. GameCube, Wii, Xbox 360, Switch e PS3 avançam conforme o suporte de CPU e runtime de cada console. [Roteiro dos consoles](recompiler/ROADMAP.md#prioridade-por-plataforma)

As etapas abaixo registram o plano e a execução da primeira versão estável.

## Metas de produto e comparação

O produto deve competir com o WinRAR em compactação, velocidade de uso e integração desktop. O primeiro alvo de tamanho é obter arquivos pelo menos 25% menores que RAR no corpus lossless de texto, código e logs, com pesquisa e proteção contabilizadas nos bytes finais. É uma meta de engenharia a validar. Arquivos já comprimidos e pastas de uso misto terão resultados publicados separadamente, incluindo casos em que o RAR tiver vantagem. A referência registra versão do WinRAR, preset, modo sólido, política de recuperação comparável, tempo de pack e unpack, memória e hashes da restauração. Os números incluem dicionários ou modelos necessários à leitura offline e os dados de recuperação quando ativados.

A visualização sob demanda começa na Etapa 6. Integrações incluem associação .holo, menu do Explorador de Arquivos e comandos de abrir e pré-visualizar. A implementação fica para a fase de desktop e distribuição, com testes de instalação, atualização e desinstalação.

## Sequência de entrega

| Etapa | Marco | Entrega | Depende de |
| --- | --- | --- | --- |
| 1 | 0.1.0 | CLI experimental, cápsulas e recuperação de arquivo único | — |
| 2 | 0.2.0 | Arquivos e pastas, deduplicação e acesso seletivo | 1 |
| 3 | 0.3.0 | Proteção por blocos, diagnóstico e reparo | 2 |
| 4 | 0.4.0 | Roteador, codificação entrópica e .hdict | 2 |
| 5 | 0.5.0 | Predição neural lossless e modelos pré-treinados | 4 |
| 6 | 0.6.0 | Exploração e busca semântica offline | 2, 3 |
| 7 | 0.7.0 | HOLO Studio para Windows | 3, 5, 6 |
| 8 | 0.8.0 | Portabilidade, escala, robustez e atualização | 3–7 |
| 9 | 1.0.0-rc | Congelamento do formato e validação da distribuição | 8 |
| 10 | 1.0.0 | Lançamento estável e manutenção | 9 |

Os marcos indicam versões-alvo. O contrato de compatibilidade começa na especificação 1.0. Os nomes de codec, identificadores, limites e defaults experimentais podem evoluir até o congelamento.

## 1. Núcleo experimental e teste de recuperação

- [x] Criar o pacote Rust com biblioteca para transformar bytes e binário holo para uso no terminal.
- [x] Definir o layout binário experimental em offsets explícitos, sem dependência da representação de structs Rust.
- [x] Proteger um arquivo de até 256 KiB com um bloco RaptorQ e escrever metadados repetidos em cada cápsula.
- [x] Verificar BLAKE3 por cápsula antes da decodificação e BLAKE3 dos bytes recuperados antes de criar o arquivo de saída.
- [x] Validar entrada vazia, limites de tamanho, perda do início, truncamento, reordenação, arquivos misturados e perda irrecuperável.
- [x] Sobrescrever exatamente 20% dos bytes de um arquivo de teste em quatro cápsulas contíguas e comparar a saída byte a byte.
- [x] Sobrescrever os mesmos 20% em cápsulas escolhidas por 64 sementes pseudoaleatórias e testar o caso irrecuperável com dano distribuído por todas as cápsulas.
- [x] Exercitar pack e unpack pela CLI e documentar a reprodução do experimento.

Artefatos da etapa: Cargo.lock, código, testes automatizados e especificação experimental. Consulte [formato v0.1](format-v0.1.md).

## 2. Contêiner de arquivos e pastas

- [x] Modelar entradas de arquivo/diretório, caminhos relativos, tamanhos, hashes, metadados de conteúdo e ordem canônica. Especificar nomes Unicode, colisões por caixa/normalização, limites de profundidade e regras de portabilidade.
- [x] Implementar scanner incremental e política explícita para links simbólicos, junctions e arquivos alterados durante leitura. Testar caminhos absolutos, UNC, nomes reservados do Windows, travessia e conflitos arquivo/diretório.
- [x] Integrar FastCDC com parâmetros versionados, variando tamanhos mínimo, médio e máximo em benchmarks. Deduplicar por BLAKE3 com identidade de conteúdo. Aplicar Zstd por bloco quando o resultado reduzir o tamanho, com armazenamento direto como fallback.
- [x] Definir manifesto canônico com referências a chunks, IDs de codec, comprimentos comprimido e original e raiz Merkle. Proteger o manifesto com o mesmo modelo de falhas dos dados. Criar conjunto de bytes de referência da serialização.
- [x] Implementar pack de diretório, list, unpack completo e extração seletiva. Usar escrita temporária no destino, finalização segura e política de sobrescrita explícita. Simular erro de disco cheio na decodificação, testar limpeza após falha durante a restauração e selecionar uma entrada com bloco compartilhado.
- [x] Migrar o fluxo de memória integral para streaming, com limites de memória independentes do volume total de entrada ou índice em disco quando necessário.

**Aceite.** Pasta com diretórios vazios, nomes Unicode e arquivos repetidos restaura integralmente. Extração seletiva acessa apenas o manifesto e os blocos requeridos. O ganho de deduplicação aparece no relatório com bytes originais, únicos e armazenados.

A implementação, os limites e a comparação inicial dos três perfis FastCDC estão na [especificação do formato v0.2](format-v0.2.md).

## 3. RaptorQ em escala, inspeção e autocura

- [x] Definir grupos de proteção, símbolos por bloco, mapeamento de ESI, tamanhos máximos e reserva de decodificação. Projetar posicionamento e entrelaçamento para diluir danos contíguos e proteger o bootstrap e o manifesto.
- [x] Implementar scanner de ressincronização local com margem de 8 KiB e limites de CPU e memória sob ruído. Validar cabeçalho, versão, comprimentos, checksum, limites de identificadores e identidade antes de alocar ou atribuir símbolos.
- [x] Criar verify com estado por grupo, contagem de símbolos válidos/duplicados/danificados e checagem de conteúdo. Diferenciar resultado recuperado, recuperável somente após decodificação e dados faltantes.
- [x] Implementar heal para gravar outro arquivo verificável, preservando o original. Adicionar salvage explícito de entradas completas verificadas quando algum grupo for irrecuperável. Relatar lacunas por arquivo.
- [x] Construir injetor de falhas com sementes reprodutíveis. Cobrir cápsulas apagadas, corrupção de cabeçalho, inversão esparsa de bytes, rajadas em múltiplas posições, prefixo/sufixo truncado, deslocamento, duplicatas e reordenação. Avaliar cenários de 5%, 10%, 20% e 30% na região de dados, incluindo perdas concentradas e limiares acima da capacidade.
- [x] Publicar matriz por perfil com padrão de dano, distribuição por bloco, sucesso, sobrecarga, tempo e memória. Derivar a margem por bloco a partir dos resultados.

**Aceite.** Arquivos marcados como íntegros ou reparados passam pela verificação integral de conteúdo. O relatório expressa a recuperação por cenário e por grupo. Com 25 símbolos de reparo para 100 fonte, 25 símbolos são 20% dos 125 gravados, antes da margem de decodificação. Um byte modificado pode inutilizar uma cápsula inteira. [RFC 6330](https://www.rfc-editor.org/rfc/rfc6330.html)

Resultados, sobrecarga, limites e reprodução estão na [especificação HOLO 0.3](format-v0.3.md), com uma comparação exaustiva das posições de rajadas entre o layout contíguo v0.2 e o entrelaçado v0.3 na amostra sintética.

## 4. Interface de codecs, roteamento e dicionários

- [x] Definir interface por bloco para armazenamento direto, Zstd, Zstd com dicionário tradicional e codec de predição. Identificar versão e requisitos do decodificador em cada referência. Reservar IDs numéricos e definir tratamento de codecs desconhecidos.
- [x] Implementar roteamento conservador por assinatura, extensão, amostra de entropia e ganho observado. Limitar custo da sondagem, registrar decisões e testar formatos já comprimidos, mídia, binários, código, logs e dados tabulares.
- [x] Separar preditor e codificador entrópico. Prototipar range coder como baseline para o fluxo autoregressivo e medir rANS incluindo custo de reversão ou armazenamento de distribuições. Fixar normalização, ordem de símbolos, colocação de blocos e comportamento para fluxos truncados por meio de vetores de referência.
- [x] Definir .hdict como pacote de dados declarativo com versão, domínio, arquitetura, parâmetros, licença, origem, limites e digest BLAKE3 completo. Validar dimensões, tamanhos e compatibilidade antes de alocar. Resolver por digest com cache e importação local.
- [x] Gravar arquivos autocontidos por padrão e distribuir o dicionário externo junto ao contêiner quando o usuário o habilitar e o roteador o selecionar. Explicar dependências no list/verify e expor o identificador exato de qualquer modelo ausente.

**Aceite.** O roteador mantém a restauração bit a bit, aplica fallback por ganho líquido e usa o codec gravado durante a leitura. Um dicionário ausente ou incompatível produz diagnóstico acionável.

A [especificação v0.4](format-v0.4.md) documenta os codecs e o cache. A [avaliação do modelo próprio](model-evaluation.md) registra o benchmark aritmético/rANS e o plano de treino e validação da Etapa 5.

## 5. Compressão neural determinística

- Montar corpus versionado e redistribuível, com licenças e hashes, separando treino, validação e teste. Cobrir código, JSON, SQL, logs e texto em português e inglês. Incluir dados fora de distribuição e controles de atribuição.
- Medir armazenamento direto, Zstd rápido, Zstd -19 e 7-Zip -mx=9 e WinRAR/RAR com presets registrados, além de um preditor estatístico. Registrar máquina, versões, comandos, threads, compressão, descompressão, bytes, memória e custos de FEC e modelos.
- Desenvolver um modelo inicial de bytes leve e treinado fora do aplicativo. Comparar arquitetura recorrente pequena, RWKV e SSM por qualidade, custo por byte e complexidade de implementação antes de selecionar o perfil de lançamento.
- Especificar pesos INT8/INT16, acumuladores, deslocamentos, saturação, desempates, estado inicial e resets. Manter referência escalar e comparar cada backend SIMD com vetores de estado e distribuições. Empregar CPU como referência interoperável.
- Medir tamanho de arquivo, p50/p95 e memória com modelos frios/quentes, com e sem pesos incorporados. Ligar o especialista no perfil automático apenas se a melhora superar a sobrecarga e respeitar o orçamento de tempo.

**Aceite.** Artefatos gerados e lidos em Windows x64, Linux x64 e macOS ARM64 recuperam os hashes de referência. O corpus publicado mostra onde o neural oferece ganho e qual custo introduz. Inferência ocorre offline.

A primeira rodada treinou um modelo INT8 de bytes, verificou equivalência entre inferência direta e cache, mediu o híbrido LZ + rede e comparou arquivos completos com RAR. O candidato fica na bancada enquanto o resultado em tamanho e tempo favorecer codecs atuais. A segunda rodada validou proteção compartilhada em disco, comparou Zstd 3 e 6 em arquivos completos e mediu paralelismo e viés online. O formato experimental v0.5 adotou grupos de 256 KiB após a validação com oito grupos. O preditor neural e o paralelismo de codecs seguem na bancada. [Especificação v0.5](format-v0.5.md) [Primeira rodada](model-evaluation.md#etapa-5--primeiro-treino-e-medições) · [Segunda rodada](stage-5-experiments.md)

O corpus v1 congelou 33 amostras, incluindo código real e conjuntos controlados. A terceira rodada mediu HOLO, RAR, 7-Zip, Zstd e um candidato INT8 contextual. O candidato ficou experimental. A matriz nativa de leitura cruzada passou em Windows x64, Linux x64 e macOS ARM64. [Corpus e resultados](stage-5-corpus-results.md)

A v0.5.1 adicionou um perfil estruturado opt-in para registros regulares. A transformação colunar venceu o Zstd 19 nos três conjuntos estruturados sintéticos e reduziu o contêiner misto em 18,4%. O seletor atual é determinístico. A ativação por padrão depende de amostras reais mais variadas. [Formato e benchmark](structured-compression.md)

A v0.5.2 trata mudança de esquema em janelas. A medição separou o modo sólido do nível máximo do RAR e mostrou ganho pequeno no corpus misto e ganho expressivo em versões quase idênticas. Os superblocos e os símbolos de 2 KiB continuam em avaliação. [Resultados](schema-drift-and-solid.md)

**Etapa 5 concluída.** O corpus e a matriz passam no critério de aceite. A última rodada mediu carregamento e reutilização dos pesos e testou um estado recorrente inteiro. A seleção de um codec neural de produção fica para uma rodada futura de pesquisa, com RWKV, SSM e um conjunto de produção redistribuível. [Medições de fechamento](stage-5-corpus-results.md#medições-de-fechamento)

## 6. Exploração virtual e busca semântica

A primeira entrega adicionou leitura por deslocamento com um buffer definido pelo chamador e prévia de texto pelo CLI. A leitura verifica os hashes dos chunks acessados. Os testes de I/O cobrem o formato intercalado e os grupos compartilhados. A busca lexical inicial compara sequências UTF-8 exatas, com limite de bytes e ocorrências. [Prévia](cli.md#compactar-e-extrair) · [Busca](cli.md#buscar-texto)

- Criar API de leitura lógica por entrada e intervalo, reutilizada pelo CLI, visualizador e busca. Ler chunks e trechos sob demanda, com orçamento de memória e cancelamento.
- Versionar o índice opcional, com IDs das entradas, offsets, origem dos trechos e IDs do modelo e tokenizador. Incluir o índice na proteção por grupo e medir tamanho, geração, tempo de consulta e impacto de índice ausente ou danificado.
- Implementar segmentação determinística, embeddings locais pré-instaláveis e busca lexical para comparação e fallback. Testar consultas em português e inglês com julgamentos de relevância.
- Fornecer list, search e prévia em memória. Confirmar com rastreamento de I/O a ausência de extração integral e evitar persistir trechos sensíveis em logs, cache ou arquivos temporários por padrão.
- Validar formatação e extração de texto de documentos selecionados com limites de tamanho, tempo e quantidade de trechos. Tratar PDFs escaneados, OCR e montagem como unidade do sistema como extensões posteriores.

**Aceite.** Consultas offline retornam arquivos e trechos navegáveis. O pacote permanece extraível com o índice ausente ou sem o modelo de embeddings disponível.

**Etapa 6 concluída na v0.6.0.** O índice opt-in retorna trechos navegáveis. A bancada verificou consultas bilíngues, cancelamento de leitura, extração sem índice e extração com modelo incompatível. Esta entrega cobre os formatos UTF-8 descritos na especificação. [Formato e validação](format-v0.6.md)

## 7. HOLO Studio

**Critério funcional validado.** O fluxo offline de criação, busca, recuperação de entrada e reparo passou no Windows. O Studio distribui um instalador por usuário e oferece dois perfis de compactação com a proteção RaptorQ padrão. Variações da intensidade de proteção ficam vinculadas à comparação da Etapa 8. A instalação isolada foi validada localmente. A associação opt-in em ambiente limpo está no workflow do Studio. [Instalação e uso](studio.md)

- Prototipar fluxo de abrir, criar, explorar, buscar, verificar e reparar. Selecionar WPF para foco Windows ou Avalonia se o custo de manutenção e distribuição justificar expansão. Documentar a decisão após uma integração mínima com Rust.
- Definir interface versionada com eventos de progresso, erro estruturado e cancelamento. Avaliar subprocesso com protocolo estável e FFI C conforme distribuição, estabilidade de ABI e isolamento de falhas.
- Implementar arrastar e soltar, presets de compactação e proteção, árvore de entradas, prévia, diagnóstico de saúde e gerenciador local de dicionários. Exibir custo estimado do perfil e permitir configurar destino e conflitos.
- Implementar navegação por teclado, escala de texto, foco, leitores de tela e contraste. Medir responsividade durante tarefas longas e verificar que cancelar fecha arquivos e limpa temporários.
- Distribuir instalador offline para Windows x64. Validar instalação, primeira execução, desinstalação e associação .holo opt-in em máquina limpa. Considerar menu de contexto após validar instalação e upgrade.

**Aceite.** Uma pessoa consegue compactar uma pasta, buscar conteúdo, recuperar uma entrada e reparar uma cópia danificada pela GUI, em máquina sem conexão.

## 8. Qualidade, desempenho e compatibilidade

**Etapa 8 homologada.** A matriz nativa e o workflow do Studio passaram no GitHub. A suíte inclui mutações determinísticas e leitura concorrente. O benchmark fixou uma referência de p50 e p95, mediu RSS para 10 GiB altamente deduplicáveis e comparou geometrias RaptorQ em simulação. O inventário de componentes tem checagem no workflow. [Resultados e exceções](stage-8-quality.md)

- Montar CI para Rust em Windows x64, Linux x64 e macOS ARM64. Executar formatação, lint, testes, fixtures cruzadas, cenários de falha e builds release. Definir versões mínimas suportadas após testar nessas plataformas.
- Adicionar fuzzing para cápsulas, manifesto, .hdict, codecs, caminhos e entradas da GUI vindas do núcleo. Estabelecer limites de bytes de saída, entradas, profundidade, metadados, símbolos e memória. Exercitar arquivos de expansão extrema, acesso concorrente, cancelamento e diretórios com links.
- Comparar perfis de proteção com menor sobrecarga, incluindo agrupamento de payloads pequenos e controle de redundância. Usar máquina de referência e corpus fixos para três famílias de medição: pasta cotidiana, conjunto com versões duplicadas e arquivo grande de alta entropia. Medir p50/p95, pico de RSS, taxa de leitura/escrita, tamanho final, ganho líquido e tempo de reparo.
- Usar como metas iniciais para calibrar na primeira rodada: pack p95 até 5 s para pasta de 100 MiB no perfil rápido; verificações de memória com pasta de 10 GiB e orçamento de 512 MiB para a CLI; regressão máxima de 10% nos tempos p95 do baseline aprovado. Publicar máquina, armazenamento, tamanho do corpus e exclusões de amostra.
- Auditar licenças de dependências, modelos e corpus. Publicar avisos, hashes, manifesto de componentes e instruções de build. Verificar operação no modo avião e identificar qualquer proposta de integração online como opcional.

**Aceite.** Matriz de CI aprovada, limites exercitados com arquivos adversos e métricas acompanhadas de resultados reproduzíveis ou exceções documentadas.

## 9. Candidata à versão estável

**Formato congelado na 1.0.0.** O contêiner 0.5 e o índice opcional 0.6 formam o formato estável, e o contêiner da ADR-007 virá como versão nova. [Contrato](release-format.md) · [ADR-008](decisions.md#adr-008--formato-estável-da-10)

**Candidata preparada.** O contrato de leitura, as amostras e os critérios de bloqueio estão registrados. A matriz verifica os próprios pacotes com SHA-256 e commit de origem. A homologação aguarda a execução nativa desses workflows. [Contrato e amostras](release-format.md) · [Pacotes e critérios](release-candidate.md)

- Congelar a especificação pública de cápsulas, manifesto, IDs, perfis, .hdict, codecs e limites. Publicar regras para leitura de versões anteriores, rejeição de recursos obrigatórios desconhecidos e migração dos experimentos.
- Publicar fixtures mínimas e completas com hashes, resultados de recuperação, vetores de codecs e exemplos de incompatibilidade para implementações independentes.
- Validar distribuição limpa e atualização incluindo assinaturas quando disponíveis, checksums, licenças, modelos opcionais e instruções offline. Rodar teste fim a fim de CLI, GUI e build para cada plataforma suportada.
- Registrar limitações, política de correções, canal para relatos de falhas e critérios de bloqueio: perda silenciosa, gravação fora do destino, incompatibilidade de decodificação ou falha em perfil de recuperação anunciado.

**Aceite.** Toda regressão bloqueante está resolvida e a matriz de compatibilidade usa os próprios artefatos candidatos à distribuição.

## 10. Lançamento 1.0.0

- Finalizar release notes, guia de uso, especificação, benchmarks, corpus redistribuível, suporte por plataforma e declaração de dependências para leitura offline.
- Gerar artefatos de distribuição e hashes a partir do commit aprovado. Preparar tag anotada local e instruções de publicação para o mantenedor conforme o fluxo do repositório.
- Repetir o smoke test com os binários finais. Guardar fixtures estáveis, resultados de lançamento e processo de patches compatíveis com o formato 1.0.

**Aceite.** Arquivos gerados pela 1.0.0 passam na matriz de leitura e recuperação documentada. CLI, GUI Windows e documentação saem juntos com seus checksums.

## Pós-1.0

**Contêiner 0.7 entregue na 1.1.0.** Regiões separadas, proteção escolhível e delta saíram da bancada para o `pack`. [Formato 0.7](format-v0.7.md) · [Medições](desempenho-contra-rar.md#entrega-4--contêiner-07-na-cli)

- **Mídia perceptual.** Adotar somente com opt-in e identificação explícita por entrada; definir métricas de qualidade e interoperabilidade dos modelos. Um modo com resíduo exige teste de restauração integral.
- **Montagem no sistema operacional.** Exploração interna está no escopo 1.0. Montagem como unidade depende de integração, permissões e validação por plataforma.
- **P2P e catálogo comunitário online.** Tratar como componentes opcionais. Definir transporte, descoberta, confiança e verificação por identidade antes da implementação. Cápsulas identificáveis fornecem os dados do protocolo de armazenamento.
- **Reconstrução contextual.** Qualquer conteúdo inferido deve ser exportado separadamente e identificado como estimativa. A recuperação íntegra exige hash de conteúdo correspondente.
