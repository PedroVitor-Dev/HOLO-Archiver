# HOLO Studio

O HOLO Studio para Windows x64 compacta arquivos e pastas, navega pela árvore de entradas, mostra prévias de texto, busca conteúdo e recupera uma entrada. Use **Verificar** para diagnosticar danos e **Reparar cópia** para gravar o resultado em um novo arquivo.

## Instalar offline

Extraia o ZIP do Studio e execute o instalador na pasta extraída em uma sessão de PowerShell:

```powershell
.\setup.ps1
```

Para registrar o Studio como opção de abertura de arquivos `.holo`, use `.\setup.ps1 -Associate`. O Windows continua encarregado de escolher o aplicativo padrão. O instalador funciona por usuário, inclui o motor Rust e adiciona atalhos de abertura e desinstalação. Requer Windows x64 com .NET Framework 4.8.

Para desinstalar, use a lista de aplicativos do Windows ou execute o `setup.ps1 -Uninstall` da pasta de instalação. A desinstalação preserva o cache de dicionários e arquivos do usuário.

## Usar pelo Explorador de Arquivos

Para instalar também os comandos de clique direito e registrar o ícone dos arquivos associados:

```powershell
.\setup.ps1 -Associate -ExplorerMenu
```

- **Compactar com HOLO** aparece para um arquivo ou pasta. Cria um arquivo irmão, como `relatorio.txt.holo`.
- **Extrair com HOLO** aparece para um `.holo`. Cria uma pasta irmã terminada em `.extraido` e preserva os nomes internos.
- Os atalhos aceitam um item por vez e usam o ícone do HOLO. Um destino existente faz a operação parar com uma mensagem. A desinstalação remove os atalhos e o registro do ícone.

No Windows 11, abra **Mostrar mais opções** no menu de contexto, ou pressione Shift+F10. Estes comandos usam o menu clássico do Explorador. [Integração com o Explorador](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer)

## Usar

- **Criar** abre um arquivo ou pasta e oferece o perfil rápido ou o automático, que avalia transformações em registros. A tela de resultados mostra tamanho original, tamanho armazenado e tamanho do contêiner. Os dois perfis usam a proteção RaptorQ padrão do formato.
- **Abrir** aceita o seletor, Ctrl+O, arrastar um arquivo ou o caminho na linha de comando. Use as setas para navegar pelas entradas e o seletor de escala para ajustar o texto.
- **Buscar** usa correspondência exata ou o índice semântico. **Indexar cópia** gera a versão indexada. Selecione um resultado para abrir a prévia a partir do deslocamento encontrado.
- **Extrair entrada**, **Reparar cópia** e **Indexar cópia** exigem um caminho novo. Esc cancela operações que oferecem cancelamento. O Studio usa uma pasta temporária no destino para os arquivos em gravação e limpa essa pasta após falha ou cancelamento.
- **Dicionários** inspeciona e importa pacotes `.hdict` para o cache do usuário. A janela usa os dicionários importados ao abrir arquivos e permite selecionar um pacote na compactação.

## Compilar e empacotar

```powershell
.\studio\build.ps1
.\target\studio\HoloStudio.exe
.\studio\package.ps1
```

WPF mantém o foco desta versão no Windows. O Studio exige a versão `1` do protocolo exibida por `holo studio-protocol`. O motor Rust roda como subprocesso assíncrono. A integração transporta código de saída, stdout e stderr. Um indicador informa que a operação está em andamento.

O teste integrado exercita criação, árvore, busca exata e semântica, prévia, extração, diagnóstico, reparo e cancelamento com limpeza. A validação local testou também o pacote instalado em um destino isolado e sua desinstalação. O workflow Windows verifica a associação opcional e publica o ZIP como artefato da execução.
