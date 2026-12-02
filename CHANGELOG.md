# Histórico de mudanças

A 1.0.0 é a primeira versão estável. A série 1.x lê e recupera os contêineres 0.5 e 0.6 como estão especificados. As versões anteriores são marcos experimentais registrados no repositório. [Contrato de compatibilidade](docs/release-format.md)

## Em desenvolvimento

- Extração de ZIP, 7Z e TAR.GZ no Studio e no Explorador.
- Opção para montar um arquivo .holo por duplo clique no Windows, via WinFsp.
- Montagem somente leitura via FUSE no Linux e opção de build com macFUSE no macOS.

## Não lançado

- Licença: o HOLO passa da GPL-3.0-only para a [AGPL-3.0-only](LICENSE), que o instalador e a janela Sobre do Studio também mostram. A 1.1.2 e as versões anteriores continuam sob a GPL-3.0-only.
- Site de apresentação e download, com uma demonstração interativa e os arquivos das releases, publicado no [GitHub Pages](https://pedrovitor-dev.github.io/HOLO-Archiver/). [Site](site/README.md)
- Montar como unidade: um `.holo` aparece como unidade somente leitura do Windows, como `H:`, pelo botão **Montar** do Studio, pelo comando **Montar como unidade** do Explorador ou por `holo mount`. Vídeos, documentos e bancos SQLite abrem direto do arquivo, sem extrair. Cada bloco é conferido pelo hash antes de ser entregue, e um dano além da proteção vira erro de leitura, nunca bytes errados. Requer o WinFsp, instalado uma vez. [Montar como unidade](docs/studio.md#montar-como-unidade)
- Extração de `.rar`: **Extrair aqui com HOLO** e **Extrair com HOLO para nova pasta** no Explorador, e abrir ou arrastar um `.rar` no Studio. Usa o `tar.exe` do Windows. Arquivos com senha e divididos em volumes ainda não são suportados. O HOLO continua compactando só em `.holo`. [Arquivos .rar](docs/studio.md#arquivos-rar)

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
