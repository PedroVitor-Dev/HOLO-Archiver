# Compatibilidade com arquivos externos

O comando holo compat concentra os adaptadores de formatos externos. O Studio usa a mesma camada para abrir e navegar pelo arquivo, verificar a leitura e extrair tudo ou a seleção. O código fica separado do motor do formato .holo, em src/compat.

## Uso

~~~powershell
holo compat list backup.zip
holo compat test fotos.rar
holo compat extract projeto.tar.gz projeto
holo compat extract-entry material.7z pasta/relatorio.pdf relatorio.pdf

holo compat export zip projeto projeto.zip
holo compat export 7z projeto projeto.7z
holo compat export-split 7z projeto volumes projeto.7z 25M
holo compat test volumes/projeto.7z.001
holo compat extract volumes/projeto.7z.001 restaurado
~~~

O destino da extração e o arquivo exportado devem ser novos. Os volumes ficam juntos em uma nova pasta, que só é publicada depois de o 7-Zip testar todos os volumes. O tamanho aceita bytes ou os sufixos K, M e G em base 1024. Para um limite de 25 MB decimais, use 25000000.

### Decodificadores

- **libarchive** abre os contêineres comuns e fluxos como GZip. O HOLO carrega archiveint.dll da pasta do sistema no Windows e a biblioteca compartilhada do sistema em Linux e macOS. A versão disponível determina os formatos e métodos de compressão. A integração de navegação foi validada no Windows 11. [Formatos do libarchive](https://github.com/libarchive/libarchive/wiki/LibarchiveFormats)
- **7-Zip** é usado para exportar ZIP e 7z e para abrir sequências com extensão .001 ou .r00. Guarde as partes juntas e comece pela primeira. Para escolher o 7-Zip em qualquer comando, use --7z CAMINHO ou configure HOLO_7Z para indicar seu executável. O HOLO também procura o programa instalado na pasta padrão do Windows ou no PATH. A versão completa é necessária para formatos que o executável 7za não inclui. [Formatos do 7-Zip](https://www.7-zip.org/)
- **Senhas.** Adicione --password-stdin e forneça uma linha terminada por quebra de linha pela entrada padrão. O HOLO encaminha a senha pela entrada do decodificador e mantém a senha fora dos argumentos do processo. Para abrir um 7z com cabeçalhos criptografados, combine essa opção com --7z CAMINHO. O Studio ainda não oferece solicitação ou armazenamento de senha.

### O que foi exercitado

| Cenário | Validação no Windows |
| --- | --- |
| ZIP, 7z, RAR5 e TAR.GZ | Listagem, teste e extração com arquivos binários, pasta vazia e nomes com acentos |
| GZip puro | Extração do fluxo e verificação do CRC32 e do tamanho de cada membro |
| TAR.BZ2, TAR.XZ e TAR.ZST | Teste e extração com comparação de bytes |
| ZIP e 7z exportados | Abertura por libarchive e verificação pelo 7-Zip |
| 7z com nomes cifrados | Listagem e extração com a senha via entrada padrão |
| ZIP com ZipCrypto e AES-256 | Teste e extração com a senha via entrada padrão |
| ZIP e 7z com volumes | Leitura a partir de .001 com todas as partes na mesma pasta |
| Caminhos inseguros | Recusa de entradas que saem da pasta de destino e limpeza após a falha |

O test decodifica as entradas e usa as somas de verificação que o formato e o backend disponibilizam. Para GZip, há uma leitura adicional para conferir os CRCs de toda a sequência, inclusive o trecho após o fim lógico de um TAR. A extração por libarchive preserva a data de modificação de arquivos regulares quando fornecida pelo formato. A extração em modo 7-Zip faz uma leitura por entrada e pode ser mais lenta em arquivos sólidos com muitos itens.

### Cobertura a completar

| Item do checklist | Situação |
| --- | --- |
| RAR4, ZIPX, BZip2, XZ, LZMA, LZ4, compress e Zstandard | Reconhecimento depende da biblioteca e do método usado. A matriz de amostras ainda precisa ser validada. |
| ISO/UDF, IMG, DMG, VHD/VHDX, VMDK, VDI, QCOW2, WIM/ESD | Dependem dos decodificadores e da estrutura da imagem. Cada variante precisa de amostra própria. |
| CAB, MSI, NSIS, DEB, RPM, APK, JAR, XPI, EPUB, DOCX, XLSX, ARJ, LZH/LHA, ACE, UUE, CPIO, CHM e XAR | Contêineres ZIP reaproveitam o leitor de ZIP. Instaladores, arquivos de sistema e legados precisam de validação individual. |
| Volumes RAR e HOLO, ZIP nativo dividido .z01 | Leitura RAR encaminhada ao 7-Zip completo quando o cabeçalho identifica volumes. Validação RAR e suporte a volumes HOLO e ZIP .z01 ficam pendentes. |
| Senhas | Leitura de 7z com nomes cifrados e ZIP com ZipCrypto e AES-256 validada. Falta validar RAR com senha, incluir criação cifrada e integrar o cofre do sistema ao Studio. |
| SFX, reparo de ZIP/RAR, trava e edição direta de formatos externos | Pendentes. O reparo nativo e a edição de .holo seguem disponíveis nos seus respectivos fluxos. |
| Metadados e integração com o sistema | Extração de links e itens especiais é recusada. Datas de criação, atributos, permissões Unix, caminhos longos em todos os decodificadores, comentários e ações pós-tarefa precisam de validação ou implementação. Menus Linux/macOS e envio ficam pendentes. |

O Studio inclui formatos candidatos no seletor. Abrir um arquivo dentro do Studio confirma se o decodificador disponível consegue interpretá-lo. Imagens de disco que contêm múltiplas partições ou pacotes com arquivos internos podem exigir abrir um segundo contêiner depois de extrair a primeira camada.
