# Como contribuir

Obrigado pelo interesse no HOLO Archiver! Este guia mostra por onde começar, como preparar o ambiente e o que um pull request precisa ter para ser aceito. Na dúvida, abra uma issue ou pergunte nas [Discussões](https://github.com/PedroVitor-Dev/HOLO-Archiver/discussions). Ninguém precisa saber tudo para ajudar.

Ao participar, você concorda com o [código de conduta](CODE_OF_CONDUCT.md).

## Sumário

- [Formas de ajudar](#formas-de-ajudar)
- [Antes de começar](#antes-de-começar)
- [Preparar o ambiente](#preparar-o-ambiente)
- [Mapa do repositório](#mapa-do-repositório)
- [Fluxo de um pull request](#fluxo-de-um-pull-request)
- [Validar alterações](#validar-alterações)
- [Padrões do projeto](#padrões-do-projeto)
- [Mudanças no formato](#mudanças-no-formato)
- [Medições de compactação e desempenho](#medições-de-compactação-e-desempenho)
- [Etiquetas das issues](#etiquetas-das-issues)
- [Licença das contribuições](#licença-das-contribuições)

## Formas de ajudar

**Sem programar**
- **Teste com dados reais.** Compacte pastas do seu dia a dia e [registre o resultado](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues/new?template=resultado-compactacao.yml) com tamanho, tempo e comparação com outro arquivador. Diga só o tipo de conteúdo, nunca dados pessoais.
- **Relate defeitos.** Use o [modelo de defeito](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues/new?template=defeito.yml), com os passos para reproduzir, a versão (`holo --version`) e o sistema.
- **Sugira melhorias.** O [modelo de ideia](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues/new?template=ideia.yml) pede o problema antes da solução.
- **Melhore a documentação.** Corrija erros, explique melhor um passo ou traduza um guia para o inglês.

**Com código**
- **Motor em Rust** (`src/`): codecs, roteamento, delta, recuperação, desempenho e portabilidade.
- **HOLO Studio em C# e WPF** (`studio/`): interface, acessibilidade, prévias e integração com o Explorador.
- **Testes e automação** (`tests/`, `.github/workflows/`): casos de dano, fixtures e cobertura de plataformas.

## Antes de começar

- Procure uma issue existente antes de abrir outra. As marcadas com [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue) são boas para começar.
- Comente na issue que vai trabalhar nela, para ninguém repetir o esforço.
- Para mudanças grandes, como um codec novo, uma alteração de formato ou uma tela nova, descreva a proposta numa issue e espere um retorno antes de escrever muito código.
- Correções pequenas, como de digitação, links ou mensagens, podem ir direto para um pull request.

## Preparar o ambiente

**Motor e CLI (Windows, Linux ou macOS)**

1. Instale o [Rust](https://rustup.rs) estável e o Git.
2. Faça um fork e clone o repositório.
3. Compile e rode os testes:

```sh
cargo build --locked --release
cargo test --release --locked
```

A primeira compilação baixa as dependências. Depois disso, o `holo` funciona offline.

**HOLO Studio (somente Windows)**

O Studio usa WPF no .NET Framework 4.8 e compila com o `csc.exe` que já vem com o Windows. O Visual Studio é opcional para o Studio. Para compilar a extensão nativa do Explorer incluída nos pacotes, instale o Visual Studio C++ Build Tools e o Windows SDK. Use `studio/package.ps1 -SkipExplorerDrop` para gerar um pacote de desenvolvimento sem a extensão. [Extensão do Explorer](studio/explorer-command/README.md)

```powershell
./studio/build.ps1        # compila o motor e o Studio em target/studio
./studio/package.ps1      # gera o ZIP offline e o HOLO-Studio-Setup.exe
```

O código C# deve compilar em C# 5: sem interpolação `$""`, sem `?.` e sem `await` dentro de `catch`. Avisos são tratados como erros. [Compilar, testar e empacotar](docs/studio.md#compilar-testar-e-empacotar)

## Mapa do repositório

| Pasta | Conteúdo |
| --- | --- |
| `src/` | Motor e CLI em Rust. O formato nativo fica em `src/archive/`. Os adaptadores externos ficam em `src/compat/`. [Onde fica o código](docs/architecture.md#onde-fica-o-código) |
| `tests/` | Testes de integração da CLI e dos arquivos de referência. |
| `studio/` | HOLO Studio, instalador gráfico (`studio/setup/`) e scripts de build e teste. |
| `benchmarks/` | Corpus congelados, fixtures de compatibilidade e resultados. |
| `release/` | Scripts que empacotam e verificam a CLI de cada plataforma. |
| `site/` | Site de apresentação e download, publicado no GitHub Pages. [Site](site/README.md) |
| `docs/` | Manuais, especificações, decisões e medições. |

## Fluxo de um pull request

1. Crie um branch a partir do `main` com um nome descritivo, como `fix/extract-long-paths`.
2. Faça commits pequenos e focados. Cada commit deve compilar e passar nos testes.
3. Rode as [validações](#validar-alterações) da área que você mudou.
4. Atualize a documentação e o [histórico](CHANGELOG.md), na seção **Não lançado** quando a mudança afetar quem usa o HOLO. Crie a seção se necessário.
5. Abra o pull request e preencha o modelo. Explique o problema, a solução e como você testou.
6. Responda à revisão com novos commits. O mantenedor faz o merge e decide quando lançar uma versão.

## Validar alterações

**Toda mudança no Rust:**

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked
```

A integração contínua repete essas verificações no Windows x64, no Linux x64 e no macOS ARM64. Cada plataforma gera arquivos que as outras duas verificam e restauram byte a byte. [Workflow](.github/workflows/stage5-compatibility.yml)

**Mudanças no Studio**, a partir de um build em `target/studio`:

```powershell
$work = Join-Path $env:TEMP "holo-smoke-$(Get-Random)"
./studio/explorer-smoke.ps1 -Executable target/studio/HoloStudio.exe -Work $work
```

O workflow [HOLO Studio Windows](.github/workflows/studio-windows.yml) também instala, registra e desinstala o Studio. Esses passos mexem na instalação real do usuário; rode-os só numa máquina de teste.

**Mudanças em recuperação:** rode também a matriz de danos da [especificação v0.3](docs/format-v0.3.md) e confira o resultado com `holo verify`, `holo heal` e `holo salvage`.

**Mudanças no site**, dentro de `site/` e com Node.js 22.18 ou mais novo:

```powershell
npm ci
npm run build
npm run preview -- --port 4322
npm run qa -- http://localhost:4322/
```

O `npm run qa` usa o Edge ou o Chrome instalado para percorrer a demonstração, o roadmap, o menu do celular e o download em 1440, 768 e 360 px. [Validação do site](site/README.md#validação)

## Padrões do projeto

- **Commits em inglês, no padrão [Conventional Commits](https://www.conventionalcommits.org/pt-br/)**: `feat:`, `fix:`, `docs:`, `perf:`, `test:`, `ci:` e `chore:`. Exemplo: `fix: keep both files when extract-here finds a name`.
- **Código e comentários em inglês.** Documentação, mensagens do Studio e textos da CLI voltados ao usuário ficam em português do Brasil.
- **Textos diretos e verificáveis.** Não prometa no produto nem na documentação vantagens que as medições não confirmam.
- **Nunca substitua dados do usuário.** Saídas novas passam por uma pasta temporária e só são publicadas quando completas e verificadas.
- **Sem rede por padrão.** O motor não faz conexões. O Studio só consulta o GitHub para procurar atualizações e busca capas de jogos, as duas opcionais e sem enviar arquivos do usuário. Outra funcionalidade online exige discussão e uma decisão registrada antes. [ADR-010](docs/decisions.md#adr-010--atualizações-pelo-github)
- **Dependências novas** precisam de licença compatível com a AGPL-3.0 e de registro em [componentes e licenças](docs/components.md).

## Mudanças no formato

O formato `.holo` é um contrato: arquivos gravados hoje precisam abrir nas próximas versões da série 1.x. [Contrato de compatibilidade](docs/release-format.md)

- Nunca altere o significado de bytes de um formato publicado. Um layout novo recebe uma versão nova de formato, lida ao lado das anteriores.
- Atualize a especificação, os arquivos de referência em `benchmarks/stage9` e os testes de `tests/release_fixtures.rs`.
- Registre a escolha no [registro de decisões](docs/decisions.md), com as alternativas, o motivo e as condições para rever a decisão.

## Medições de compactação e desempenho

Resultados só são comparáveis com o mesmo protocolo. Registre:

- o corpus e o sistema;
- o perfil e o nível de proteção usados;
- a versão e o preset do comparador, como `rar a -m5 -rr10%`;
- o tamanho final, o tempo de compactação e de extração, e a memória;
- a confirmação de que os bytes restaurados são idênticos aos originais.

A linha de base e as metas estão em [Desempenho contra o RAR](docs/desempenho-contra-rar.md) e no [roadmap](docs/roadmap.md).

## Etiquetas das issues

| Etiqueta | Uso |
| --- | --- |
| `good first issue` | Tarefa pequena e bem descrita, boa para a primeira contribuição. |
| `help wanted` | O mantenedor gostaria de ajuda da comunidade nesta tarefa. |
| `bug` | Algo não funciona como documentado. |
| `enhancement` | Melhoria ou recurso novo. |
| `documentation` | Manuais, guias e especificações. |
| `question` | Dúvida de uso; as Discussões costumam ser um lugar melhor. |

## Licença das contribuições

O HOLO Archiver é distribuído sob a [AGPL-3.0-only](LICENSE). Ao enviar uma contribuição, você concorda que ela seja distribuída sob a mesma licença e declara que tem o direito de enviá-la. Não copie código de projetos com licença incompatível. Um exemplo é o código-fonte do UnRAR, cuja licença proíbe recriar o algoritmo de compactação do RAR.
