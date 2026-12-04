# Formato 0.8 e gravação incremental

Use `holo pack Origem dados.holo --format 0.8` para criar um contêiner com gerações. O primeiro salvamento pela unidade também converte um contêiner 0.7 elegível. Os leitores precisam reconhecer a versão 0.8 para mostrar as gerações novas.

## Disposição física

O contêiner começa com 32 bytes. Um arquivo convertido mantém o conteúdo e a paridade da base 0.7 nos deslocamentos originais. Após confirmar a primeira geração, o HOLO atualiza o byte de versão no cabeçalho. Um arquivo criado em 0.8 começa com um cabeçalho próprio e tem os grupos da primeira geração logo depois.

- Cada grupo novo contém os blocos comprimidos, os símbolos RaptorQ do grupo e duas cópias do mapa de integridade. A proteção segue o perfil escolhido na criação do arquivo.
- O manifesto registra o caminho e a ordem dos blocos de cada arquivo, as dependências delta e as localizações físicas dos grupos. Grupos existentes ficam referenciados nos deslocamentos em que já estavam.
- Duas cópias comprimidas da atualização do manifesto precedem dois registros de publicação de 96 bytes. Cada registro contém a posição da atualização, seu BLAKE3, o fim da base, o perfil de proteção e um checksum que cobre o registro.

## Proteção adaptativa

O código 3 no byte 72 do registro de publicação identifica o perfil Camaleão. Ele usa uma base 0.8 própria. Os grupos acrescentados registram um campo layer com Light, Standard ou Critical. Em um grupo com K símbolos fonte, a paridade é de ceil(3K/100) + 2, ceil(10K/100) + 2 ou ceil(20K/100) + 2, respectivamente.

O leitor valida a camada mínima exigida pelos caminhos do manifesto. O maior nível é propagado aos blocos compartilhados e às bases de delta. Grupos existentes com proteção suficiente permanecem em suas posições físicas. Uma promoção lê o payload protegido anterior e o acrescenta em um novo grupo. A regra de classificação deste perfil faz parte da compatibilidade em disco. [Modo Camaleão](chameleon.md)

## Salvamento e recuperação

O HOLO lê os blocos que podem ter mudado, compara seus hashes e reaproveita os blocos idênticos. Grava os novos blocos, calcula a proteção dos novos grupos e confere esses grupos por leitura. Reserva os dois espaços dos registros de publicação e sincroniza os dados e o manifesto antes de colocar um registro válido no disco. O HOLO sincroniza a publicação antes de confirmar o salvamento ao aplicativo.

O leitor começa pelo fim. Se houver uma gravação interrompida, procura para trás o registro completo mais recente. Uma cópia íntegra do manifesto permite recuperar a geração. Se o registro estiver íntegro e ambas as cópias do manifesto falharem, a leitura informa o erro. Na próxima gravação, o HOLO descarta qualquer sufixo posterior ao último registro válido.

`verify` indica recuperação quando falta um dos registros de publicação ou quando encontra uma gravação interrompida depois da última geração. Os testes encerram um processo depois de gravar e sincronizar metade do primeiro registro e depois de sincronizar o primeiro registro completo. O primeiro cenário preserva a geração anterior. O segundo recupera a nova com um registro disponível. O teste também confirma que é possível gravar novamente e voltar ao estado íntegro. O ensaio reproduz interrupção do processo. Uma queda de energia do dispositivo continua fora da cobertura.

Uma edição pequena grava apenas as mudanças nas tabelas do manifesto e aponta para a geração anterior. Depois de 16 atualizações parciais consecutivas, ou em uma mudança estrutural maior, o HOLO grava um manifesto completo para limitar o trabalho de reabertura. A confirmação ainda percorre os metadados em memória. Os dados comprimidos, mapas e paridade dos grupos anteriores permanecem nos mesmos deslocamentos. Use `holo heal dados.holo compactado.holo` para gravar uma cópia que contém apenas os grupos necessários à geração atual.

## Integridade e compatibilidade

Na extração, o HOLO verifica o BLAKE3 de cada bloco e usa a ordem autenticada pelo manifesto. Entradas alteradas com vários blocos podem exibir `-` no campo de hash agregado de `list --long`. Isso permite confirmar uma edição pequena sem recalcular o BLAKE3 linear do arquivo inteiro. Entradas empacotadas e entradas preservadas mantêm o digest agregado quando disponível.

A opção 0.8 usa blocos de entrada de até 64 KiB em posições fixas na criação. O formato padrão do comando `pack` continua em 0.7. A edição montada aceita arquivos 0.7 e 0.8 sem índice semântico. Em contêineres 0.8, `patch-entry` e `replace-entry` também confirmam por acréscimo. [Comandos de montagem e edição](cli.md#editar-pela-unidade)

## Catálogo de snapshots

Uma atualização completa ou parcial do manifesto pode incluir o campo opcional snapshots. O catálogo identifica a versão anterior à primeira captura e as capturas explícitas em ordem de publicação. Cada registro guarda a data UTC em segundos Unix e o fim lógico da sua publicação. Um fim igual a zero aponta para a própria geração que contém esse catálogo. A versão inicial usa data nula.

A próxima gravação substitui a referência zero pelo fim da geração que ela representa. Os registros antigos continuam em seus deslocamentos originais e o novo manifesto carrega o catálogo. A abertura de uma captura histórica exige um dos registros de publicação dessa captura. Um 0.7 convertido pode usar os metadados da base para restaurar a versão inicial. A abertura histórica recusa o pedido se ambos os registros da geração escolhida estiverem danificados.

O campo fica ausente em arquivos sem snapshots. O catálogo exige um leitor atualizado. [Usar snapshots](snapshots.md)

## Medição no WinFsp

Um arquivo de origem incompressível de 50 GiB gerou um `.holo` sem dados esparsos. A medição usou `--format 0.8 --protection none --no-structured`. A unidade estava aberta e já havia lido um byte no ponto de gravação. Foi alterado um byte a 25 GiB mais 12.346 bytes, com confirmação explícita via `FlushFileBuffers`.

| Métrica | Resultado |
| --- | ---: |
| Tamanho do contêiner antes da edição | 54.652.694.526 bytes |
| Crescimento físico | 67.424 bytes |
| Bytes lidos pelo processo HOLO durante a medição | 132.096 bytes |
| Bytes escritos pelo processo HOLO durante a medição | 132.960 bytes |
| Tempo para editar e confirmar | 776 ms |

O teste remontou o contêiner e leu o byte alterado e outro byte em uma região preservada. Um teste separado com proteção normal danifica o payload de um grupo acrescentado e verifica sua recuperação por RaptorQ.
