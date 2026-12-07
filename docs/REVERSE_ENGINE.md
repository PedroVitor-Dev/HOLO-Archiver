# HOLO Reverse Engine

O Reverse Engine usa o executável Rust do HOLO para analisar binários locais. O HOLO Studio abre os resultados em uma janela WPF com seções, hexadecimal, strings e código. Uma entrada em um `.holo` é lida por intervalo, com as mesmas verificações usadas pelo leitor do arquivo compactado. O recurso dispensa IA e funciona com o formato de arquivo atual.

A primeira entrega é voltada a análise e ports de homebrew. No modo de rotina isolada, o HOLO gera C a partir de uma rotina compatível de PS3 ou Switch e pode compilá-lo em um arquivo objeto para ligar a um projeto no computador. O usuário informa o endereço da função e confirma que ela usa a assinatura de dois inteiros sem sinal de 32 bits e retorna um valor do mesmo tipo.

O [PS3 to PS5 Recompiler Studio](https://github.com/Michele-M-Media/PS3-TO-PS5-RECOMPILER-STUDIO) empacota jogos com um runtime derivado do RPCS3, que oferece execução e tradução gráfica. O fluxo inicial do HOLO traduz funções isoladas de forma estática. Um port completo ainda precisa da camada de execução e das APIs de gráficos, áudio, entrada, arquivos e sistemas da plataforma.

## Modo Programa

A aba **Programa** do Studio e `holo reverse program` traduzem caminhos e chamadas alcançáveis de um programa AArch64 ou PowerPC64 compatível. O fluxo usa a pilha do convidado para memória e gera C, LLVM IR ou um executável para o computador. É possível abrir também uma entrada em `.holo`. A cobertura inclui a lógica CPU validada nas amostras próprias.

[Como usar o modo Programa](recompiler/STATIC_RECOMPILATION.md) · [Roteiro do Universal Recompiler](recompiler/ROADMAP.md) · [Validação](recompiler/TESTING.md)

## Game Boy Advance

No Windows x64, abra **Recompilar**, selecione uma ROM `.gba` ou uma entrada equivalente em um `.holo` e avance para **Personalizar menu**. Título, subtítulo, texto do botão principal e paleta aparecem na prévia enquanto você edita. O progresso acompanha o perfil de execução, a tradução ARM/Thumb, as unidades compiladas, a validação e a gravação.

O instalador oficial a partir da 1.3.0 inclui o motor GBA. Para exportar, instale um Clang com linker Windows x64, como o LLVM-MinGW, e selecione `clang.exe` em **Ferramentas locais**. Se precisar compilar o motor, use Git, Rust com destino MSVC x64 e Visual Studio Build Tools com C++ e CMake. O script instala `holo-gba-recomp.exe` em `%LOCALAPPDATA%\HOLO\GBA\tools`. Você também pode pôr o motor ao lado de `holo.exe` ou escolhê-lo no Studio.

~~~powershell
pwsh -File .\tools\setup-gba.ps1 -Fetch
$env:HOLO_GBA_CC = 'C:\LLVM-MinGW\bin\clang.exe'
holo reverse gba inspect '.\meu-jogo.gba'
holo reverse gba build '.\meu-jogo.gba' '.\meu-jogo.exe' `
  --title 'Meu jogo' --subtitle 'Edição para Windows' --play-label 'Iniciar' --palette violet --art '.\capa.png' --progress
~~~

Em uma máquina offline, use o script com `-SourceDir` apontando para um checkout local que contenha o commit fixado do motor e com as dependências de Cargo no cache. As exportações executam ferramentas locais e dispensam modelos de IA.

O EXE inclui o menu, a DLL de código nativo e o runtime. Ao jogar, selecione a mesma ROM usada na compilação. O launcher procura uma cópia compatível ao lado do EXE e confere tamanho e SHA-256. Os saves ficam em `%LOCALAPPDATA%\HOLO\GBA\saves`. A execução usa BIOS de alto nível, sem arquivo de BIOS externo.

**Escolher imagem** aceita PNG ou JPEG para a capa do menu e o ícone do EXE no Windows. Com a opção automática, o HOLO tenta usar um quadro renderizado localmente a partir da ROM. O ícone genérico é usado quando o quadro é simples demais para ilustrar o jogo.

Em **Configurações**, selecione um controle detectado, o modo automático ou só teclado. O SDL3 mapeia 8BitDo em modos reconhecidos e controles PlayStation como DualShock 4 e DualSense. No DualShock 3, a detecção depende do driver instalado no Windows. O padrão GBA/Nintendo usa A no botão da direita. O padrão Xbox/PlayStation usa A no botão de baixo. Em **Vídeo**, escolha a cadência do jogo ou limite a apresentação a 30, 45 ou 60 FPS. O VSync é aplicado quando o renderizador gráfico o oferece. O EXE lembra essas preferências por usuário. [SDL Gamepads](https://wiki.libsdl.org/SDL3/CategoryGamepad) · [Driver do DualShock 3](https://wiki.libsdl.org/SDL3/SDL_HINT_JOYSTICK_HIDAPI_PS3_SIXAXIS_DRIVER)

Em **Configurações → Vídeo → Imagem**, **Cores originais** é o padrão. Esse modo apresenta as cores digitais da ROM, sem grade RGB nem mistura de quadros. **Simulação do LCD do GBA** aplica o filtro Frontlit, incluindo a grade da tela.

Em **Configurações → Controles**, clique no botão do GBA que quer remapear ou escolha **Definir todos**. Segure **Espaço** para avançar em **4×** com áudio acelerado. Você pode editar o atalho, escolher 2× ou 3×, ou desativar o recurso.

Use **Shift + F1 a F12** para gravar o estado do jogo e a tecla **F1 a F12** correspondente para carregar. Cada cartucho tem 12 slots persistentes, identificados pelo hash da ROM. O runtime valida a versão e a integridade do estado antes de restaurar. **Alt + Enter** alterna a tela cheia.

O adaptador usa o mesmo processo para cada ROM. Ele perfila saltos em memória, recompila blocos alcançáveis e interpreta caminhos que ainda não têm tradução. Antes de publicar o EXE, o HOLO compara a imagem do quadro 120 entre o interpretador e a tradução e exige que a tradução tenha executado código nativo. A verificação cobre o início do jogo. A compatibilidade com o restante depende da ROM e do hardware que ela usa. [Motor fixado e código-fonte](https://github.com/JRickey/gba-recomp/tree/de4edf59b872d887046d6a3b005e2df551b6d44c)

O desenho do fluxo tomou como referências a tradução estática com runtime compartilhado do GBARecomp e o launcher com ROM separada do port de Avatar. [GBARecomp](https://github.com/mstan/gbarecomp) · [The Last Airbender Recomp](https://github.com/PedroVitor-Dev/The_Last_Airbender_Recomp)

## Nintendo 64

No Studio, abra **Recompilar**, escolha **Nintendo 64** ou mantenha a detecção automática. Selecione seu cartucho `.z64`, `.v64`, `.n64` ou `.rom`, inclusive dentro de um `.holo`. Na tela de análise, confira título, código, revisão e ordem dos bytes. Em **Personalizar menu**, ajuste título, subtítulo, texto do botão e paleta. A capa e o ícone do EXE aceitam PNG ou JPEG. A opção automática tenta capturar um quadro local e usa um ícone genérico quando a imagem disponível é simples demais. A barra de progresso acompanha a validação, a preparação da capa, a montagem e a gravação do executável.

**Gerar executável…** empacota um launcher para Windows x64 com o runtime do HOLO e o núcleo Mupen64Plus-Next. A CPU MIPS é recompilada durante a execução. O HOLO testa a execução do recompilador, a produção de quadros e a restauração de um save state antes de publicar o EXE. Para jogar, forneça o mesmo arquivo de ROM usado na exportação. O launcher confere tamanho e SHA-256 e tenta localizar a ROM ao lado do EXE. As configurações e os saves ficam em `%LOCALAPPDATA%\HOLO\N64`. [Mupen64Plus-Next](https://docs.libretro.com/library/mupen64plus/)

**Gerar fontes com N64Recomp…**, disponível na tela de análise, traduz MIPS para C com um ELF MIPS de 32 bits big-endian ou uma tabela TOML de símbolos da mesma revisão da ROM. A pasta de destino deve ser nova. Use as fontes em um port com o runtime e as adaptações do jogo, incluindo gráficos, áudio e serviços do cartucho. [N64Recomp](https://github.com/N64Recomp/N64Recomp) · [N64ModernRuntime](https://github.com/N64Recomp/N64ModernRuntime)

### Preparação em Windows x64

O instalador oficial a partir da 1.3.0 inclui as três ferramentas de N64, prontas para uso com sua ROM. Para compilar o runtime e o tradutor, use PowerShell 7, Git e Visual Studio Build Tools com C++, CMake e Ninja. O script instala as ferramentas em `target/studio`, ao lado de `holo.exe` quando o Studio é compilado. Também é possível selecionar o runtime e o núcleo em **Ferramentas locais**. Use `-RuntimeOnly` para preparar a exportação do EXE.

~~~powershell
pwsh -File .\tools\setup-n64.ps1
holo reverse n64 inspect '.\jogo.z64'
holo reverse n64 build '.\jogo.z64' '.\Jogo.exe' `
  --title 'Meu jogo' --subtitle 'Edição para Windows' --play-label 'Jogar' --palette mint --art '.\capa.png' --progress
holo reverse n64 static '.\jogo.z64' '.\fontes-jogo' --symbols '.\jogo.sym.toml'
~~~

Para preparar as ferramentas em um computador offline, aponte `-SdlSource`, `-LibretroInclude`, `-Core` e `-RecompilerSource` para cópias locais. O checkout do N64Recomp precisa incluir seus submódulos. A análise, a geração e a execução funcionam offline após a preparação. A busca de capas do Studio é opcional.

### Controles, vídeo e saves

- Em **Configurações → Controles**, escolha seleção automática, só teclado ou um controle SDL. Remapeie teclado e gamepad no diagrama e escolha o padrão Nintendo ou Xbox/PlayStation. O N64 usa o analógico esquerdo e os botões C no analógico direito por padrão. O SDL reconhece modelos compatíveis de 8BitDo, DualShock e DualSense. [SDL Gamepads](https://wiki.libsdl.org/SDL3/CategoryGamepad)
- Em **Vídeo**, escolha a cadência do cartucho ou 30, 45 ou 60 FPS, VSync, filtro de imagem nítido ou suave e proporção 4:3 ou 16:9. **Alt + Enter** alterna tela cheia. **Esc** abre o menu de pausa, onde você pode ajustar as opções, retomar ou voltar ao launcher. O botão Guide também abre a pausa nos controles que repassam esse botão ao SDL.
- Segure **Espaço** para avançar em **4×** com áudio acelerado. Você pode mudar o atalho e escolher 2×, 3×, 4× ou desligar o avanço.
- **Shift + F1 a F12** grava um estado. **F1 a F12** carrega o slot correspondente. Os 12 slots persistem por cartucho e cada estado valida o hash do núcleo e o checksum antes de restaurar. O save normal do jogo é gravado separadamente.

## Matriz inicial

| Entrada | Identificação | Estrutura e exportação | Desmontagem, C e objeto |
| --- | --- | --- | --- |
| ROM Game Boy Advance | Cabeçalho, revisão e código de jogo | EXE Windows x64 pelo adaptador GBA | Tradução ARM/Thumb no fluxo GBA |
| ROM Nintendo 64 | Cabeçalho, ordem dos bytes, revisão e código de jogo | EXE Windows x64 com recompilação dinâmica MIPS | C estático com ELF ou símbolos via N64Recomp |
| ELF PowerPC 64 bits, big-endian | Cabeçalho e arquitetura PPU compatível | Seções e segmentos | Rotinas selecionadas em segmentos executáveis de um ELF vinculado |
| ELF AArch64, little-endian | Cabeçalho e arquitetura | Seções e segmentos | Mesmo fluxo para rotinas AArch64 compatíveis |
| Switch NRO | Cabeçalho, arquitetura e tamanho | Segmentos e regiões ASET, quando presentes | Rotinas compatíveis em `.text` após o cabeçalho |
| Switch NSO | Cabeçalho e flags de compressão | Segmentos, com exportação dos bytes armazenados | Rotinas em `.text` sem compressão |
| Switch NSP/PFS0 | Assinatura e tabela do contêiner | Entradas armazenadas, exportadas individualmente | Use o binário aberto separadamente |
| PS3 disc folder | Abre `PS3_GAME/USRDIR/EBOOT.BIN` ou o mesmo item a partir de `PS3_GAME` | Propriedades do executável encontrado | Quando o executável já está em ELF compatível |
| PS3 SELF/SPRX, Sony PKG, Switch XCI, NCA de cabeçalho legível, ISO 9660 | Assinaturas conhecidas | Inspeção genérica; conteúdo protegido pode precisar de um dump legível | Pendente |
| Windows PE | Cabeçalhos, arquitetura e ponto de entrada | Seções, incluindo bytes brutos de `.rsrc` quando presente | Pendente |
| Outras entradas | Assinatura quando disponível, extensão como pista | Hexadecimal, strings ASCII e entropia amostral | Pendente |

Todos os formatos podem ser inspecionados por intervalo. Nos formatos com exportação, a saída contém os bytes da região escolhida. As tabelas de recursos de jogos, como sprites, modelos e texturas, exigem adaptadores específicos. O HOLO aceita entradas legíveis e faz análise estática local. Abertura e conversão de conteúdo protegido e geração de pacotes executáveis para consoles estão fora do conjunto implementado.

## Usar

No Studio, use **Ferramentas → Analisar arquivo ou jogo…**, **Analisar pasta de PS3…** ou o menu **Análise avançada…** de uma entrada em `.holo`. A lista **Estrutura** mostra offsets e endereços como valores distintos. A aba **Código** recebe o endereço da função, e as abas **Hexadecimal** e **Strings** recebem offsets no arquivo.

```powershell
holo reverse inspect .\jogo.elf
holo reverse inspect .\jogos.holo --entry jogos/homebrew.nro --json
holo reverse disassemble .\jogo.elf --address 0x10000
holo reverse decompile .\jogo.elf .\rotina.c --address 0x10000
holo reverse recompile .\jogo.elf .\rotina.obj --address 0x10000 --compiler clang
```

`0x10000` é o endereço da função na amostra de teste para PowerPC64. Use o mapa de ligação ou símbolos do binário para encontrar o endereço real. Em ELFv1, o ponto de entrada pode apontar para um descritor e o código executável fica em outro endereço. A função precisa usar apenas os dois argumentos e registradores inicializados no corpo, acessar no máximo 96 instruções e terminar com um retorno simples. Saltos, chamadas, acesso à memória, estado da plataforma e instruções fora do subconjunto geram erro na tradução. Verifique que a rotina não depende de relocação no código.

O objeto exporta `unsigned int holo_recompiled_u32(unsigned int a, unsigned int b)`. Ligue-o a um programa do mesmo alvo do compilador. É COFF no Windows, ELF no Linux ou Mach-O no macOS. Se o compilador estiver no PATH, `--compiler` pode ser omitido. No Windows, é possível selecionar o executável `cl.exe` ou `clang.exe` na janela. O motor inicia apenas o compilador escolhido, passa o C que ele próprio gerou e aplica um limite de 30 segundos. Os arquivos analisados e os objetos gerados ficam a cargo do usuário para execução.

A inspeção usa uma amostra de até 64 KiB para entropia. Strings ASCII são lidas em páginas de 64 KiB e a prévia hexadecimal aceita 4 KiB por chamada. A extração de região copia os bytes para um caminho novo sem utilizar nomes do binário como destino. [Comandos da CLI](cli.md#inspecionar-binários-e-recompilar-rotinas)

## Etapas e critérios de aceitação

1. **Formato e leitura.** Adicionar análise Rust separada do compactador, relatório JSON, PE/ELF e formatos base dos consoles. Validar cabeçalhos truncados, intervalos fora do arquivo, entradas de origem desconhecida e leitura de uma entrada em `.holo`.
2. **Fluxo visual.** Abrir arquivo avulso, pasta de PS3 ou entrada de `.holo` no Studio. Mostrar seções, navegação por offset, strings, extração de uma região e ações de código conforme a arquitetura. Testar a janela com arquivos reais de teste.
3. **Recompilação de funções.** Implementar decodificadores PowerPC e AArch64 restritos a rotinas sem acesso à memória nem chamadas. Emitir C com aritmética modular de 32 bits. Gerar objeto com um compilador C local e comparar a rotina ligada no host com o comportamento esperado em casos normais e de overflow.
4. **Descompiladores e recursos.** Avaliar o Ghidra headless como componente opcional para rotinas nativas mais complexas e um leitor LZ4 validado para NSO. A aceitação envolve validação offline em amostras autorizadas e distinguir pseudocódigo, dados brutos e recursos decodificados.
5. **Port de um jogo homebrew completo.** Escolher um jogo com fontes e licença adequadas. Traduzir fluxo de controle e memória e implementar os serviços de plataforma que ele usa. A aceitação é rodar o jogo no host com testes de entrada, renderização, áudio, salvamento e comparação de comportamento.
6. **Expansão.** Adicionar adaptadores de recursos, formatos, arquiteturas e destinos conforme existam amostras autorizadas e testes de compatibilidade. Dar acesso pelo Explorer quando o novo fluxo tiver um contrato de instalação estável.

## Validação no Windows

O teste de integração usa binários sintéticos próprios em PowerPC64 e AArch64, com a rotina `(a * 3 + b) ^ 255`. O HOLO traduz os bytes originais e o MSVC gera dois objetos COFF x64. O executável de teste, ligado a cada objeto separadamente, compara a saída com a aritmética modular esperada para 100 mil pares pseudoaleatórios e casos de borda. Os testes também cobrem arquivos truncados, leitura de uma entrada em `.holo` e recusa de códigos fora do subconjunto.

```powershell
cargo test --release --locked
$env:HOLO_TEST_CC = 'clang'
cargo test --release --locked --test reverse_cli -- --ignored
```

Para reproduzir com MSVC, ponha em `HOLO_TEST_CC` o caminho do `cl.exe` da arquitetura usada pelo Rust no host.

## Dependências avaliadas

A análise e a tradução iniciais usam Rust e as dependências que já existem no HOLO. A geração de um objeto pode usar uma instalação local do Clang ou do MSVC. O Clang segue Apache-2.0 com exceções LLVM. O MSVC é instalado pelo usuário sob os termos da Microsoft. Nenhum dos compiladores é redistribuído neste recurso. [Licença do LLVM](https://llvm.org/docs/DeveloperPolicy.html#llvm-project-license) · [Opção de compilação do MSVC](https://learn.microsoft.com/en-us/cpp/build/reference/c-compile-without-linking)

O Ghidra é candidato a uma fase posterior. O modo headless permite exportar pseudocódigo para análise e requer instalação própria e JDK compatível. O projeto de referência tem licença GPL-2.0 e serve de referência funcional. Não foram incorporados código, runtime nem recursos dele. [Licença do Ghidra](https://github.com/NationalSecurityAgency/ghidra/blob/master/LICENSE) · [Ghidra headless](https://github.com/NationalSecurityAgency/ghidra/blob/master/Ghidra/RuntimeScripts/support/analyzeHeadlessREADME.md)

Referências de formato e arquitetura usadas na implementação. [ELF gABI](https://gabi.xinuos.com/elf/) · [PE/COFF](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) · [NRO e ASET](https://github.com/switchbrew/libnx/blob/master/nx/include/switch/nro.h) · [NSO](https://github.com/switchbrew/switch-tools/blob/master/src/elf2nso.c) · [Power ISA](https://openpowerfoundation.org/specifications/isa/) · [Arm A64](https://developer.arm.com/Architectures/A-Profile%20Architecture)
