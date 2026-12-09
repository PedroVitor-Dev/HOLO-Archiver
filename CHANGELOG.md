# Histórico de mudanças

A 1.0.0 é a primeira versão estável. A série 1.x lê e recupera os contêineres 0.5 e 0.6 como estão especificados. As versões anteriores são marcos experimentais registrados no repositório. [Contrato de compatibilidade](docs/release-format.md)

## Em desenvolvimento

- **Pacote para a Microsoft Store.** O `studio/store/package.ps1` gera um MSIX com os arquivos da versão publicada, a associação de `.holo`, os comandos do Explorador e o menu do Windows 11. Instalado pela Store, o Studio não procura atualizações no GitHub. [Pacote da Store](docs/microsoft-store.md)

## 1.4.0

- **HOLO em oito idiomas.** O site, a CLI, o HOLO Studio, o instalador, o menu do Explorador e os menus dos jogos recompilados falam inglês, chinês simplificado, hindi, espanhol, árabe, francês, bengali e português. O idioma segue o sistema, com o português como reserva, e pode ser trocado em **Exibir > Idioma**, com `holo language set` ou no seletor do site. O árabe aparece da direita para a esquerda. As traduções feitas por máquina aguardam a revisão de falantes nativos. [Idiomas](docs/i18n.md)
- **Atualizações pelo GitHub.** O Studio procura uma versão nova ao abrir, no máximo uma vez por dia, mostra as novidades e, com um clique, baixa o instalador, confere o SHA-256 publicado e atualiza. **Ajuda** ganha **Procurar atualizações…**, a opção de procurar ao abrir e **Projeto no GitHub**. A tela inicial e o **Sobre** mostram os créditos e o link do projeto. [Atualizações](docs/studio.md#atualizações)
- **Extrair liberando espaço.** `holo unpack-consume` extrai um `.holo` 0.7 ou 0.8 e apaga o arquivo compactado aos poucos, à medida que o conteúdo chega ao disco, então o disco precisa de espaço só para os arquivos extraídos. A extração verifica o `.holo` antes do primeiro corte, grava um diário para continuar depois de uma interrupção e só corta o que já foi gravado e sincronizado. `holo space` informa quanto cada tipo de extração precisa. No Studio e no submenu **HOLO** do Explorador, o comando **Extrair liberando espaço** pede confirmação, e o HOLO sugere essa extração quando manter o `.holo` não caberia no disco. Uma extração interrompida continua ao abrir o `.holo` ou ao repetir o comando. [Extrair liberando espaço](docs/studio.md#extrair-liberando-espaço)
- Explorador: todos os comandos do HOLO ficam em uma única entrada, o submenu **HOLO**. Em `.holo` e em arquivos RAR, ZIP, 7Z e TAR.GZ, ele reúne Abrir no HOLO Studio, Extrair aqui, Extrair para nova pasta e os comandos de cada tipo; em arquivos e pastas, os de compactar. A atualização remove os comandos soltos, como **Extrair aqui com HOLO**. [Usar pelo Explorador](docs/studio.md#usar-pelo-explorador-de-arquivos)
- **Prévia dentro de ZIP, 7z e RAR.** O Studio mostra fotos, vídeo, áudio e texto de itens de arquivos compactados de outros formatos. Antes, um JPG dentro de um ZIP ficava sem prévia, e os detalhes mostravam "0 bytes · conteúdo repetido" e um BLAKE3 com "-". [Guia do Studio](docs/studio.md#abrir-testar-e-extrair-zip-7z-targz-e-rar)

- **Barra de progresso na extração.** O Studio e os comandos do Explorador acompanham a extração até o fim, com porcentagem, tamanho restaurado, arquivos, velocidade e tempo restante. A barra rola listras, passa um brilho, respeita a opção de reduzir animações do Windows e fica em 100% por um instante antes de fechar. A CLI informa o mesmo progresso com `HOLO_PROGRESS`. [Guia do Studio](docs/studio.md#usar-pelo-explorador-de-arquivos) · [Manual da CLI](docs/cli.md#acompanhar-o-progresso)

## 1.3.0

- **Game Boy Advance e Nintendo 64.** O assistente do Studio gera EXEs Windows x64 com menu personalizável, capa, ícone, remapeamento de teclado e controle, FPS, VSync, avanço rápido de 4× com áudio e 12 slots de save state. O EXE usa a ROM original fornecida pelo usuário. O N64 oferece proporção 4:3 ou 16:9 e ajustes no menu de pausa. [Fluxos de cartucho](docs/REVERSE_ENGINE.md#game-boy-advance)

- **Recompilação MIPS.** O EXE de Nintendo 64 recompila durante a execução. A exportação estática pelo N64Recomp gera C usando um ELF ou símbolos da revisão do cartucho. [Nintendo 64](docs/REVERSE_ENGINE.md#nintendo-64)

- **Capas de jogos.** O Studio mostra as capas dos consoles na seleção e, junto da origem escolhida, busca a capa do jogo quando o usuário habilita a consulta. O cache permite reutilizar capas offline. [Seleção de origem](docs/studio.md#assistente-de-recompilação)

- **Instalação offline.** O instalador Windows x64 e o ZIP incluem o motor de GBA, o runtime e o núcleo de Nintendo 64 e o N64Recomp. Para exportar GBA, indique um Clang compatível. As licenças acompanham os binários e os fontes correspondentes estão no `HOLO-Reverse-Sources.zip`. [Instalação](docs/studio.md#instalar) · [Componentes e licenças](docs/components.md)

- **Assistente de recompilação.** O Studio guia a escolha da origem, a análise do HOLO IR e a exportação de C, LLVM IR ou executável. A tela mostra o suporte atual de cada console e permite selecionar entradas de um `.holo`. [Guia do Studio](docs/studio.md#assistente-de-recompilação)

- **Memória de ELF estático.** O modo Programa pode carregar dados globais e BSS com permissões por segmento. Use **Mapear dados ELF** ou `--map-elf`. [Limites do mapeamento](docs/recompiler/MEMORY_SYSTEM.md)

- **Universal Recompiler.** A aba **Programa** e a CLI analisam blocos e chamadas em código AArch64 e PowerPC64 compatível. O motor usa IR com endereços originais, pilha verificada e ponto flutuante escalar e pode exportar C, LLVM IR e executáveis nativos. [Comandos e validação](docs/recompiler/STATIC_RECOMPILATION.md)

- **HOLO Reverse Engine.** O Studio e a CLI inspecionam executáveis, seções e contêineres de jogos, incluindo entradas em `.holo`. A primeira versão traduz rotinas isoladas de PS3 e Switch para C e pode gerar um objeto nativo com um compilador local. [Formatos e limites](docs/REVERSE_ENGINE.md)

- **Modo Camaleão.** O Studio e a CLI podem compactar com proteção adaptativa no formato 0.8. Vídeos e instaladores ficam em 3%, outros tipos em 10% e documentos, bancos e saves em 20%, com arredondamento e margem por grupo. [Modo Camaleão](docs/chameleon.md)

- **Snapshots incrementais.** Adicione a pasta atualizada a um HOLO 0.7 ou 0.8, consulte as capturas por data e restaure qualquer versão em uma pasta nova. Solte a pasta na janela do Studio ou no ícone do `.holo` associado ao HOLO no Explorer x64. O histórico fica em Ferramentas. A CLI usa os comandos snapshot add, list, verify e restore. [Manual de snapshots](docs/snapshots.md)

## 1.2.0

- **Abra arquivos de outros compactadores.** O Studio navega, testa e extrai ZIP, 7z, RAR e TAR.GZ, inteiros ou por seleção. Na extração pelo Explorer, uma pasta raiz com o mesmo nome do pacote é aproveitada sem criar outra com o mesmo nome. [Guia de compatibilidade](https://github.com/PedroVitor-Dev/HOLO-Archiver/blob/v1.2.0/docs/compatibilidade.md)
- **Envie ZIP e 7z.** A CLI exporta arquivos e pastas para os dois formatos, inclusive em volumes. A leitura foi validada com ZIP ZipCrypto e AES-256, 7z com nomes cifrados e sequências ZIP/7z iniciadas por .001. Senhas de arquivos externos entram pela entrada padrão da CLI. [Manual da CLI](https://github.com/PedroVitor-Dev/HOLO-Archiver/blob/v1.2.0/docs/cli.md)
- **Compacte pelo Explorer.** O submenu HOLO, com ícone próprio, oferece **Adicionar para o arquivo…** e **Adicionar para .holo** para arquivos, pastas e seleções múltiplas. No Windows 11, o instalador registra o submenu em **Mostrar mais opções**. A extensão do menu principal usa um pacote de identidade separado. [Guia do Studio](https://github.com/PedroVitor-Dev/HOLO-Archiver/blob/v1.2.0/docs/studio.md)
- **Monte e edite.** O Studio monta .holo para leitura no Windows, inclusive por duplo clique quando configurado. A CLI oferece montagem gravável com WinFsp e FUSE. Os salvamentos publicam as alterações em conjunto. A ordem de publicação do journal do SQLite foi validada no WinFsp. A variante macFUSE é compilada à parte.
- **Salvamento incremental no formato 0.8.** A gravação acrescenta os blocos alterados, a proteção RaptorQ afetada e o manifesto atualizado. A recuperação foi testada com interrupções antes e durante a publicação. O comando pack continua gravando 0.7 por padrão. [Formato 0.8](https://github.com/PedroVitor-Dev/HOLO-Archiver/blob/v1.2.0/docs/format-v0.8.md)
- **Site e licença.** O site reúne demonstração interativa, documentação e downloads conferidos. A partir desta versão, o projeto é distribuído sob AGPL-3.0-only. A 1.1.2 e as versões anteriores foram publicadas sob GPL-3.0-only.

## 1.1.2

- Explorador: **Compactar com HOLO** com vários itens selecionados cria um único arquivo com o nome da pasta, e os comandos de extração aceitam vários `.holo`. Novo `holo pack-items` para compactar vários itens; o Studio passa a exigir a versão 3 do protocolo.

## 1.1.0

- Formato 0.7 por padrão no `pack`: dados, paridade e metadados em regiões separadas, grupos de até 2 MiB e metadados em duas cópias que abrem o arquivo sozinhas. [Formato 0.7](docs/format-v0.7.md)
- Proteção escolhível com `--protection normal | high | none`. O padrão normal acrescenta cerca de 12% a dados incompressíveis, contra 47% na 1.0; `high` repete a resistência da 1.0. [ADR-009](docs/decisions.md#adr-009--proteção-normal-como-padrão-do-07)
- Blocos parecidos viram delta de um bloco anterior. Na bancada contra o RAR, os arquivos ficaram de 24% a 88% menores que na 1.0, e as versões, 5,9 vezes menores que no RAR padrão. [Medições](docs/desempenho-contra-rar.md#entrega-4--contêiner-07-na-cli)
- `--format 0.5` grava o formato da 1.0 para quem ainda usa essa versão. A 1.0 não abre arquivos 0.7.
- Studio: escolha da proteção e do formato 0.5 ao compactar, aviso para conteúdo já comprimido, prévia de fotos, vídeo e áudio, e aviso em vez de bytes para outros binários.

## 1.0.1

- Instalador gráfico `HOLO-Studio-Setup.exe`, no visual do Studio: instala por usuário, sem administrador, com as opções de associação e de comandos do Explorador, e desinstala pela lista de aplicativos do Windows. Aceita `--quiet` para automações. [Instalar](docs/studio.md#instalar)
- Uma tag `v*` publica a Release no GitHub com a CLI das três plataformas, o instalador e o ZIP offline do Studio.

## 1.0.0

- Formato estável: o contêiner 0.5 gravado pelo `pack` e a cópia 0.6 com índice semântico opcional gravada pelo `index`. O contêiner com regiões separadas da ADR-007 virá como versão nova, lida ao lado destas. [Contrato](docs/release-format.md) · [ADR-008](docs/decisions.md#adr-008--formato-estável-da-10)

- A CLI e a compactação pelo Explorador avaliam automaticamente a transformação estruturada. O perfil rápido continua disponível no Studio e com `--no-structured`.
- A variável `HOLO_PROFILE` faz a CLI informar o tempo de cada fase do motor no stderr. [Manual](docs/cli.md#medir-fases)
- A extração de pastas e o resgate gravam e sincronizam os arquivos já verificados em quatro threads auxiliares, com até 16 MiB na fila. A pasta continua publicada só depois de todas as sincronizações. Em 2.000 arquivos pequenos, o p95 da extração caiu de 1.613 para 603 ms. [Medições](docs/desempenho-contra-rar.md#entrega-2--extração-de-pastas-com-gravação-paralela)
- O pack pula a sondagem e a tentativa do codec aritmético quando um limite inferior exato mostra que ele não venceria. Os arquivos gerados são idênticos, e o pack dos 2.000 arquivos pequenos caiu de 822 para 511 ms (p50). O resumo passa a contar só as tentativas aritméticas que de fato codificaram o bloco. [Medições](docs/desempenho-contra-rar.md#pack-sem-tentativas-perdidas)
- No Windows, o pack abre cada arquivo comum uma vez a menos: o tipo vem da listagem da pasta, e os metadados iniciais vêm do próprio handle, aberto sem seguir links. A conferência final pelo caminho continua. Nos 2.000 arquivos pequenos, o pack caiu mais 15%, para 432 ms (p50).
- A leitura de blocos na ordem do arquivo busca o restante dos símbolos fonte do grupo numa única requisição. Com cache frio, extrair um binário de 32 MiB caiu de 254 para 159 ms (p50). A prévia continua lendo só as cápsulas que usa. [Medições](docs/desempenho-contra-rar.md#leitura-antecipada-por-grupo)
- Novo visual do HOLO Studio: barra de ferramentas com Compactar, Extrair para, Verificar, Reparar, Resgatar e Ver, barra de caminho com busca, lista em colunas com tamanho comprimido e tipo, árvore de pastas, painel de detalhes com prévia e barra de status. Temas claro, escuro e de alto contraste, escala de 125% e 150%, e diálogos de compactação e extração que nunca substituem arquivos. [Manual e capturas](docs/studio.md)
- Explorador de Arquivos: **Extrair aqui** e **Extrair para nova pasta** em arquivos `.holo`, ao lado de **Compactar com HOLO**, que agora cria `nome.holo` sem a extensão original e numera nomes repetidos. A atualização remove o antigo **Extrair com HOLO**.
- CLI: `list --long` mostra o resumo do contêiner e os bytes comprimidos e o BLAKE3 de cada entrada, `--version` mostra a versão, e a prévia preserva CRLF. O Studio passa a exigir a versão 2 do protocolo.

## 0.6.0

- Leitura seletiva cancelável, prévia de texto e busca exata dentro do arquivo.
- Índice semântico bilíngue offline em grupo RaptorQ opcional, com extração disponível após perda do grupo.
- [Especificação, limites e validação](docs/format-v0.6.md).
## 0.5.2

- A opção estruturada separa variantes de esquema em janelas de 1.024 linhas, preserva registros raros como literais e suporta RLE em colunas categóricas.
- Novo codec opcional de esquema variável, com compatibilidade de leitura de arquivos anteriores.
- [Medições de esquema variável, modo sólido e geometria RaptorQ](docs/schema-drift-and-solid.md).

## 0.5.1

- Opção experimental `pack --structured` para JSONL, NDJSON, logs e SQL com registros regulares.
- Codec colunar reversível com Zstd e fallback por benefício mínimo no payload.
- [Especificação e medições](docs/structured-compression.md).

## 0.5.0

- Grupos de proteção RaptorQ compartilhados de até 256 KiB ao gravar novos arquivos.
- Leitura direta dos símbolos fonte para extração seletiva, reconstrução por grupo sob demanda e diagnóstico de reparos danificados.
- Resgate de entradas completas em grupos irrecuperáveis quando os próprios símbolos fonte estão íntegros.
- Compatibilidade de leitura com v0.4 e versões anteriores já suportadas.
- [Especificação e matriz de recuperação v0.5](docs/format-v0.5.md).

## 0.4.0

- Roteamento por assinatura, amostra de conteúdo, domínio e ganho no quadro protegido.
- IDs de codec versionados, preditor estatístico e codificação aritmética inteira.
- Pacotes Zstd .hdict opcionais, cache por BLAKE3 e diagnóstico de dependências na CLI.
- [Especificação v0.4](docs/format-v0.4.md) e [avaliação do modelo próprio](docs/model-evaluation.md).

## 0.3.0

- Entrelaçamento das cápsulas de dados e busca local por símbolos deslocados.
- Diagnóstico por grupo e arquivo com `verify`, reparo em cópia com `heal` e resgate de arquivos completos com `salvage`.
- Leitura de contêineres v0.2 e manutenção do `unpack` experimental v0.1.
- [Especificação e matriz de recuperação v0.3](docs/format-v0.3.md).

## 0.2.0

- Empacotamento de arquivos e pastas com manifesto, nomes Unicode e diretórios vazios.
- FastCDC, deduplicação BLAKE3 e Zstd com fallback para armazenamento direto.
- Listagem e extração seletiva pela CLI.
- [Especificação v0.2](docs/format-v0.2.md).

## 0.1.0

- Prova de conceito de arquivo único com até 256 KiB, cápsulas RaptorQ e verificação BLAKE3.
- Testes de recuperação com cápsulas contíguas e sorteadas, além do caso irrecuperável com dano esparso.
- [Especificação v0.1](docs/format-v0.1.md).
