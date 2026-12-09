# HOLO Studio

O HOLO Studio é o aplicativo do HOLO para Windows x64. Ele compacta arquivos e pastas, navega pelo conteúdo de um `.holo` como se fosse uma pasta, mostra prévias de texto, busca no conteúdo e extrai o arquivo inteiro ou só a seleção. **Verificar**, **Reparar** e **Resgatar** cuidam de arquivos danificados. Tudo funciona sem conexão; a internet só é usada para procurar atualizações e capas de jogos, e as duas podem ser desligadas.

![HOLO Studio no tema claro, com a pasta documentos aberta e a prévia de um relatório](images/studio-claro.png)

## A janela

- **Barra de ferramentas.** Compactar, Extrair para, Verificar, Reparar, Resgatar, Ver e Montar ficam à esquerda. Indexar e Dicionários ficam depois do divisor. O botão de lua ou sol alterna entre os temas claro e escuro.
- **Barra de caminho.** Mostra o arquivo aberto e a pasta atual. Clique em um nível para voltar a ele. A seta sobe um nível. A caixa à direita busca texto exato ou, com **Semântica** ligada, conceitos no índice do arquivo.
- **Lista.** Tem as colunas Nome, Tamanho, Comprimido, Tipo e Modificado. Clique em um título para ordenar. Pastas mostram o total do que contêm. **Comprimido** conta os bytes guardados antes da proteção. Um bloco repetido conta só na primeira entrada que o usa, então uma cópia aparece com 0 bytes. O formato atual não guarda datas de modificação, por isso a coluna **Modificado** mostra "—".
- **Árvore de pastas e painel de detalhes.** Ligue e desligue os dois em **Exibir**. O painel mostra tamanho, taxa, BLAKE3 e até 16 KB de prévia do arquivo selecionado. Sem seleção, mostra o resumo do `.holo` e o resultado da última verificação.
- **Barra de status.** Mostra mensagens, a seleção e os totais da pasta. Durante uma operação, mostra o progresso e **Cancelar**.

![Busca por conceitos no tema escuro, com a prévia do resultado](images/studio-escuro.png)

### Temas, escala e atalhos

**Exibir > Tema** oferece "Igual ao sistema", o padrão, além de claro e escuro. No modo do sistema, o Studio acompanha a troca de tema do Windows e usa as cores de alto contraste quando elas estão ativas. No Windows 11, a barra de título acompanha o tema. **Exibir > Escala** amplia a janela inteira para 125% ou 150%. As preferências ficam em `%LOCALAPPDATA%\HOLO Studio\studio.ini`.

| Atalho | Ação |
| --- | --- |
| Ctrl+O | Abrir um `.holo` ou extrair um arquivo externo |
| Ctrl+N | Compactar |
| Ctrl+E | Extrair para |
| Ctrl+T | Verificar |
| Ctrl+R | Reparar em uma cópia |
| Ctrl+F | Buscar no conteúdo |
| Ctrl+M | Montar como unidade ou desmontar |
| Enter ou clique duplo | Abrir a pasta ou ver a prévia do arquivo |
| Backspace ou Alt+Seta para cima | Subir um nível |
| F5 | Atualizar |
| Esc | Cancelar a operação ou sair dos resultados da busca |
| Ctrl+W | Fechar o arquivo |

## Compactar e extrair

- **Compactar.** Use o botão, Ctrl+N ou arraste um arquivo ou uma pasta para a janela. O diálogo pede a origem e o destino, sugere o nome `relatorio.holo` ao lado da origem e oferece dois perfis. O automático avalia transformações em registros, como JSONL, logs e SQL. O rápido pula essa análise. Os dois usam a proteção RaptorQ padrão. O diálogo também escolhe a proteção contra danos: normal, a recomendada, com cerca de 10% a mais; alta, com cerca de 33%; ou nenhuma. O perfil **Camaleão** varia a proteção conforme o tipo de arquivo e grava formato 0.8. A opção de formato 0.5 grava arquivos que o HOLO 1.0 abre. [Modo Camaleão](chameleon.md) Quando a origem já vem comprimida, como vídeo, fotos ou ZIP, o diálogo avisa que o `.holo` terá quase o tamanho original. Um dicionário `.hdict` importado pode ser escolhido no mesmo diálogo. Ao terminar, o Studio abre o novo arquivo e mostra o tamanho original e o final.
- **Extrair para.** O diálogo sugere uma pasta com o nome do arquivo, ao lado do `.holo`, e extrai tudo ou só a seleção. Se a pasta já existir, os itens entram nela. Um nome já usado nunca é substituído: o Studio oferece manter os dois, com um nome numerado, ou cancelar. Cada arquivo é conferido pelo BLAKE3 antes de ser gravado. Se a operação falhar ou for cancelada, nada parcial fica no destino. Quando a extração demora, um cartão sobre a lista acompanha o trabalho até o fim, com a porcentagem, o tamanho já restaurado, os arquivos, a velocidade e o tempo restante, e mantém o 100% na tela por um instante antes de sumir. Esc ou **Cancelar** interrompem a extração.
- **Ver.** Mostra a prévia do arquivo selecionado no painel de detalhes: texto, fotos ou vídeo e áudio, que tocam no painel. Outros binários mostram um aviso. Um resultado de busca abre a prévia na posição encontrada. Na busca exata, o trecho aparece destacado.
- **Menu de contexto da lista.** Abre a pasta, extrai a seleção e copia caminhos ou o BLAKE3.

## Extrair liberando espaço

Quem tem 100 GB livres não consegue extrair, do jeito comum, um `.holo` de 70 GB que vira 75 GB: o arquivo compactado e os extraídos teriam de existir juntos. **Extrair liberando espaço**, em **Comandos** no Studio ou em **HOLO** no menu do Explorador, apaga o `.holo` aos poucos, pelo fim, à medida que os arquivos daquela parte já estão gravados. O disco precisa de espaço só para os arquivos extraídos e uma pequena folga.

- **Sugestão automática.** Ao extrair um `.holo` inteiro para uma pasta nova, o HOLO confere o espaço antes. Se manter o `.holo` não couber e a extração que libera espaço couber, ele oferece essa opção. Se nenhuma couber, ele avisa antes de alterar qualquer coisa. O HOLO sempre deixa 256 MB livres para o sistema.
- **Confirmação.** Como o `.holo` deixa de existir, o HOLO sempre pergunta antes e mostra quanto espaço cada tipo de extração precisa. Se você precisar do `.holo` depois, guarde uma cópia em outro lugar antes.
- **Segurança.** O `.holo` é verificado inteiro antes do primeiro corte; se tiver dano, nada é alterado. Cada parte só é apagada depois que os arquivos feitos a partir dela estão gravados no disco. Os arquivos aparecem na pasta final só quando tudo termina.
- **Interrupções.** Se a extração for cancelada, o computador desligar ou o espaço acabar, os arquivos já extraídos ficam guardados. Escolha **Extrair liberando espaço** de novo, ou abra o `.holo`: o HOLO continua de onde parou.
- **Limites.** Vale para `.holo` nos formatos 0.7 e 0.8, sem snapshots. Leva mais tempo que a extração comum, porque verifica o arquivo inteiro antes. [Detalhes na CLI](cli.md#extrair-liberando-espaço)

## Montar como unidade

**Montar** mostra o `.holo` aberto como uma unidade do Windows, como `H:`, e abre essa unidade no Explorador. Os arquivos ficam disponíveis sem extrair nada. Um vídeo toca, um documento abre e um banco SQLite responde consultas direto do `.holo`, e o HOLO lê só os blocos que cada programa pede. O botão vira **Desmontar** enquanto a unidade existe. Fechar o arquivo, abrir outro ou fechar o Studio também desmonta.

- **Somente leitura.** Criar, alterar, renomear ou apagar itens na unidade é recusado com "acesso negado". A montagem iniciada pelo Studio preserva o arquivo. A CLI oferece o modo gravável.
- **Danos.** A proteção corrige blocos danificados durante a leitura. Se o dano passar do limite, só a leitura do trecho afetado falha, com erro de E/S. A unidade nunca entrega bytes diferentes dos originais.
- **WinFsp.** A montagem usa o [WinFsp](https://winfsp.dev/rel/), gratuito e de código aberto. Ele é instalado uma vez e pede permissão de administrador. Sem ele, o Studio explica como instalar e o resto do HOLO funciona normalmente.

No Explorador, o comando **Montar como unidade** faz o mesmo sem abrir o Studio. Uma janela pequena mostra a letra, abre a unidade de novo e desmonta. Fechar a janela também desmonta.

## Análise avançada de jogos e binários

Use **Ferramentas → Analisar arquivo ou jogo…** para abrir um arquivo do disco. **Analisar pasta de PS3…** abre o `EBOOT.BIN` pelo layout da pasta. Para uma entrada em `.holo`, use **Análise avançada…** no menu de contexto da lista. O botão **Analisar** na barra usa a entrada selecionada ou abre o seletor de arquivos.

A janela mostra as regiões reconhecidas, uma prévia hexadecimal e strings ASCII por página. Selecione uma região para ver seus bytes ou exportá-la. A aba **Código** aceita o endereço de uma rotina compatível, exibe assembly e C e pode gerar um objeto usando Clang ou MSVC local. [Matriz de formatos e exemplos](REVERSE_ENGINE.md)

Na aba **Programa**, escolha o endereço inicial e os destinos indiretos quando necessários. **Analisar fluxo** mostra blocos e chamadas e **Ver IR** mostra as instruções com seus endereços. O Studio pode salvar C, LLVM IR ou um executável para o Windows. Para um ELF estático elegível, use **Mapear dados ELF** para carregar dados globais e regiões zeradas. A exportação LLVM usa Clang. [Como recompilar um programa](recompiler/STATIC_RECOMPILATION.md)

## Assistente de recompilação

Abra **Ferramentas → Recompilar jogo…** ou use **Recompilar** na barra. A seleção atual de um `.holo` também oferece **Recompilar programa…** no menu de contexto.

1. **Selecionar origem.** Use a detecção automática ou escolha um dos consoles. Abra ou solte um arquivo ou pacote `.holo`. Ao selecionar **PlayStation 3**, o botão **Pasta do jogo PS3…** abre a pasta que contém `PS3_GAME`. Quando abrir um pacote pelo assistente, filtre pelo nome ou caminho e selecione o executável na lista de entradas.
2. **Analisar programa.** Confira formato e arquitetura, revise o endereço inicial e informe destinos indiretos conhecidos quando necessários. A análise mostra as instruções, os blocos e as chamadas encontradas. **Ver HOLO IR** abre a representação intermediária.
3. **Exportar.** Escolha C, LLVM IR ou um executável para Windows x64. Para LLVM IR, selecione o Clang. Para o executável, use Clang ou MSVC configurado. **Mostrar no Explorer** localiza o arquivo gerado.

Os cartões de **Selecionar origem** usam as capas dos consoles. Ao lado do arquivo escolhido, uma prévia mostra a capa do jogo quando o Studio encontra uma pelo identificador. A busca em segundo plano atende cartuchos de GBA e Nintendo 64, imagens de disco de GameCube e Wii e pastas de PS3 com `PARAM.SFO`. Enquanto a capa do jogo estiver indisponível, a prévia usa a do console. As capas encontradas ficam no cache local e podem aparecer offline. Desmarque **Buscar capas de jogos pela internet** para usar apenas as imagens locais. O arquivo e o caminho da ROM ficam no computador. [GameDB GBA](https://github.com/niemasd/GameDB-GBA) · [GameDB Nintendo 64](https://github.com/niemasd/GameDB-N64) · [Libretro](https://github.com/libretro-thumbnails/libretro-thumbnails) · [GameTDB](https://www.gametdb.com/)

Para **Game Boy Advance**, selecione a ROM, confira o cartucho e avance para **Personalizar menu**. O Studio mostra a prévia do EXE enquanto você ajusta o título, o subtítulo, a paleta e o botão principal. Importe uma imagem PNG/JPEG para a capa e o ícone ou use um quadro automático do jogo. Configure o motor GBA e o Clang em **Ferramentas locais**, depois escolha **Gerar executável…**. As configurações do EXE permitem remapear os controles, ajustar o avanço rápido e consultar os atalhos dos 12 slots de save state. [Preparação e recompilação offline](REVERSE_ENGINE.md#game-boy-advance)

Para **Nintendo 64**, abra um cartucho `.z64`, `.v64`, `.n64` ou `.rom`. **Personalizar menu** oferece as mesmas opções de capa, ícone e paleta, com prévia 4:3. **Gerar executável…** prepara um jogo Windows x64 com recompilação dinâmica, mapeamento de teclado e gamepad, FPS, VSync, proporção 4:3 ou 16:9, avanço rápido e 12 slots. Na análise, use **Gerar fontes com N64Recomp…** quando tiver o ELF ou a tabela de símbolos do cartucho. [Ferramentas e atalhos do Nintendo 64](REVERSE_ENGINE.md#nintendo-64)

A conversão de CPU usa o runtime de CPU e memória do HOLO para entradas compatíveis de Switch e PS3 PPU. O assistente identifica Xbox 360 XEX. GameCube e Wii seguem no roteiro. [Plataformas e prioridades](recompiler/ROADMAP.md#prioridade-por-plataforma) · [Limites e comandos](recompiler/STATIC_RECOMPILATION.md)

## Histórico de snapshots

Abra o .holo do projeto e solte a pasta atualizada sobre a janela. Escolha **Adicionar Snapshot** para gravar uma captura no mesmo arquivo. **Ferramentas → Histórico de snapshots** lista as datas e oferece restauração para uma pasta nova. Com a associação do HOLO e os comandos do Explorer instalados, você também pode soltar uma pasta no ícone do .holo no Explorer x64. O menu de contexto oferece **Adicionar snapshot…**. [Capturar e restaurar snapshots](snapshots.md)

## Verificar, reparar e resgatar

- **Verificar** testa o cabeçalho, os grupos de proteção e cada arquivo. O selo no painel indica se o arquivo está íntegro, se a proteção corrigiu danos ou se faltam dados. O relatório completo aparece logo abaixo.
- **Reparar** grava uma cópia nova e verificada. O arquivo original não é alterado.
- **Resgatar** exporta para uma pasta nova os arquivos completos de um `.holo` danificado e lista as entradas que ficaram de fora.
- **Indexar** grava uma cópia com índice para a busca semântica offline, em português e inglês.
- **Dicionários** inspeciona e importa pacotes `.hdict` para o cache do usuário. Quem extrai um arquivo que depende de um dicionário precisa do mesmo pacote.

![Selo de verificação de um arquivo danificado e recuperável](images/studio-verificacao.png)

## Atualizações

O Studio procura uma versão nova na [página de versões do projeto no GitHub](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases) ao abrir, no máximo uma vez por dia. Quando há uma, ele pergunta uma única vez e mostra as novidades. Depois disso, o botão **Atualizar para…** fica na barra de status até você atualizar.

- **Atualizar agora** baixa o `HOLO-Studio-Setup.exe` da versão e confere o arquivo pelo SHA-256 publicado junto com ele e pela versão gravada no executável. Se algo não bater, nada é instalado. O Studio então fecha, e o instalador conclui a atualização, mantendo os arquivos, as preferências e as opções do Explorador. No fim, ele oferece abrir o Studio de novo.
- **Ajuda > Procurar atualizações…** faz a consulta na hora. **Ajuda > Procurar atualizações ao abrir** liga e desliga a consulta automática.
- A consulta envia ao GitHub apenas o pedido da última versão, com o nome e a versão do Studio. O Studio só aceita endereços HTTPS do GitHub e dos servidores de arquivos dele.
- Uma cópia que não foi instalada pelo instalador, como a do ZIP offline ou um build local, não se atualiza sozinha: o Studio abre a página da versão para o download.

**Ajuda > Sobre o HOLO Studio** mostra a versão, os créditos, a licença e o link do projeto no GitHub. A tela inicial também traz os créditos e o link **Código no GitHub**.

![Aviso de uma versão nova do HOLO Studio, com as novidades e os botões Atualizar agora, Ver novidades e Depois](images/studio-atualizacao.png)

## Instalar

Baixe o `HOLO-Studio-Setup.exe` da página da versão e abra o arquivo. O assistente mostra a pasta de instalação, a licença e duas opções, marcadas por padrão: abrir arquivos `.holo` com o Studio e adicionar os comandos do Explorador descritos abaixo. A instalação é por usuário, não pede permissão de administrador, inclui o motor Rust e aparece na lista de aplicativos do Windows com a versão instalada. Para atualizar, abra o instalador de uma versão nova. Requer Windows x64 com .NET Framework 4.8, que acompanha o Windows 10 e o 11.

O instalador não tem assinatura digital. Confira o SHA-256 publicado ao lado do arquivo antes de executar.

A partir da 1.3.0, o instalador e o ZIP oficial incluem o motor de GBA, o runtime e o núcleo de Nintendo 64 e o N64Recomp. A exportação de GBA também usa um Clang para Windows x64, que pode ser selecionado em **Ferramentas locais**. Os saves e as preferências de jogo ficam em `%LOCALAPPDATA%\HOLO\GBA` e `%LOCALAPPDATA%\HOLO\N64`. [Guia de recompilação](REVERSE_ENGINE.md#game-boy-advance)

Para desinstalar, use a lista de aplicativos do Windows. A desinstalação remove o Studio, os comandos, a associação e o atalho, e preserva o cache de dicionários, as preferências e os arquivos do usuário.

Para automações, `HOLO-Studio-Setup.exe --quiet` instala sem janelas, e `--no-associate` ou `--no-explorer-menu` deixam de fora a associação ou os comandos. `--uninstall --quiet` desinstala. O código de saída é 0 em caso de sucesso, e os erros ficam em `%TEMP%\HOLO-Studio-Setup.log`.

Uma versão para a Microsoft Store pode ser gerada como pacote MSIX. Nela, as atualizações vêm da Store. [Pacote da Store](microsoft-store.md)

O ZIP offline continua disponível. Extraia o arquivo e execute, numa sessão de PowerShell na pasta extraída, `.\setup.ps1 -Associate -ExplorerMenu`. Os parâmetros equivalem às opções do assistente, e `setup.ps1 -Uninstall`, na pasta de instalação, desinstala.

## Usar pelo Explorador de Arquivos

Todos os comandos ficam em uma única entrada, o submenu **HOLO**. O conteúdo muda conforme o item clicado: arquivos comuns e pastas mostram só os comandos de compactar; `.holo` e arquivos RAR, ZIP, 7Z e TAR.GZ mostram também abrir e extrair.

| Comando | Aparece em | Resultado |
| --- | --- | --- |
| **HOLO → Abrir no HOLO Studio** | Arquivos `.holo`, RAR, ZIP, 7Z e TAR.GZ | Abre o arquivo no Studio para navegar, ver a prévia e extrair só uma parte. |
| **HOLO → Adicionar para o arquivo…** | Arquivos e pastas, um ou vários, incluindo RAR, ZIP, 7Z e TAR.GZ | Abre a janela de compactação com a seleção pronta. É possível escolher o destino, o perfil, a proteção e o dicionário. |
| **HOLO → Adicionar para .holo** | Arquivos e pastas, um ou vários, incluindo RAR, ZIP, 7Z e TAR.GZ | Um item vira `relatorio.holo` ao lado dele, sem a extensão original no nome. Vários itens selecionados viram um único arquivo com o nome da pasta, como `Fotos.holo` dentro de `Fotos`. Se o nome já existir, cria `relatorio (2).holo`. |
| **HOLO → Extrair aqui** | Arquivos `.holo` | Um `.holo` feito de uma pasta volta como uma pasta com o nome do arquivo. Um `.holo` de um único arquivo coloca esse arquivo ao lado dele. |
| **HOLO → Extrair aqui** | RAR, ZIP, 7Z e TAR.GZ | Um arquivo com um único item coloca esse item ao lado dele. Com vários itens, cria uma pasta com o nome do arquivo. |
| **HOLO → Extrair para nova pasta** | Arquivos `.holo` | Sempre cria uma pasta nova com o nome do arquivo, como `Projeto` ou `Projeto (2)`. |
| **HOLO → Extrair liberando espaço…** | Arquivos `.holo` | Extrai para uma pasta nova e apaga o `.holo` aos poucos, para caber em discos sem espaço para os dois. Pede confirmação. [Extrair liberando espaço](#extrair-liberando-espaço) |
| **HOLO → Extrair para nova pasta** | RAR, ZIP, 7Z e TAR.GZ | Cria uma pasta nova com o nome do arquivo. Uma raiz com esse mesmo nome é promovida para evitar níveis repetidos. |
| **HOLO → Montar como unidade** | Arquivos `.holo` | Mostra o arquivo como uma unidade somente leitura, como `H:`, enquanto a janela do HOLO estiver aberta. Requer o WinFsp. [Montar como unidade](#montar-como-unidade) |
| **HOLO → Adicionar snapshot…** | Um arquivo `.holo` | Acrescenta ao `.holo` uma nova versão de uma pasta. [Snapshots incrementais](snapshots.md) |

- Os comandos nunca substituem arquivos. Quando **Extrair aqui** encontra um nome já usado, uma janela do HOLO pergunta se deve manter os dois, com um nome numerado, ou cancelar.
- Uma janela pequena de progresso só aparece quando a operação demora. Na extração, ela mostra a porcentagem, o tamanho já restaurado, os arquivos, a velocidade e o tempo restante, e fica em 100% por um instante antes de fechar. Nos arquivos RAR, ZIP, 7Z e TAR.GZ, o tamanho é o lido do arquivo compactado. **Cancelar** interrompe o trabalho sem deixar saída parcial.
- A barra rola listras, passa um brilho e acende a ponta enquanto avança. Com a opção do Windows de mostrar animações desligada, ela fica parada. No alto contraste, vira um preenchimento simples.

![Janela do HOLO extraindo pelo Explorador, com 62% concluídos, tamanho, arquivos, velocidade e tempo restante](images/explorer-progresso.png) Um erro mostra a mensagem e oferece abrir o arquivo no Studio para verificar ou reparar.
- Os comandos usam o ícone do HOLO e, exceto **Abrir no HOLO Studio** e **Adicionar snapshot…**, aparecem também com vários itens selecionados. Extrair vários arquivos de uma vez extrai cada um. Ao atualizar, o instalador remove os comandos soltos das versões anteriores, como **Extrair aqui com HOLO**. O menu clássico do Windows tem rótulos fixos, então o comando não mostra o nome da pasta de destino.

### Prova de leitura de 50 GiB

Em Windows com WinFsp, um arquivo esparso de 50 GiB lógicos gerou um `.holo` de 9.655 bytes. A unidade ficou pronta em 44 ms nessa execução. O teste leu marcadores em três posições, incluindo além de 25 GiB e perto do fim, conferiu o EOF, desmontou e verificou que o SHA-256 do contêiner permaneceu igual. Essa amostra mede endereçamento e montagem sob demanda. O teste em um contêiner físico de 50 GiB mediu a edição de um byte e registrou cerca de 66 KiB de crescimento. [Medição no WinFsp](format-v0.8.md#medição-no-winfsp)

```powershell
.\studio\mount-large-smoke.ps1 -Holo .\target\release\holo.exe -Work .\target\mount-50g
```

A montagem pelo Studio permanece somente leitura. Para abrir uma unidade gravável pelo WinFsp, use `holo mount dados.holo --write` na CLI. [Editar pela unidade](cli.md#editar-pela-unidade)

### Montar ao dar duplo clique

Ative **Ferramentas → Montar .holo por duplo clique**. Se o HOLO Studio for o aplicativo associado a `.holo` e o WinFsp estiver disponível, o duplo clique inicia a montagem e abre a unidade no Explorador. Sem WinFsp, o Studio abre o arquivo normalmente. Se o driver estiver instalado e a montagem falhar, a janela oferece abrir no Studio.

### Abrir, testar e extrair ZIP, 7z, TAR.GZ e RAR

Use **Abrir** ou arraste o arquivo para o Studio. O programa mostra as pastas e arquivos sem gravá-los no disco. Ao selecionar um item, o painel de detalhes mostra a prévia de fotos, vídeo, áudio e até 16 KB de texto. Para isso, o Studio extrai só aquele item para uma pasta temporária, apagada ao fechar a janela. A prévia de texto vale para itens de até 16 MB. Em arquivos compactados acima de 256 MB, a prévia espera o botão **Carregar prévia**, porque chegar a um item de um 7z sólido ou de um TAR.GZ pode exigir ler quase tudo antes dele. O tamanho comprimido de cada item não aparece nesses formatos. Use **Verificar** para testar a leitura ou **Extrair** para restaurar tudo ou a seleção. Em **Extrair para nova pasta** no Explorer, uma única raiz que já tem o nome do pacote não gera uma pasta repetida.

O Studio usa a camada de [compatibilidade externa](compatibilidade.md), que documenta os formatos, as senhas pela CLI e a exportação ZIP/7z. A navegação depende da biblioteca libarchive do Windows ou de um 7-Zip configurado. Em versões antigas do Windows, a extração pelo Explorador ainda pode usar o tar.exe do sistema.

O instalador clássico registra o submenu **HOLO** em **Mostrar mais opções** no Windows 11. O atalho Shift+F10 também abre esse menu. O menu principal do Windows 11 usa a extensão separada em [studio/explorer-command](https://github.com/PedroVitor-Dev/HOLO-Archiver/tree/main/studio/explorer-command). Ela fornece **Adicionar para o arquivo…** e **Adicionar para "Nome.holo"** para a seleção inteira. Registrar a extensão no menu principal exige a identidade de pacote do Windows. [Integração com o Explorador](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer)

![Pergunta do HOLO quando Extrair aqui encontra um nome já usado](images/explorer-conflito.png)

## Compilar, testar e empacotar

```powershell
.\studio\build.ps1
.\target\studio\HoloStudio.exe
.\studio\package.ps1
```

O `build.ps1` também gera o `HOLO-Studio-Setup.exe` com o Studio, o motor, a licença e o manual embutidos. O `package.ps1` gera o ZIP offline e o SHA-256 dos dois. Para incluir as ferramentas de jogos em um build de distribuição, informe `-GameToolsDir` com os binários e `REVERSE-LICENSES.txt`. O workflow de release compila os componentes nas revisões fixadas e publica `HOLO-Reverse-Sources.zip` na mesma versão. [Componentes e licenças](components.md)

O Studio usa WPF, compilado pelo .NET Framework 4.8 que acompanha o Windows. O `build.ps1` compila o motor Rust, lê a versão do `Cargo.toml` e gera o ícone a partir da logo branca. O Studio exige a versão `3` do protocolo exibida por `holo studio-protocol`, usa `holo list --long` para preencher a lista e `holo pack-items` para compactar uma seleção. O motor roda como subprocesso assíncrono, e a integração transporta código de saída, stdout e stderr.

O teste integrado (`HoloStudio.exe --smoke-workflow PASTA`) exercita criação, navegação, busca exata e semântica, prévia, extração completa e seletiva com conflitos, índice, diagnóstico, reparo, resgate, troca de tema e cancelamento com limpeza. O `studio\explorer-smoke.ps1` executa os comandos do Explorador como o registro os chama. Com o WinFsp instalado, os dois testes também montam e desmontam um arquivo, e o `studio\mount-smoke.ps1 -Holo target\release\holo.exe -Work PASTA` confere a unidade a fundo: bytes idênticos aos originais, leituras aleatórias em paralelo, SQLite, nomes em outra caixa, escrita recusada, dano reparado na leitura, dano além da proteção como erro e a unidade removida quando o processo termina. O workflow Windows instala o WinFsp e roda esse teste, instala o pacote, confere os comandos, a associação e a versão registrada, roda os dois testes, desinstala e publica o ZIP e as capturas como artefatos. Para refazer as capturas desta página, execute `.\studio\screenshots.ps1`.

O teste de edição gravável mantém dois processos escrevendo em posições alternadas no mesmo arquivo e confere os bytes depois de remontar. Também executa um commit do Git e transações do SQLite. O teste `studio\mount-full-smoke.ps1 -Holo target\release\holo.exe -Work PASTA` usa o WinFsp MemFS com limite de 128 KiB por arquivo. Ele verifica o erro de disco cheio, o SHA-256 da geração preservada e uma nova tentativa pelo mesmo arquivo aberto. Também testa uma exclusão que falha antes da publicação e precisa ser informada na sincronização e na desmontagem.
