# Pacote MSIX para a Microsoft Store

O `studio/store/package.ps1` gera um pacote MSIX do HOLO Studio com os mesmos arquivos do `HOLO-Studio-Setup.exe`: o Studio, o motor `holo.exe`, a extensão do Explorador, os componentes de jogos e a documentação. O motor, a extensão e os componentes vêm do ZIP offline da versão publicada, sem recompilar. Só o `HoloStudio.exe` é compilado, a partir do commit da versão, porque a cópia empacotada deixa as atualizações para a Store. A Store assina o pacote no envio, então ele sai sem assinatura.

## Identidade do Partner Center

Antes do primeiro envio, reserve o nome do aplicativo no Partner Center. Em **Gerenciamento de produtos > Identidade do produto** aparecem os três valores que o pacote precisa repetir exatamente:

| Partner Center | Parâmetro do script |
| --- | --- |
| `Package/Identity/Name` | `-Name` |
| `Package/Identity/Publisher` | `-Publisher`, no formato `CN=…` |
| `Package/Properties/PublisherDisplayName` | `-PublisherDisplayName` |
| Nome reservado do aplicativo | `-DisplayName` |

Sem esses valores, o script usa uma identidade local, que serve para conferir o pacote mas é recusada pela Store.

## Gerar o pacote

Requer o Windows SDK, que traz o `MakeAppx.exe` e o `MakePri.exe`. Extraia o `HOLO-Studio-Windows-x64-offline.zip` da versão e confira o SHA-256 publicado ao lado dele. O checkout precisa conter o commit da versão, gravado no arquivo `COMMIT` do ZIP. O script recusa o pacote se o motor ou a extensão do Explorador mudaram desde então.

```powershell
.\studio\store\package.ps1 -Release .\HOLO-Studio-Windows-x64-offline `
    -Name 'NOME.DO.PARTNER.CENTER' -Publisher 'CN=XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX' `
    -PublisherDisplayName 'Nome do editor' -DisplayName 'Nome reservado do aplicativo'
```

O resultado fica em `target\store\HOLO-Studio-<versão>.0-x64.msix`. A versão vem do `Cargo.toml`, com o quarto número em zero, que a Store reserva. Cada envio precisa de uma versão maior que a anterior. O parâmetro `-Languages` define os idiomas declarados, que por padrão são os oito do Studio. O Partner Center pede uma descrição da loja para cada um.

## O que muda na versão da Store

- O Studio reconhece que roda de um pacote e não procura versões no GitHub. Os comandos de atualização somem do menu **Ajuda**, e as atualizações chegam pela Store.
- Os arquivos `.holo` abrem no Studio. O menu de contexto clássico oferece **Extrair aqui**, **Extrair para nova pasta** e **Montar como unidade**. Para RAR, ZIP, 7Z e GZ, oferece **Extrair aqui com HOLO** e **Extrair com HOLO para nova pasta**. No pacote, esses comandos aparecem soltos no menu, não dentro do submenu **HOLO** do instalador.
- No Windows 11, o menu principal ganha **Adicionar para o arquivo…** e **Adicionar para .holo**, pela mesma extensão do instalador.
- Arrastar uma pasta para um `.holo` no Explorador, para adicionar um snapshot, não está no pacote. O comando continua disponível dentro do Studio.
- Montar como unidade continua exigindo o WinFsp, instalado à parte.
- O pacote declara a capacidade restrita `runFullTrust`, comum a aplicativos Win32. O Partner Center pede uma justificativa, por exemplo: o HOLO Studio é um aplicativo desktop Win32 que lê e grava arquivos escolhidos pelo usuário e executa o próprio motor de linha de comando.

## Política de privacidade

O Partner Center pede o endereço da política de privacidade. Use <https://pedrovitor-dev.github.io/HOLO-Archiver/privacy/>, publicada pelo site nos oito idiomas. Ela descreve o que o programa acessa na internet: a consulta de atualizações ao GitHub, que a versão da Store não faz, e a busca opcional de capas de jogos. Atualize a página antes de mudar qualquer uma dessas conexões.

## Antes de enviar

O pacote passa na validação de manifesto do `MakeAppx`, mas ainda não foi instalado nem passou pelo Windows App Certification Kit. Os dois testes instalam o pacote. Por isso, rode o kit numa máquina virtual ou num perfil de testes, e não no perfil em que o HOLO Studio já está instalado. Lá, confira a abertura de um `.holo`, os comandos do Explorador, a extração e a recompilação de jogos.

A recompilação de Game Boy Advance e Nintendo 64 usa ROMs fornecidas pelo usuário. Na certificação, descreva esse fluxo nas notas para os testadores, porque a política da Store trata com cuidado aplicativos ligados a emulação.
