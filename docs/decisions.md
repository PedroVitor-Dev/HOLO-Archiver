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

## Como registrar uma revisão

Cada nova entrada deve indicar estado, contexto, decisão, alternativas relevantes, consequências, evidência e condição de revisão. Quando houver substituição, inclua o ID novo na entrada antiga. Registre mudanças que afetam o uso no [histórico](../CHANGELOG.md), alterações de formato na especificação correspondente e mudanças de escopo no [roadmap](roadmap.md).
