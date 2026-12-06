# HOLO Reverse Engine

O Reverse Engine usa o executável Rust do HOLO para analisar binários locais. O HOLO Studio abre os resultados em uma janela WPF com seções, hexadecimal, strings e código. Uma entrada em um `.holo` é lida por intervalo, com as mesmas verificações usadas pelo leitor do arquivo compactado. O recurso dispensa IA e funciona com o formato de arquivo atual.

A primeira entrega é voltada a análise e ports de homebrew. No modo de rotina isolada, o HOLO gera C a partir de uma rotina compatível de PS3 ou Switch e pode compilá-lo em um arquivo objeto para ligar a um projeto no computador. O usuário informa o endereço da função e confirma que ela usa a assinatura de dois inteiros sem sinal de 32 bits e retorna um valor do mesmo tipo.

O [PS3 to PS5 Recompiler Studio](https://github.com/Michele-M-Media/PS3-TO-PS5-RECOMPILER-STUDIO) empacota jogos com um runtime derivado do RPCS3, que oferece execução e tradução gráfica. O fluxo inicial do HOLO traduz funções isoladas de forma estática. Um port completo ainda precisa da camada de execução e das APIs de gráficos, áudio, entrada, arquivos e sistemas da plataforma.

## Modo Programa

A aba **Programa** do Studio e `holo reverse program` traduzem caminhos e chamadas alcançáveis de um programa AArch64 ou PowerPC64 compatível. O fluxo usa a pilha do convidado para memória e gera C, LLVM IR ou um executável para o computador. É possível abrir também uma entrada em `.holo`. A cobertura inclui a lógica CPU validada nas amostras próprias.

[Como usar o modo Programa](recompiler/STATIC_RECOMPILATION.md) · [Roteiro do Universal Recompiler](recompiler/ROADMAP.md) · [Validação](recompiler/TESTING.md)

## Game Boy Advance

No Windows x64, abra **Recompilar**, selecione uma ROM `.gba` ou uma entrada equivalente em um `.holo` e avance para **Personalizar menu**. Título, subtítulo, texto do botão principal e paleta aparecem na prévia enquanto você edita. O progresso acompanha o perfil de execução, a tradução ARM/Thumb, as unidades compiladas, a validação e a gravação.

Para preparar o motor, use Git, Rust com destino MSVC x64 e Visual Studio Build Tools com C++ e as ferramentas CMake para Windows. A exportação usa Clang com linker Windows x64, como a distribuição LLVM-MinGW. O motor preparado fica em `%LOCALAPPDATA%\HOLO\GBA\tools`. Você também pode pôr `holo-gba-recomp.exe` ao lado de `holo.exe` ou escolhê-lo no Studio.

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

Em **Configurações → Controles**, clique no botão do GBA que quer remapear ou escolha **Definir todos**. O avanço rápido funciona enquanto a tecla estiver pressionada. Começa em **Espaço · 2×**, com atalho editável e opção de 3×, 4× ou desativado. O áudio pausa durante o avanço e volta ao soltar.

Use **Shift + F1 a F12** para gravar o estado do jogo e a tecla **F1 a F12** correspondente para carregar. Cada cartucho tem 12 slots persistentes, identificados pelo hash da ROM. O runtime valida a versão e a integridade do estado antes de restaurar. **Alt + Enter** alterna a tela cheia.

O adaptador usa o mesmo processo para cada ROM. Ele perfila saltos em memória, recompila blocos alcançáveis e interpreta caminhos que ainda não têm tradução. Antes de publicar o EXE, o HOLO compara a imagem do quadro 120 entre o interpretador e a tradução e exige que a tradução tenha executado código nativo. A verificação cobre o início do jogo. A compatibilidade com o restante depende da ROM e do hardware que ela usa. [Motor fixado e código-fonte](https://github.com/JRickey/gba-recomp/tree/de4edf59b872d887046d6a3b005e2df551b6d44c)

O desenho do fluxo tomou como referências a tradução estática com runtime compartilhado do GBARecomp e o launcher com ROM separada do port de Avatar. [GBARecomp](https://github.com/mstan/gbarecomp) · [The Last Airbender Recomp](https://github.com/PedroVitor-Dev/The_Last_Airbender_Recomp)

## Matriz inicial

| Entrada | Identificação | Estrutura e exportação | Desmontagem, C e objeto |
| --- | --- | --- | --- |
| ROM Game Boy Advance | Cabeçalho, revisão e código de jogo | EXE Windows x64 pelo adaptador GBA | Tradução ARM/Thumb no fluxo GBA |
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
