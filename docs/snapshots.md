# Snapshots incrementais

Um snapshot registra a árvore de uma pasta em um .holo existente. O arquivo continua abrindo na versão atual. O histórico permite escolher uma captura anterior e restaurá-la para uma pasta nova.

## No HOLO Studio

1. Abra um .holo 0.7 ou 0.8 sem índice semântico.
2. Arraste a pasta atualizada para a janela com esse arquivo aberto e escolha **Adicionar Snapshot**. O menu **Ferramentas → Adicionar snapshot** também aceita a pasta pela caixa de seleção.
3. Em **Ferramentas → Histórico de snapshots**, escolha uma versão e use **Restaurar para nova pasta**. O HOLO nomeia a pasta de saída com o número do snapshot.

No Explorer x64, solte uma única pasta diretamente no ícone do .holo e confirme **Adicionar Snapshot** no Studio. O gesto fica disponível quando o HOLO é o aplicativo associado a .holo e a instalação inclui os comandos do Explorer. O menu de contexto também oferece **HOLO → Adicionar snapshot…**, em **Mostrar mais opções** no Windows 11.

A pasta representa a árvore completa da nova versão. Um item removido da origem deixa de aparecer na versão atual, mas continua nas capturas que o contêm. A primeira operação registra a **Versão inicial** e a nova captura, com o número 2. A data da versão inicial aparece como desconhecida. As capturas seguintes exibem o horário local da gravação.

## Na CLI

~~~powershell
holo pack Projeto projeto.holo
holo snapshot add projeto.holo Projeto
holo snapshot list projeto.holo
holo snapshot verify projeto.holo 1
holo snapshot restore projeto.holo 1 Projeto-original
~~~

Guarde o contêiner fora da pasta de origem. A restauração exige um destino novo e verifica os blocos antes de publicar a pasta. Os comandos aceitam **--dict-dir** quando a versão escolhida depende de um dicionário externo. A listagem imprime **snapshot**, número e data Unix em segundos, separados por tabulação. A versão inicial usa um hífen na coluna de data.

## Espaço e recuperação

O HOLO lê a pasta para verificar seus bytes. Arquivos idênticos encontrados na versão atual reaproveitam os blocos e a paridade. No perfil Camaleão, uma mudança de nome que passe a exigir mais proteção acrescenta um grupo mais forte. O FastCDC separa dados novos ou alterados para procurar blocos iguais. A publicação acrescenta os grupos novos e duas cópias do manifesto. Uma captura sem mudanças nos arquivos ainda ocupa o espaço do catálogo e dos registros de publicação.

A restauração busca diretamente o manifesto da captura escolhida e lê apenas os blocos daquela versão. Grupos históricos mantêm a proteção RaptorQ do perfil usado no contêiner. Uma gravação comum pela unidade atualiza a versão de trabalho e preserva as capturas explícitas.

A primeira captura de um 0.7 passa a usar o formato 0.8. Leitores anteriores ao suporte ao catálogo precisam ser atualizados para abrir o resultado. O catálogo comporta até 4.096 versões, incluindo a inicial. Reparar ou indexar o pacote inteiro fica bloqueado enquanto houver histórico, pois as operações geram uma cópia de uma única geração. Restaure a captura desejada para trabalhar em uma cópia independente.

## Medição local

Teste no Windows com 20 arquivos de 1 MiB, dados pseudoaleatórios e proteção normal. A segunda captura alterou 1 KiB de um único arquivo, com 19 arquivos idênticos à versão inicial.

| Operação | Resultado |
| --- | ---: |
| Contêiner inicial | 23.560.368 bytes |
| Crescimento após a captura | 167.131 bytes, cerca de 0,71% |
| Tempo de captura | 37 ms |
| Restauração da versão inicial | 50 ms |
| Restauração da segunda versão | 48 ms |

Os SHA-256 de todos os arquivos das duas restaurações coincidiram com os originais correspondentes. Os tempos são de uma execução local e dependem da leitura da origem, do disco e do tipo de alteração.

[Formato 0.8](format-v0.8.md) · [Manual do Studio](studio.md) · [Manual da CLI](cli.md)
