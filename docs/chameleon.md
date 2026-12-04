# Modo Camaleão

O Camaleão agrupa os blocos comprimidos por nível de proteção RaptorQ. A seleção é automática pelo nome e pela extensão. Grupos de vídeos e instaladores ocupam menos espaço de paridade e documentos, bancos e saves recebem mais símbolos de reparo.

~~~powershell
holo pack .\Projeto .\projeto.holo --protection chameleon
holo list .\projeto.holo --long
holo verify .\projeto.holo
~~~

No Studio, abra **Compactar** ou **HOLO → Adicionar para o arquivo…** no Explorer e selecione **Camaleão** em **Proteção contra danos**.

| Camada | Exemplos | Símbolos de reparo por grupo |
| --- | --- | --- |
| Crítica | Documentos de texto e escritório, PDF, SQLite, SQL, saves e journals | 20% + 2 símbolos |
| Padrão | Tipos sem regra específica | 10% + 2 símbolos |
| Leve | Vídeos como MP4 e MKV, instaladores EXE, MSI, MSIX e imagens ISO | 3% + 2 símbolos |

O percentual é aplicado ao número de símbolos fonte e arredondado para cima. Os dois símbolos adicionais dão margem ao decodificador. Mapas de integridade e metadados somam espaço ao contêiner. A proteção atua por grupo e o resultado depende de como o dano se distribui.

Se arquivos de camadas diferentes compartilham um bloco, o HOLO grava uma única cópia com a proteção mais alta necessária. Bases de delta herdam a mesma exigência. Se uma edição ou um snapshot passar a exigir mais proteção de um bloco existente, o HOLO acrescenta um grupo mais forte preservando a geração anterior.

O perfil usa o formato 0.8 e exige uma versão com o leitor Camaleão. A opção escolhe 0.8 quando omitido o formato. O Camaleão permite montar, editar, capturar snapshots, restaurar e reparar uma cópia sem histórico. Para criar um índice semântico, reempacote os dados em um contêiner com proteção uniforme. Na criação, o HOLO usa um arquivo temporário para os blocos comprimidos enquanto resolve os níveis das referências compartilhadas.

## Comparação local com RAR

Uma execução no Windows usou um pacote misto de 47.415.008 bytes. A amostra contém 32 MiB de dados pseudoaleatórios rotulados como vídeo, 8 MiB como instalador, 2 MiB como save e 1 MiB de binário genérico. Ela também contém um banco SQLite real com 7.500 registros e um documento de texto. As entradas pseudoaleatórias representam conteúdo com pouca margem para compressão.

| Perfil | Tamanho final | Compactar | Extrair |
| --- | ---: | ---: | ---: |
| HOLO 0.7 normal | 52.911.997 bytes | 517 ms | 115 ms |
| HOLO 0.8 normal | 52.713.584 bytes | 388 ms | 103 ms |
| HOLO 0.8 Camaleão | **50.155.198 bytes** | **381 ms** | **98 ms** |
| WinRAR 7.23, máximo, sólido, recuperação de 10% | 52.000.198 bytes | 1.335 ms | 177 ms |

O Camaleão ficou 4,85% menor que o HOLO 0.8 normal e 3,55% menor que o RAR neste pacote. Os dois perfis 0.8 gravaram os mesmos 47.081.074 bytes de dados comprimidos. Os SHA-256 de todos os arquivos restaurados coincidiram com os da origem.

As proteções dos programas cobrem danos de formas diferentes. O RAR usou um registro de recuperação global, com a opção `-m5 -s -rr10`. No HOLO, a redundância foi distribuída pelas classes, com recuperação por grupo. Os tempos representam a execução local e variam conforme os arquivos, o disco e a máquina.

[Formato 0.8](format-v0.8.md) · [CLI](cli.md) · [Snapshots](snapshots.md)
