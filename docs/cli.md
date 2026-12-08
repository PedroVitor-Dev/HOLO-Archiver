# Manual da CLI

## Compilar e executar

```powershell
cargo build --locked --release
cargo run --locked --release -- --help
```

No Windows, o executável fica em `target/release/holo.exe`. Neste manual, `holo` representa esse executável. Você também pode substituir `holo` por `cargo run --locked --release --`. Coloque entre aspas caminhos que contêm espaços.

## Comandos

| Comando | Comportamento |
| --- | --- |
| `holo --help` | Mostra os comandos disponíveis. |
| `holo compat list\|test ARQUIVO` | Lista as entradas ou testa a integridade de um arquivo externo. |
| `holo compat extract ARQUIVO NOVA_PASTA` | Extrai todas as entradas para uma pasta nova. |
| `holo compat extract-entry ARQUIVO ENTRADA NOVO_ARQUIVO` | Extrai uma entrada pelo caminho listado. |
| `holo compat export zip\|7z ORIGEM NOVO_ARQUIVO` | Exporta um arquivo ou pasta com o 7-Zip. |
| `holo compat export-split zip\|7z ORIGEM NOVA_PASTA NOME TAMANHO` | Exporta em volumes e publica a pasta após verificar todas as partes. |
| `holo --version` | Mostra a versão do executável, como `holo 1.4.0`. |
| `holo language [list \| set IDIOMA \| auto]` | Mostra, lista, salva ou volta a seguir o idioma do sistema nas mensagens. [Idioma das mensagens](#idioma-das-mensagens) |
| `holo pack ENTRADA SAÍDA.holo [--dict PACOTE.hdict] [--structured | --no-structured] [--protection normal | high | none | chameleon] [--format 0.8 | 0.7 | 0.5]` | Empacota um arquivo ou o conteúdo de uma pasta no formato 0.7, com a proteção normal por padrão. Use 0.8 para criar um contêiner com gerações. O perfil chameleon seleciona 0.8 e aplica [proteção por tipo de arquivo](chameleon.md). A saída de uma pasta deve ficar fora da árvore de origem. |
| `holo pack-items SAÍDA.holo ITEM ITEM... [opções do pack]` | Empacota vários arquivos e pastas como entradas de primeiro nível de um arquivo de pasta. Os nomes dos itens devem ser diferentes. |
| `holo list ARQUIVO.holo [--long]` | Lista diretórios e arquivos pelo manifesto. Mostra tipo, tamanho em bytes e caminho, separados por tabulação. Com `--long`, acrescenta o resumo do contêiner, os bytes comprimidos e o BLAKE3 de cada arquivo. |
| `holo preview ARQUIVO.holo ENTRADA OFFSET TAMANHO` | Mostra uma prévia de texto a partir do deslocamento em bytes. O resultado termina no fim da entrada ou no limite solicitado, de até 65.536 bytes. |
| `holo search ARQUIVO.holo CONSULTA [--semantic]` | Busca texto exato ou ordena trechos por conceitos em um índice local. |
| `holo index ARQUIVO.holo SAÍDA.holo` | Escreve uma cópia com índice semântico interno protegido. |
| `holo unpack ARQUIVO.holo SAÍDA` | Restaura o conteúdo completo. Cria uma pasta para um contêiner de pasta ou um arquivo para um contêiner de arquivo único. |
| `holo unpack-dir ARQUIVO.holo NOVA_PASTA` | Extrai para uma pasta nova e preserva o nome original mesmo em arquivos de entrada única. |
| `holo unpack-consume ARQUIVO.holo [NOVA_PASTA] [--discard-snapshots]` | Extrai como `unpack-dir` e apaga o `.holo` aos poucos, à medida que o conteúdo chega ao disco. Precisa de espaço livre só para os arquivos extraídos. Interrompido, continua com o mesmo comando ou só com o `.holo`, e imprime a pasta registrada. [Extrair liberando espaço](#extrair-liberando-espaço) |
| `holo space ARQUIVO.holo NOVA_PASTA` | Informa, sem alterar nada, o espaço livre que cada tipo de extração precisa. [Extrair liberando espaço](#extrair-liberando-espaço) |
| `holo extract ARQUIVO.holo ENTRADA SAÍDA` | Extrai um arquivo pelo caminho exato mostrado por `list`, com `/` entre componentes. |
| `holo verify ARQUIVO.holo` | Verifica cabeçalho, grupos e arquivos. Imprime as contagens de símbolos e o estado final. |
| `holo heal ARQUIVO.holo SAÍDA.holo` | Reconstrói um contêiner em outro caminho e verifica todos os arquivos antes de publicar a cópia. |
| `holo salvage ARQUIVO.holo PASTA` | Exporta os arquivos completos com hash verificado e imprime as entradas omitidas. Sempre recebe uma pasta de saída. |
| `holo mount ARQUIVO.holo [UNIDADE_OU_PASTA] [--write]` | Monta via WinFsp no Windows ou FUSE no Linux. O macOS tem backend opcional em builds com macFUSE. `--write` habilita edição. [Montar como unidade](#montar-como-unidade) |
| `holo replace-entry ARQUIVO.holo ENTRADA ARQUIVO_NOVO` | Substitui o conteúdo de uma entrada existente. [Edição transacional](#substituir-uma-entrada-com-publicação-transacional) |
| `holo patch-entry ARQUIVO.holo ENTRADA OFFSET TRECHO` | Sobrescreve um intervalo de bytes de uma entrada existente. [Edição transacional](#substituir-uma-entrada-com-publicação-transacional) |

Os comandos de criação, extração e reparo exigem um destino novo e um diretório pai existente. Arquivos de origem e contêineres passados para reparo são preservados. O `pack` informa bytes originais, bytes únicos após deduplicação, bytes armazenados antes da proteção e tamanho final do contêiner. Use este último para comparar com outros arquivadores. A segunda linha informa os codecs escolhidos e os atalhos do roteador. Se houver um pacote externo, inclua seu tamanho quando o destinatário precisar recebê-lo.

## Inspecionar binários e recompilar rotinas

```powershell
holo reverse inspect .\jogo.nro --json
holo reverse hex .\jogo.nro --offset 0x80 --length 512
holo reverse strings .\jogos.holo --entry jogo.nro
holo reverse extract-region .\jogo.nro 0 .\text.bin
holo reverse disassemble .\jogo.nro --address 0x80
holo reverse decompile .\jogo.nro .\rotina.c --address 0x80
holo reverse recompile .\jogo.nro .\rotina.obj --address 0x80 --compiler clang
```

O exemplo usa um NRO de teste com a rotina no endereço `0x80`. Selecione o endereço real da função no seu binário. O índice de região começa em zero e segue a ordem de `inspect`. Use `--entry` com o caminho exato no `.holo`. Se houver um dicionário, informe seu cache com `--dict-dir`. Os destinos de extração, código C e objeto precisam ser novos. [Formatos e assinatura da rotina](REVERSE_ENGINE.md)

### Recompilar um programa compatível

```powershell
holo reverse program plan .\programa.elf --address 0x10000 --target-address 0x10100 --json
holo reverse program ir .\programa.elf --address 0x10000 --target-address 0x10100
holo reverse program source .\programa.elf .\programa.c --address 0x10000 --target-address 0x10100
holo reverse program llvm .\programa.elf .\programa.ll --address 0x10000 --target-address 0x10100 --compiler clang
holo reverse program build .\programa.elf .\programa.exe --address 0x10000 --target-address 0x10100 --compiler clang
```

Use o endereço de código do seu programa. Os valores acima são os endereços da amostra ELF da suíte. Repita `--target-address` para os destinos indiretos que seu código pode chamar e use `--map-elf` para carregar dados e BSS de um ELF estático. O executável aceita até dois argumentos inteiros de 64 bits. [Escopo e diagnóstico](recompiler/STATIC_RECOMPILATION.md)

### Recompilar Game Boy Advance offline

~~~powershell
holo reverse gba inspect .\cartucho.gba
holo reverse gba build .\cartucho.gba .\Jogo.exe --title "Meu jogo" --palette mint --progress
~~~

Gere um EXE Windows x64 com um motor GBA local e Clang. O menu do jogo usa o idioma do HOLO; `--language` escolhe outro, como `--language es`. Use `--entry` para selecionar uma ROM em `.holo`. `--progress` adiciona linhas tabuladas antes do JSON final, que informa blocos, instruções e o resultado da validação. [Preparar dependências e personalizar o menu](REVERSE_ENGINE.md#game-boy-advance)

### Recompilar Nintendo 64 offline

~~~powershell
holo reverse n64 inspect .\cartucho.v64
holo reverse n64 build .\cartucho.v64 .\Jogo.exe --title "Meu jogo" --palette mint --progress
holo reverse n64 static .\cartucho.v64 .\fontes --symbols .\cartucho.sym.toml
~~~

Use `--entry` com o caminho exato de um cartucho em `.holo`. Como no GBA, `--language` troca o idioma do menu do jogo. `build` usa o runtime Windows x64 e o núcleo locais, configuráveis por `--runtime` e `--core`. `static` aceita `--symbols` ou `--elf` e usa `N64Recomp.exe` ao lado do HOLO, no PATH ou no caminho indicado por `--recompiler`. Os destinos devem ser novos. O JSON da geração do EXE informa quadros, amostras estéreo e tamanho do estado verificado. [Preparação e uso](REVERSE_ENGINE.md#nintendo-64)

## Compactar e extrair

Com uma pasta `Documentos` que contém `projetos/notas.txt`:

```powershell
holo pack Documentos exemplo.holo
holo list exemplo.holo
holo preview exemplo.holo "projetos/notas.txt" 0 4096
holo extract exemplo.holo "projetos/notas.txt" notas.recuperadas.txt
holo unpack exemplo.holo Documentos.recuperados
```

O conteúdo da pasta aparece diretamente dentro de `Documentos.recuperados`. A listagem consulta metadados. Para verificar também o conteúdo, use `verify`.

A listagem detalhada atende o HOLO Studio e scripts:

```text
archive	format=0.5	source=folder	index=no	bytes=13230
dir	-	-	-	projetos
file	4096	1210	<BLAKE3 em hexadecimal>	projetos/notas.txt
```

A primeira linha descreve o contêiner com pares `chave=valor`: versão do formato, origem `folder` ou `file`, presença do índice semântico e tamanho em bytes. Uma linha `dictionary` aparece em seguida quando o arquivo depende de um `.hdict`. Nas entradas, o terceiro campo conta os bytes armazenados antes da proteção. Blocos repetidos contam uma vez, na primeira entrada que os usa, então a soma da coluna é o total comprimido do arquivo. O formato não guarda datas de modificação.

A prévia lê os chunks necessários e confere o hash de cada chunk decodificado. Imprime o texto em UTF-8, substitui sequências UTF-8 inválidas e escapa caracteres de controle, preservando tabulações e quebras de linha, inclusive CRLF. Use `verify` para conferir o hash do arquivo completo.

## Extrair liberando espaço

Extrair um `.holo` de 70 GB que vira 75 GB normalmente exige 75 GB livres, porque o arquivo compactado continua no disco até o fim. O `unpack-consume` corta o `.holo` pelo fim à medida que o conteúdo dessa parte já está gravado. O pico de uso fica perto do tamanho dos arquivos extraídos, não da soma dos dois.

```powershell
holo space Backup.holo Backup
holo unpack-consume Backup.holo Backup
```

O `space` imprime, separados por tabulação:

| Campo | Significado |
| --- | --- |
| `output` | Tamanho dos arquivos extraídos. |
| `archive` | Tamanho do `.holo`. |
| `keep` | Espaço livre de que a extração normal precisa. |
| `consume` | Espaço livre de que o `unpack-consume` precisa no pico, com margem para metadados. |
| `reserve` | Espaço que o `unpack-consume` deixa livre além do pico, para o sistema não ficar sem nenhum. |
| `free` | Espaço livre agora, ou `-` quando o sistema não informa. |
| `holes` | `yes` quando o volume grava arquivos esparsos, como NTFS, ReFS, APFS, ext4, XFS e btrfs. |
| `same-volume` | `yes` quando o `.holo` e a pasta nova ficam no mesmo volume. Em volumes diferentes, cortar o `.holo` não libera espaço no destino. |

Como o processo protege os dados:

- **Verificação antes de qualquer corte.** O `.holo` inteiro é verificado antes. Se houver dano, mesmo reparável, nada é alterado: o primeiro corte remove a proteção e os metadados do fim do arquivo. Nesse caso, extraia normalmente ou grave uma cópia reparada com `heal`.
- **Diário para continuar.** Antes do primeiro corte, o HOLO grava ao lado do `.holo` um diário `ARQUIVO.holo.unpacking` com a posição, o codec e o início do BLAKE3 de cada bloco. Se a extração parar por erro, falta de energia ou Ctrl+C, rode o mesmo comando: ela continua de onde parou.
- **Corte só depois de gravar.** O HOLO grava e sincroniza com o disco os arquivos feitos a partir de uma parte antes de cortar essa parte. Cada bloco é conferido pelo hash antes de ser gravado. Um bloco alterado depois do início interrompe a extração sem cortar mais nada.
- **Publicação no fim.** Os arquivos vão para uma pasta oculta ao lado do destino e só aparecem com o nome final quando tudo termina. Depois disso, o `.holo` e o diário são apagados.

Limites:

- Funciona com os formatos 0.7 e 0.8. Arquivos mais antigos devem ser extraídos normalmente.
- Um `.holo` com snapshots perde o histórico. O comando recusa esse caso, a menos que receba `--discard-snapshots`.
- Em FAT32 e exFAT, que não gravam arquivos esparsos, cada arquivo extraído ocupa o tamanho inteiro desde a primeira gravação. Assim, o pico inclui o maior arquivo em andamento.
- A verificação inicial lê o `.holo` inteiro, então a extração leva mais tempo que a normal. Num teste com 1 GB em SSD NVMe, foram 7 s, contra 2 s da extração normal, com pico de 100 MB a mais no disco em vez de cerca de 1 GB.
- Como o `.holo` deixa de existir, guarde uma cópia em outro lugar se precisar dele depois.

## Buscar texto

```powershell
holo search exemplo.holo "reunião de projeto"
```

O comando busca a sequência UTF-8 exata nos bytes das entradas, distinguindo caixa e acentos. Imprime o deslocamento em bytes a partir de zero e o caminho, separados por tabulação. Encontra ocorrências que cruzam blocos e inclui ocorrências sobrepostas. A busca lê e verifica os blocos em memória, sem criar arquivos nem imprimir o conteúdo encontrado.

O CLI aceita consultas de até 4.096 bytes e examina até 64 MiB de conteúdo lógico por chamada. Retorna até 100 ocorrências e avisa em stderr quando um limite torna a busca parcial. Consultas sem ocorrências produzem saída vazia.

## Buscar por conceitos

```powershell
holo index exemplo.holo exemplo.indexado.holo
holo search exemplo.indexado.holo "backup recovery" --semantic
```

A busca semântica mostra deslocamento, comprimento, pontuação e caminho, separados por tabulação. Use o deslocamento e o comprimento em `preview` para abrir um resultado. Quando o índice está indisponível ou não produz resultados, o comando avisa em stderr e retorna as colunas da busca exata. [Formatos, limites e modelo](format-v0.6.md)

## Diagnosticar danos

```powershell
holo verify arquivo-danificado.holo
holo heal arquivo-danificado.holo reparado.holo
holo verify reparado.holo
```

| Estado final de `verify` | Código | Significado |
| --- | ---: | --- |
| `Intact` | 0 | Símbolos esperados e conteúdo verificados. |
| `Recovered` | 0 | O conteúdo foi recuperado e verificado durante a leitura. `heal` grava uma cópia restaurada. |
| `Missing` | 1 | Há dados irrecuperáveis ou que falharam na verificação. |
| Erro de leitura ou abertura | 1 | Consulte a mensagem de erro. Um rodapé ou manifesto irrecuperável impede o mapeamento dos arquivos. |

Se o arquivo tiver o manifesto válido e o reparo completo falhar, tente resgatar as entradas íntegras:

```powershell
holo salvage arquivo-danificado.holo Arquivos.resgatados
```

O resgate pode devolver código 0 mesmo com arquivos omitidos. Confira a contagem final e as linhas que começam com `missing`. Para automações, trate a saída textual como experimental.

## Montar como unidade

No Windows, com o [WinFsp](https://winfsp.dev/rel/) instalado, o `holo mount` mostra um `.holo` como uma unidade, sem extrair nada:

```powershell
holo mount Fotos.holo
```

A unidade aparece em `H:`, ou na próxima letra livre, com o nome do arquivo como rótulo. Vídeos, documentos e bancos SQLite abrem direto dela. O HOLO lê só os blocos pedidos e confere cada um pelo hash antes de entregar os bytes. Para desmontar, pressione Enter ou Ctrl+C no terminal. A unidade também some quando o processo termina.

- **Modo padrão.** A unidade é somente leitura. Use `--write` para permitir alterações. [Editar pela unidade](#editar-pela-unidade)
- **Danos.** Um bloco danificado é reconstruído pela proteção durante a leitura. Se o dano passar do limite, a leitura desse trecho falha com erro de E/S, e os outros arquivos continuam acessíveis. A unidade nunca entrega bytes diferentes dos originais.
- **Nomes.** Maiúsculas e minúsculas são indiferentes ao abrir um arquivo, como no Windows. Se o arquivo tiver dois nomes que só diferem nisso, os dois aparecem na listagem.
- **Requisitos.** O WinFsp é gratuito, de código aberto, e é instalado uma vez com permissão de administrador. O HOLO não depende dele para compilar nem para os outros comandos no Windows.
- **Geração.** A unidade lê a cópia aberta no momento da montagem. Em sistemas de arquivos Windows que permitem substituir um arquivo aberto, a edição pela CLI publica a nova geração sem interromper esses leitores. Desmonte e monte novamente para ler a versão nova.

## Montar no Linux e no macOS

O backend FUSE apresenta os arquivos sem extração prévia. Ele lê os blocos sob demanda e usa o mesmo leitor que valida os hashes e tenta recuperar blocos danificados. O ponto de montagem precisa ser uma pasta existente e vazia.

```sh
mkdir holo-montado
holo mount Fotos.holo holo-montado
```

- **Linux.** Use a CLI com acesso a `/dev/fuse` e ao auxiliar `fusermount3` (ou `fusermount`) do sistema. O backend está incluído no build Linux.
- **macOS.** Instale o macFUSE e compile a CLI com `cargo build --release --locked --features macfuse`. O pacote macOS padrão continua sem essa opção enquanto a variante com macFUSE aguarda validação nativa. [macFUSE](https://github.com/macfuse/macfuse)
- **Sessão.** Pressione Ctrl+C no terminal para desmontar. Em execução automatizada, uma linha ou o EOF na entrada padrão também solicita a desmontagem. Diferentemente do Windows, os caminhos Unix preservam a distinção entre maiúsculas e minúsculas.

## Capturar e restaurar snapshots

Use `holo snapshot add projeto.holo Projeto` para guardar uma versão de uma pasta em um .holo 0.7 ou 0.8. `holo snapshot list projeto.holo` mostra os números e datas. `holo snapshot restore projeto.holo 1 Projeto-original` restaura a versão inicial. `holo snapshot verify projeto.holo 1` verifica a captura indicada. [Fluxo completo de snapshots](snapshots.md)

## Editar pela unidade

No Windows, use uma letra livre ou omita a letra para deixar o HOLO escolher.

```powershell
holo mount dados.holo H: --write
```

No Linux e no macOS com macFUSE, informe um diretório vazio.

```sh
mkdir holo-edicao
holo mount dados.holo holo-edicao --write
```

O modo gravável aceita contêineres 0.7 e 0.8 sem índice semântico. O primeiro salvamento de um 0.7 converte o contêiner para 0.8. Se o arquivo exigir um dicionário externo, passe `--dict-dir CACHE`. Uma sessão de escrita por contêiner pode ficar aberta enquanto outros processos leem a última geração publicada.

A unidade aceita criação e remoção de arquivos e pastas, escrita em offsets, aumento e truncamento e renomeação sobre um arquivo existente. Os leitores da mesma unidade veem as alterações pendentes imediatamente. Quem abre o `.holo` diretamente continua lendo a última geração publicada.

O HOLO publica o conjunto pendente em uma única geração quando o aplicativo chama `FlushFileBuffers` no Windows ou `fsync` no Unix, mesmo com outros arquivos abertos. O fechamento para leitura deixa o lote pendente. A publicação automática por fechamento ocorre ao encerrar a última abertura gravável. Renomeações e remoções também confirmam o conjunto durante a operação. Na desmontagem ordenada, o HOLO confirma o que ainda estiver pendente.

O SQLite foi validado no WinFsp com `journal_mode=DELETE` e `synchronous=EXTRA`, incluindo uma transação com dois bancos ligados por `ATTACH`. O teste cobre bloqueio entre processos, rollback e recuperação a partir do journal publicado no `.holo` após o encerramento abrupto do processo SQLite. Cada sincronização solicitada pelo SQLite é respeitada, de modo que um journal possa permanecer disponível enquanto a transação está em curso. [Commit atômico no SQLite](https://www.sqlite.org/atomiccommit.html)

O WinFsp pode descartar o erro retornado por uma remoção durante o fechamento. Se a remoção ficar sem publicar, o HOLO preserva a entrada na versão confirmada, registra a falha e a informa na próxima sincronização explícita ou desmontagem ordenada. Uma nova remoção bem-sucedida da mesma entrada limpa o erro. [Implementação do fechamento no WinFsp](https://github.com/winfsp/winfsp/blob/master/src/dll/fuse/fuse_intf.c#L1244-L1291)

As alterações ficam em blocos temporários até a confirmação. O HOLO acrescenta ao contêiner os blocos efetivamente alterados, a proteção RaptorQ desses grupos e duas cópias da atualização do manifesto. Depois da publicação, os arquivos ativos passam a usar a geração recém-gravada como base e liberam os blocos temporários já confirmados. O horário de modificação e, no Unix, as permissões ajustadas na unidade valem durante a sessão. [Formato 0.8](format-v0.8.md)

Os testes nativos da unidade cobrem o modo somente leitura e o salvamento gravável, incluindo verificação do contêiner após o fechamento. O teste somente leitura no Linux também cobre um offset acima de 4 GiB e compara o hash do contêiner antes e depois da montagem.


## Substituir uma entrada com publicação transacional

```powershell
holo replace-entry dados.holo "docs/relatorio.txt" .\relatorio-novo.txt
```

O comando aceita uma entrada existente em um contêiner 0.7 ou 0.8 sem índice semântico. Em 0.7, verifica uma cópia temporária antes de substituir o original com uma renomeação atômica. Em 0.8, acrescenta uma geração. Com `--dict-dir`, pode ler os dicionários exigidos pelas entradas preservadas. Um auxiliar `.write.lock` ao lado do contêiner coordena edições simultâneas.

Para sobrescrever somente um intervalo, indique o deslocamento em bytes a partir de zero e passe o arquivo com os novos bytes.

```powershell
holo patch-entry dados.holo "docs/relatorio.txt" 4096 .\trecho.bin
```

O intervalo precisa caber no tamanho atual da entrada. O HOLO recodifica os blocos atingidos e reaproveita os demais payloads comprimidos compatíveis, incluindo os usados por outras entradas.


No formato 0.7, a edição pela CLI publica uma nova cópia física. No 0.8, a edição mantém os grupos existentes no lugar e protege somente os grupos novos.

| Parte | Entrega atual e próximo critério de aceite |
| --- | --- |
| Operações do sistema de arquivos | O modo gravável da CLI conecta WinFsp e FUSE à criação, escrita posicionada, truncamento, renomeação e confirmação da gravação. O teste nativo WinFsp exercita a substituição de arquivo temporário e a remontagem. |
| Alterações agrupadas | Arquivos abertos compartilham as alterações pendentes. A unidade publica o lote nas barreiras de gravação e reutiliza a geração publicada como base. O teste WinFsp inclui um commit SQLite em dois bancos. |
| Publicação e proteção | A unidade acrescenta os dados alterados e seus símbolos RaptorQ. A geração anterior permanece disponível até o novo registro de publicação. [Formato 0.8](format-v0.8.md) |
| Recuperação e medições | Os testes incluem encerramento durante a publicação, falta de espaço no WinFsp, nova tentativa, escrita concorrente e remontagem com SQLite e Git. [Medição de um contêiner de 54,65 GB](format-v0.8.md#medição-no-winfsp) |


## Compactação estruturada

O perfil padrão do `pack` avalia o codec colunar em blocos elegíveis de JSONL, NDJSON, logs e SQL. Use `--no-structured` para pular a análise estrutural. A opção `--structured` seleciona explicitamente o perfil padrão. O resumo indica os blocos selecionados. O leitor escolhe o decoder automaticamente. Arquivos que contêm o codec colunar original exigem HOLO 0.5.1 ou posterior. Blocos com múltiplos esquemas ou linhas literais intercaladas pela nova transformação exigem 0.5.2 ou posterior. [Formato e medições](structured-compression.md)

## Dicionários .hdict

Por padrão, `pack` produz um arquivo autocontido. Para experimentar um dicionário bruto ou treinado do Zstd, empacote seus bytes em um `.hdict` com a licença, a procedência e um domínio de conteúdo. O comando abaixo usa os domínios `general`, `text`, `code`, `log`, `tabular` ou `binary`.

```powershell
holo dict create corpus.dict corpus.hdict log CC0-1.0 "corpus de exemplo"
holo dict inspect corpus.hdict
holo pack Documentos exemplo.holo --dict corpus.hdict
holo dict import corpus.hdict Cache
holo list exemplo.holo --dict-dir Cache
holo verify exemplo.holo --dict-dir Cache
holo unpack exemplo.holo Documentos.recuperados --dict-dir Cache
```

A opção `--dict` habilita a tentativa. O `.holo` só recebe a dependência se o dicionário trouxer ganho suficiente. Se o resumo mostrar `Required dictionary`, compartilhe também o `.hdict`. A importação grava no cache com o nome derivado do BLAKE3. O `list` mostra a dependência mesmo se ela estiver ausente, e o `verify` indica os arquivos que dependem dela. A opção `--dict-dir CACHE` pode ser usada no final de `list`, `preview`, `search`, `index`, `verify`, `heal`, `salvage`, `unpack`, `unpack-dir` ou `extract`. [Especificação do pacote](format-v0.4.md#pacote-hdict-v1)

## Acompanhar o progresso

Com a variável `HOLO_PROGRESS` definida, as extrações escrevem no stderr o progresso enquanto trabalham, no máximo a cada 100 ms e só quando algo mudou. Isso vale para `unpack`, `unpack-dir`, `extract`, `salvage`, `snapshot restore` e `compat extract`. Cada linha tem cinco campos separados por tabulação: `progress`, bytes concluídos, bytes esperados, arquivos concluídos e arquivos esperados. Um total zero significa desconhecido.

```powershell
$env:HOLO_PROGRESS = '1'
holo unpack-dir exemplo.holo Documentos.restaurados
Remove-Item Env:HOLO_PROGRESS
```

Nos arquivos `.holo`, os bytes são o conteúdo restaurado, e cada arquivo só conta depois de gravado e sincronizado com o disco. Nos formatos externos, os bytes são os lidos do arquivo compactado, e o total de arquivos fica zero, porque o leitor só conhece as entradas ao chegar nelas. Quando a extração termina, a última linha tem os bytes concluídos iguais ao total. Sem a variável, a CLI não escreve essas linhas. O HOLO Studio usa esse progresso na barra de extração.

## Idioma das mensagens

A CLI fala os oito idiomas do HOLO: inglês, chinês simplificado, hindi, espanhol, árabe, francês, bengali e português. A escolha segue esta ordem:

1. A variável `HOLO_LANG`, que vale só para a execução.
2. O idioma salvo com `holo language set`, o mesmo arquivo usado pelo HOLO Studio e pelo menu do Explorador.
3. Os idiomas do sistema: no Windows, os idiomas de exibição do usuário; no Linux e no macOS, `LC_ALL`, `LC_MESSAGES`, `LANG` e `LANGUAGE`.
4. O português, quando nenhum desses idiomas é suportado.

```powershell
holo language
holo language set es
holo language auto
$env:HOLO_LANG = 'fr'; holo --help; Remove-Item Env:HOLO_LANG
```

O texto de origem é o inglês. As mensagens só são traduzidas quando a saída vai para um terminal ou quando `HOLO_LANG` está definida, então pipes, logs, scripts e o HOLO Studio continuam lendo o inglês. Linhas com campos separados por tabulação, como as de `list`, `verify`, `progress` e `language list`, nunca mudam. Mensagens técnicas sem tradução, como as do Reverse Engine, aparecem em inglês. Erros do sistema operacional, como arquivo não encontrado, vêm no idioma do próprio sistema.

`holo language list` imprime, por linha, a etiqueta, o nome do idioma, `reviewed` ou `pending-review` e `active` no idioma em uso. As traduções ficam em `src/lang/*.json`, com as regras em [Idiomas](i18n.md).

## Medir fases

Com a variável `HOLO_PROFILE` definida, qualquer comando escreve no stderr o tempo acumulado de cada fase do motor, depois da saída normal. Cada linha tem quatro campos separados por tabulação: `profile`, a fase, o número de chamadas e os nanossegundos. A última linha, `total`, cobre o comando inteiro, sem o tempo de iniciar o processo. Uma fase nunca contém outra. Na thread principal, a diferença entre `total` e a soma das fases é o custo fora dos pontos medidos, como fechar arquivos.

```powershell
$env:HOLO_PROFILE = '1'
holo unpack-dir exemplo.holo Documentos.restaurados
Remove-Item Env:HOLO_PROFILE
```

| Fase | O que mede |
| --- | --- |
| `scan`, `source-read`, `chunking` | Listagem e metadados da origem, leitura dos arquivos e cortes do FastCDC sem a leitura. |
| `chunk-hash`, `encode`, `protect` | Hashes e deduplicação, roteamento e compressão, RaptorQ e montagem das cápsulas. |
| `archive-write`, `manifest` | Escrita do `.holo`, validação e serialização do manifesto. |
| `open`, `archive-read`, `capsule-check` | Abertura do arquivo, leitura saudável dos símbolos fonte e conferência das cápsulas e do payload. |
| `recover`, `decode`, `content-check` | Reconstrução de grupos danificados, descompressão e hashes do conteúdo restaurado. |
| `output-create`, `output-write`, `sync`, `publish` | Criação, escrita e gravação em disco das saídas e a renomeação atômica final. |
| `output-wait` | Espera da thread principal pelas threads de saída, com a fila cheia ou nas últimas sincronizações. |

Na extração de pastas, as threads de saída executam `output-create`, `output-write` e `sync` em paralelo. A soma dessas fases pode passar do `total`. O `output-wait` mostra quanto essa gravação atrasou a thread principal. Sem a variável, a CLI não escreve essas linhas e cada ponto medido custa uma leitura atômica. A [bancada contra o RAR](desempenho-contra-rar.md) usa esses tempos para atribuir o custo de cada fase.

## Proteção e formato

| Opção | Efeito |
| --- | --- |
| `--protection normal` | Padrão. Cerca de 10% a mais para reparar danos. |
| `--protection high` | Cerca de 33% a mais, como na 1.0. Repara danos maiores. |
| `--protection none` | Menor tamanho. `verify` detecta danos, mas eles não são reparáveis. |
| `--format 0.5` | Grava o formato da 1.0, legível por todas as versões 1.x, com a proteção fixa de cerca de 33%. Não aceita `--protection`. |

Dados já comprimidos, como vídeo, fotos e pacotes ZIP, quase não diminuem: o `.holo` fica com o tamanho original mais a proteção. O `list --long` mostra a proteção de cada arquivo. [Formato 0.7](format-v0.7.md)

## Compatibilidade e limites

| Formato | Escrita por `pack` | Leitura |
| --- | --- | --- |
| v0.7 | Sim, o padrão. `index` de um 0.7 grava 0.7. | Todos os comandos de leitura e recuperação, a partir da 1.1. |
| v0.6 | Via `holo index` de um 0.5 | Todos os comandos de leitura e recuperação. |
| v0.5 | Com `--format 0.5` | Todos os comandos de leitura e recuperação. |
| v0.4 | — | Todos os comandos de leitura e recuperação. |
| v0.3 | — | Todos os comandos de leitura e recuperação. |
| v0.2 | — | Todos os comandos de leitura e recuperação. O reparo mantém o formato de origem. |
| v0.1 | — | `unpack` para arquivos únicos experimentais. |

O formato atual preserva nomes portáveis, diretórios vazios e bytes de arquivos comuns. Os limites de nomes, tamanho do manifesto, tipos de entrada e ressincronização estão em [v0.2](format-v0.2.md), [v0.3](format-v0.3.md) [v0.4](format-v0.4.md) e [v0.5](format-v0.5.md).

## Arquivos externos

Use holo compat list, holo compat test e holo compat extract para pacotes externos. A CLI também oferece holo compat export e holo compat export-split para ZIP e 7z. A [documentação de compatibilidade](compatibilidade.md) reúne os comandos completos, os decodificadores disponíveis e a cobertura validada.
