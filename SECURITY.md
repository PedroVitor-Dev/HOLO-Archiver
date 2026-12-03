# Política de segurança

## Versões com correções

| Versão | Recebe correções de segurança |
| --- | --- |
| 1.2.x (mais recente) | Sim |
| 1.1.x | Sim |
| 1.0.x | Só falhas graves |
| Anteriores à 1.0 | Não. Eram marcos experimentais. |

## Como relatar uma vulnerabilidade

**Não abra uma issue pública.** Use o relato privado do GitHub:

1. Abra a aba [Security](https://github.com/PedroVitor-Dev/HOLO-Archiver/security) do repositório.
2. Clique em **Report a vulnerability**.
3. Descreva a falha, a versão afetada (`holo --version`), o sistema e os passos para reproduzir. Se puder, anexe um arquivo mínimo que demonstre o problema.

Você deve receber uma confirmação em até 7 dias. O mantenedor avalia o impacto, prepara a correção e combina com você a data da divulgação. Quem relatar é creditado no histórico de mudanças, se quiser.

## O que conta como vulnerabilidade

O HOLO abre arquivos que vêm de outras pessoas, então um arquivo malicioso nunca deve conseguir:

- gravar fora da pasta de destino, por exemplo com `..`, caminhos absolutos ou links;
- substituir ou apagar arquivos existentes do usuário;
- executar código ou travar o sistema;
- consumir memória ou disco sem limite, como numa bomba de descompactação;
- fazer o HOLO entregar dados corrompidos como se estivessem íntegros.

Também contam falhas no instalador (`HOLO-Studio-Setup.exe` e `setup.ps1`), no registro dos comandos do Explorador e na leitura de [formatos externos](docs/compatibilidade.md).

## Fora do escopo

- O formato `.holo` não tem criptografia nem assinatura de autoria: qualquer pessoa com o arquivo lê o conteúdo. Isso é uma limitação documentada, não uma vulnerabilidade.
- Danos acima do limite da proteção escolhida. Eles são detectados e relatados, mas não podem ser reconstruídos.
- Falhas que dependem de acesso administrativo prévio à máquina.
