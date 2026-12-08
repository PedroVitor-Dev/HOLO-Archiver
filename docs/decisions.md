# Registro de decisões

O roadmap registra o que queremos entregar. Esta página explica as decisões que afetam formato, produto ou compatibilidade. Quando uma direção mudar, adicione uma entrada com o novo motivo e marque a anterior como substituída, mantendo o histórico.

| ID | Decisão | Estado | Referência |
| --- | --- | --- | --- |
| ADR-001 | Núcleo Rust e execução offline | Aceita | `dce1c65` |
| ADR-002 | Deduplicação por conteúdo e extração seletiva | Aceita para o formato experimental | `2bdedf8` |
| ADR-003 | Reparar em cópia e separar resgate de recuperação integral | Aceita | `66d94f7` |
| ADR-004 | Medir compactação pelo tamanho final e preservar lossless por padrão | Aceita como diretriz | [Roadmap](roadmap.md#metas-de-produto-e-comparação) |
| ADR-005 | Preditor aritmético e dicionário externo opt-in na v0.4 | Aceita para o formato experimental | [Avaliação do modelo](model-evaluation.md) |
| ADR-006 | Gravar as saídas da extração de pastas em threads auxiliares | Aceita | [Desempenho contra o RAR](desempenho-contra-rar.md#entrega-2--extração-de-pastas-com-gravação-paralela) |
| ADR-007 | Regiões separadas, metadados em duas cópias, grupos de até 2 MiB e delta limitado no próximo contêiner | Implementada no formato 0.7, na 1.1.0 | [Formato 0.7](format-v0.7.md) |
| ADR-008 | Formato estável da 1.0: contêiner 0.5 com índice opcional 0.6 | Aceita | [Contrato de compatibilidade](release-format.md) |
| ADR-009 | Proteção normal, cerca de 10%, como padrão do 0.7 | Aceita | [Entrega 4](desempenho-contra-rar.md#entrega-4--contêiner-07-na-cli) |
| ADR-010 | Atualizações do Studio pelas versões publicadas no GitHub | Aceita | [Atualizações](studio.md#atualizações) |

## ADR-001 · Núcleo Rust e execução offline

A biblioteca Rust implementa o formato e a CLI serve de primeira interface para testar o fluxo. Os arquivos são processados na máquina do usuário. A escolha da interface desktop e da ponte com Rust será feita depois de um protótipo de integração. Revise essa divisão após medir distribuição, isolamento de falhas, cancelamento e compatibilidade do desktop.

## ADR-002 · Deduplicação e extração seletiva

A v0.2 adotou FastCDC, armazenamento por bloco e um manifesto indexado. Essa escolha permite reaproveitar blocos entre arquivos e ler apenas o conteúdo solicitado. Um fluxo de compactação sólido maior pode oferecer ganho em entradas com pouca duplicação, com custo de acesso aleatório. Reavalie tamanhos de bloco ou um perfil sólido na presença de ganhos medidos em pastas representativas e limites aceitáveis de prévia.

## ADR-003 · Reparar em cópia e resgatar arquivos completos

O reparo reconstrói um novo contêiner e verifica o conteúdo integral. Quando faltam grupos, o usuário pode solicitar resgate, com lista de omissões e apenas arquivos completos cujo hash confere. A v0.3 intercala quatro grupos para distribuir alguns padrões de dano. Revise a geometria e o custo do perfil com dados da matriz de falhas e medições de tamanho, tempo e memória. [Especificação v0.3](format-v0.3.md)

## ADR-004 · Tamanho final e lossless por padrão

O arquivo restaurado deve corresponder aos bytes originais no modo padrão. A meta inicial de 25% abaixo do tamanho do RAR se aplica ao corpus de texto, código e logs descrito no roadmap. A comparação inclui metadados, proteção e os componentes necessários à leitura offline. Um modo perceptual futuro exigirá escolha explícita. Revise a meta e os perfis após publicar a linha de base do corpus representativo, com versão, preset e método de medição. [Metas de produto](roadmap.md#metas-de-produto-e-comparação)

## ADR-005 · Preditores e dicionários

A v0.4 usa codificação aritmética inteira para consumir a distribuição na mesma ordem em que ela é produzida. O experimento rANS obteve tamanhos equivalentes nas quatro amostras e usou até 1 MiB adicional para guardar as frequências. O empacotador padrão produz arquivos autocontidos. O dicionário externo exige opção explícita e a dependência só entra quando há redução suficiente no contêiner. Revise a decisão com um corpus real, perfis de tamanho e velocidade e medições da sobrecarga de modelos. [Avaliação do modelo](model-evaluation.md)

## ADR-006 · Saídas da extração em threads auxiliares

Na extração de pastas com muitos arquivos pequenos, o HOLO gastava a maior parte do tempo criando cada arquivo, gravando seu conteúdo e esperando a sincronização com o disco. Ler e conferir o `.holo` custava pouco. Agora a thread principal continua lendo e conferindo cada byte, e quatro threads auxiliares criam, gravam e sincronizam os arquivos já verificados. Em 2.000 arquivos pequenos, num NVMe com antivírus em tempo real, uma, duas, quatro, oito e dezesseis threads deram p50 de 1.420, 804, 578, 582 e 558 ms. Acima de quatro, a criação de arquivos passou a disputar o sistema de arquivos. Arquivos de até 1 MiB são restaurados em memória, com no máximo 16 MiB aguardando gravação. Arquivos maiores continuam gravados em fluxo pela thread principal, e só a sincronização vai para uma auxiliar. A pasta só é publicada depois de todas as sincronizações, então valem as mesmas garantias de verificação, escrita e publicação atômica. Dispensar a sincronização foi descartado: depois de uma queda de energia, a pasta publicada poderia ter conteúdo incompleto. Revise o número de threads e os limites de memória ao medir discos rígidos, unidades de rede e sistemas sem antivírus em tempo real.

## ADR-007 · Regiões separadas e delta limitado no próximo contêiner

Na v0.5, cada símbolo de 1.024 B leva 78 B de cabeçalho e checksum, o manifesto JSON guarda os hashes em hexadecimal, e perder o manifesto ou o rodapé inutiliza o arquivo. Uma bancada gravou os mesmos blocos num contêiner com os payloads em sequência, os reparos RaptorQ numa região própria, um mapa com 8 B de BLAKE3 por símbolo e um manifesto binário com hashes brutos, compactado e codificado em duas cópias que decodificam sozinhas. Com grupos de até 4 MiB e a mesma regra de ceil(K/3) + 4 reparos, o arquivo ficou de 7,7% a 25,9% menor nas seis famílias, e a extração saudável ficou 26% e 35% mais rápida na mídia e na alta entropia. Com orçamento relativo, o maior dano tolerado ficou igual ou maior em todos os padrões. Nas rajadas e no dano concentrado, passou de 0% a 18,5% para 3% a 25,5%, conforme a família. O próximo contêiner experimental segue essa organização, com grupos de até 2 MiB. Quando o último grupo fica abaixo de metade do limite, ele e o anterior dividem seus bytes ao meio. Sem isso, um último grupo de cerca de 35 KB derrubava os arquivos pequenos com 0,5% de dano concentrado. Com 2 MiB equilibrados, a restauração com dano da mídia ficou no nível do atual, e a da alta entropia, 21% mais rápida. Blocos parecidos podem ser gravados como delta de um bloco anterior com as mesmas bordas, em cadeias de até oito deltas que recomeçam no limite. Nas 30 versões, o arquivo caiu 85,7%. O `pack` continua gravando a v0.5 até existirem a especificação, um escritor em fluxo e a leitura das versões anteriores. Ficaram de fora, por ora, a regra de ceil(K/4) + 4 reparos, que chegou a −18,2% no misto mas baixou o dano sorteado tolerado de 25,5% para 20,5%, e o delta contra o bloco anterior do mesmo arquivo, que chegou a −19,8% com o pack 58% mais lento. A meta de 20% no misto não foi atingida, porque acima do payload sobra quase só reparo. O escritor guarda a paridade até o fim da região fonte. Grupos de 4 MiB deixaram a restauração com dano da mídia 37% mais lenta. Nas versões e nos registros, com grupos de 2 MiB, ela levou de 9% a 16% a mais que no atual. Quando o dano passa do limite, um grupo maior perde mais arquivos de uma vez. O leitor tolera um deslocamento por arquivo, contra um por cápsula na v0.5. Revise ao especificar o formato, ao medir a memória da reconstrução e ao definir um contrato de recuperação por perfil.

## ADR-008 · Formato estável da 1.0

A 1.0.0 congela o contêiner 0.5 gravado pelo `pack` e a cópia 0.6 com índice semântico gravada pelo `index`. A série 1.x lê, verifica, repara e resgata esses arquivos como estão especificados. Esperar o contêiner da ADR-007 atrasaria a CLI e o Studio por um formato que ainda não tem especificação, escritor em fluxo nem leitura das versões anteriores. Lançar sem congelar deixaria os arquivos da 1.0 sem garantia de leitura. O contêiner da ADR-007 entra depois com uma versão própria no rodapé, lida ao lado das anteriores. O preço é manter na série 1.x os limites da v0.5. Na [linha de base](desempenho-contra-rar.md#tamanho-final), o arquivo ficou de 1,33× a 34,03× o tamanho do RAR m5 sólido com 10% de recuperação. Perder o manifesto ou o rodapé inutiliza o arquivo, e o formato não guarda datas de modificação por entrada. Revise quando o contêiner da ADR-007 tiver especificação, escritor em fluxo e leitura das versões anteriores. [Contrato de compatibilidade](release-format.md)

## ADR-009 · Proteção normal como padrão do 0.7

Na 1.0, todo arquivo recebia ceil(K/3) + 4 símbolos de reparo por grupo, e vídeos, fotos e outros dados já comprimidos cresciam cerca de 47%. O 0.7 deixa o nível ser escolhido: nenhum, normal com ceil(K/10) + 2 ou alto com ceil(K/3) + 4. O padrão passou a ser o normal, perto do orçamento do registro de recuperação de 10% do RAR. Com ele, dados incompressíveis crescem cerca de 12% e um dano concentrado menor que um décimo de cada grupo continua reparável. A alternativa de manter o nível alto como padrão preservaria a resistência da 1.0, mas manteria a mídia bem acima do RAR. A de não proteger por padrão chegaria ao menor tamanho, mas tiraria do HOLO o reparo, que é a razão de existir do formato. Quem precisa da resistência anterior escolhe `--protection high`, ou a opção Alta no Studio. Revise depois de comparar a recuperação do HOLO e do RAR com o mesmo orçamento de reparo.

## ADR-010 · Atualizações pelo GitHub

Quem instalava o HOLO Studio só descobria uma versão nova visitando o GitHub, e muitos ficavam em versões com defeitos já corrigidos. Agora, o Studio consulta a API de versões do GitHub ao abrir, no máximo uma vez por dia, e oferece a atualização. O instalador baixado é conferido pelo SHA-256 que o workflow de release publica junto com ele e pela versão gravada no executável. Depois, o próprio instalador, que espera o Studio fechar, faz a troca dos arquivos. A consulta pode ser desligada em **Ajuda** e não envia dados do usuário além da versão do Studio, no User-Agent. A alternativa de só avisar, sem baixar, deixaria o trabalho de conferir o download com o usuário. A de instalar em silêncio, sem perguntar, trocaria o programa enquanto ele está em uso. O SHA-256 vem do mesmo lugar que o instalador, então protege contra downloads corrompidos e trocados no caminho, mas não contra uma conta do GitHub comprometida. Revise quando o instalador do Windows passar a ter assinatura de código, para conferir também o autor.

## Como registrar uma revisão

Cada nova entrada deve indicar estado, contexto, decisão, alternativas relevantes, consequências, evidência e condição de revisão. Quando houver substituição, inclua o ID novo na entrada antiga. Registre mudanças que afetam o uso no [histórico](../CHANGELOG.md), alterações de formato na especificação correspondente e mudanças de escopo no [roadmap](roadmap.md).
