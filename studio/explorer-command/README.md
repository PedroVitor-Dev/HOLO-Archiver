# Menu principal do Windows 11

A extensão x64 do Explorer oferece **Adicionar para o arquivo…** e **Adicionar para "Nome.holo"**. Ela envia os caminhos da seleção inteira ao HOLO Studio de uma só vez. O Studio cria o pacote e cuida de conflitos de nomes.

O instalador para Windows x64 também usa essa DLL como destino para pastas arrastadas ao ícone de um `.holo` associado ao HOLO. O gesto abre a confirmação **Adicionar Snapshot** no Studio. [Snapshots incrementais](../../docs/snapshots.md) · [Drop handlers no Windows](https://learn.microsoft.com/en-us/windows/win32/shell/how-to-create-drop-handlers)

## Preparar a extensão

Execute no PowerShell com o Visual Studio C++ Build Tools x64 e o Windows SDK instalados.

~~~powershell
.\studio\explorer-command\build.ps1 -Publisher 'CN=HOLO Archiver'
~~~

A pasta target\explorer-command\layout contém a DLL, o manifesto e as imagens. Informe em -Publisher o assunto exato do certificado da distribuição. A identidade MSIX aponta para a instalação existente por meio de -ExternalLocation.

~~~powershell
MakeAppx.exe pack /d .\target\explorer-command\layout /p HoloExplorer.msix /nv
SignTool.exe sign /fd SHA256 /sha1 $thumbprint HoloExplorer.msix
Add-AppxPackage -Path .\HoloExplorer.msix -ExternalLocation "$env:LOCALAPPDATA\Programs\HOLO Studio"
~~~

O Windows precisa confiar no certificado usado para assinar o pacote. O instalador atual do Studio registra o submenu clássico **HOLO** em **Mostrar mais opções**. A integração no menu principal requer registrar o pacote de identidade separadamente.

Para remover a extensão de uma instalação de teste:

~~~powershell
Get-AppxPackage PedroVitor.HoloStudio.Explorer | Remove-AppxPackage
~~~

A [documentação do Explorer](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer) descreve a ativação dos comandos.
