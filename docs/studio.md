# HOLO Studio

O protótipo Windows x64 abre arquivos `.holo` pelo seletor, por arrastar e soltar ou passando o caminho na linha de comando. A coluna de entradas mostra arquivos e pastas. Selecione um arquivo para ler até 16 KiB de texto em memória. A busca exata mostra onde cada ocorrência começa e abre a prévia a partir desse byte.

## Compilar e abrir

Na raiz do repositório, com Rust e o .NET Framework 4.8 do Windows:

```powershell
.\studio\build.ps1
.\target\studio\HoloStudio.exe
```

Mantenha `holo.exe` junto de `HoloStudio.exe`. Use Ctrl+O para abrir um arquivo, Enter para repetir a busca e Esc para cancelar uma leitura. O seletor, a lista e a prévia têm nomes de acessibilidade. A interface segue as cores de janela do Windows.

## Integração com Rust

O protótipo usa WPF para entregar primeiro no Windows. O compilador do .NET Framework permitiu validar a interface neste ambiente com o motor Rust real. A escolha evita uma dependência de UI de terceiros nesta entrega. Avalonia permanece uma opção se a distribuição multiplataforma passar a fazer parte do escopo. [SDK desktop e WPF](https://learn.microsoft.com/en-us/dotnet/core/project-sdk/msbuild-props-desktop)

O Studio inicia o `holo.exe` ao lado do aplicativo e exige que `studio-protocol` devolva `1`. A interface v1 consome a saída UTF-8 do `list`, `search` exato e `preview`. O código de saída indica falha, e stderr fornece o diagnóstico ou aviso de busca parcial. A UI consome os dois fluxos enquanto a operação roda. As operações atuais são de leitura e podem ser interrompidas encerrando o subprocesso.

O teste local compilou o executável x64, abriu um contêiner real e validou busca e prévia com Unicode, espaços e aspas. O teste foi seguido de inspeção visual da janela no Windows.

Ainda faltam criação de arquivos, busca semântica na janela, exportação, diagnóstico, reparo, gerenciador de dicionários e instalador para concluir a Etapa 7.
