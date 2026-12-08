# Candidata à versão estável

Cada candidata parte de um commit identificável. A matriz gera um ZIP de CLI para Windows x64 e arquivos tar.gz para Linux x64 e macOS ARM64. O HOLO Studio tem pacote instalável offline para Windows x64. Cada pacote inclui o commit de origem e um arquivo externo `.sha256`. O inventário de componentes e a licença acompanham a distribuição.

Na matriz, cada runner baixa o próprio pacote, valida o SHA-256 e o commit, extrai o executável e usa esse binário para verificar e ler os arquivos trocados. O Studio valida o ZIP, instala, registra a associação opt-in e os comandos do Explorador, reinstala, executa o fluxo offline e os comandos do Explorador e desinstala preservando dados do usuário. A matriz nativa verifica a candidata antes da publicação. O SHA-256 verifica a integridade em relação ao checksum publicado. Assinaturas digitais ainda não foram configuradas.

## Compilar e verificar localmente

Com PowerShell 7 e Rust, use a plataforma nativa e um diretório novo para a saída. No Windows, o Windows PowerShell 5.1 também serve:

```powershell
cargo build --release --locked --bin holo
./release/candidate.ps1 -Action Package -Platform windows -Output target/candidate
$holo = ./release/candidate.ps1 -Action Verify -Platform windows -Output target/candidate
& $holo verify benchmarks/stage9/v1/indexed-v06.holo
./studio/package.ps1
```

A CLI roda com o executável extraído. Para o Studio, extraia o ZIP e siga o [manual](studio.md). O modelo semântico padrão vem incorporado. Um índice incompatível aciona a busca textual quando a consulta semântica não pode prosseguir. Dicionários externos são opcionais na criação. Quando um arquivo depende de um dicionário, preserve seu pacote `.hdict`.

## Publicar uma versão

Uma tag `v*` dispara o workflow `release.yml`. Ele confere que a tag corresponde à versão do `Cargo.toml`, compila e verifica a CLI de Windows, Linux e macOS, gera o instalador gráfico e o ZIP offline do Studio e cria a Release no GitHub com os pacotes, os arquivos `.sha256` e a seção da versão no histórico como notas. Para uma tag que já existe, execute o workflow manualmente pela aba Actions e informe a tag. Uma Release existente recebe os pacotes novos no lugar dos anteriores.

Na preparação local, atualize Cargo.toml, Cargo.lock e a seção da versão em CHANGELOG.md, e escreva `.github/whats-new/<versão>.md` com os destaques em inglês. A Release abre com esse **What's new** e segue com a seção do histórico; sem o arquivo, a publicação falha. Rode benchmarks/components.ps1 para atualizar o inventário e valide os pacotes com os binários extraídos. Crie a tag anotada no commit verificado. Quando main e a tag chegam ao GitHub, a publicação da Release dispara o workflow do site. O site atualiza os links depois de conferir os arquivos públicos e seus checksums. [Pipeline do site](../site/README.md)

## Critérios de bloqueio

Perda silenciosa, escrita fora do destino, incompatibilidade de leitura ou falha de recuperação em um cenário anunciado bloqueiam a candidata. A promoção também exige que os próprios pacotes passem em seus runners nativos. Verifique o [contrato de leitura](release-format.md) e os [limites medidos](stage-8-quality.md) ao revisar mudanças.

Para uma correção, registre o sintoma, a versão, o sistema, o comando e uma reprodução sem dados privados. Adicione um teste de regressão para o comportamento suportado, preserve a leitura de arquivos válidos e gere novos artefatos do commit corrigido. Reexecute a matriz e revise os checksums antes da promoção. [Registro de problemas](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues) · [Relato privado de falhas de segurança quando habilitado](https://github.com/PedroVitor-Dev/HOLO-Archiver/security)
