<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="Logo do HOLO Archiver" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**Um arquivador aberto que compacta, abre como pasta e se recupera de danos. Funciona sem internet.**

[![Versão](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?label=vers%C3%A3o&color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![Licença AGPL-3.0](https://img.shields.io/badge/licen%C3%A7a-AGPL--3.0-blue)](LICENSE)
[![Qualidade e compatibilidade](https://github.com/PedroVitor-Dev/HOLO-Archiver/actions/workflows/stage5-compatibility.yml/badge.svg)](https://github.com/PedroVitor-Dev/HOLO-Archiver/actions/workflows/stage5-compatibility.yml)
[![HOLO Studio Windows](https://github.com/PedroVitor-Dev/HOLO-Archiver/actions/workflows/studio-windows.yml/badge.svg)](https://github.com/PedroVitor-Dev/HOLO-Archiver/actions/workflows/studio-windows.yml)
![Plataformas](https://img.shields.io/badge/plataformas-Windows%20%7C%20Linux%20%7C%20macOS-555)
![Feito em Rust](https://img.shields.io/badge/motor-Rust-b7410e)

[Site](https://pedrovitor-dev.github.io/HOLO-Archiver/) · [Baixar](#baixar) · [Recompilar jogos](#recompilar-jogos-no-windows) · [Recursos](#por-que-o-holo) · [Como funciona](#como-funciona) · [Documentação](#documentação) · [Como ajudar](#como-ajudar)

[English](README.en.md) · [简体中文](README.zh-Hans.md) · [हिन्दी](README.hi.md) · [Español](README.es.md) · [العربية](README.ar.md) · [Français](README.fr.md) · [বাংলা](README.bn.md) · **Português**

<img src="docs/images/studio-claro.png" alt="HOLO Studio no tema claro, com a lista de arquivos e a prévia de um documento" width="860">

</div>

## Por que o HOLO

Um `.holo` não é só uma caixa fechada. Você navega pelo conteúdo, pesquisa e vê arquivos sem extrair tudo. Quando o disco, o pendrive ou o download estragam parte dos bytes, o HOLO tenta reconstruir o que se perdeu.

| | |
| --- | --- |
| 🛡️ **Recuperação de danos** | Cada grupo de até 2 MiB leva símbolos de reparo RaptorQ. A proteção normal reconstrói cerca de 10% de cada grupo; a alta, cerca de 33%. O índice fica gravado em duas cópias. **Reparar** grava uma cópia sã, e **Resgatar** exporta tudo o que ainda estiver íntegro. |
| ✅ **Integridade verificada** | Cada bloco de um .holo é conferido pelo BLAKE3. O HOLO devolve os bytes exatos do original ou avisa que algo está errado. Nunca entrega um arquivo corrompido como se estivesse certo. |
| 📂 **Abre como uma pasta** | O HOLO Studio mostra o `.holo` com árvore, colunas e prévia de texto, fotos, vídeo e áudio. Ele lê só os blocos de que precisa, sem extrair o arquivo inteiro. |
| 💽 **Monta como unidade** | Abra vídeos, documentos e bancos SQLite direto de uma unidade virtual. No Windows, o Studio usa WinFsp. A CLI permite [editar e salvar alterações incrementais](docs/cli.md#editar-pela-unidade) com WinFsp ou FUSE. |
| 🔎 **Busca dentro do arquivo** | Busca por texto exato e busca semântica offline, por conceitos, com um índice opcional gravado no próprio `.holo`. |
| 🧩 **Compactação adaptativa** | FastCDC e deduplicação, delta entre blocos parecidos, Zstd com dicionários e um codec aritmético com preditor estatístico. O motor escolhe o melhor caminho para cada bloco. |
| 🪟 **Integrado ao Windows** | O submenu **HOLO** do Explorador tem **Adicionar para o arquivo…** e **Adicionar para .holo**. O menu também oferece **Extrair aqui** e **Extrair para nova pasta**. O instalador funciona por usuário. |
| 📦 **Arquivos de outros compactadores** | Abra, navegue, teste e extraia ZIP, 7z, RAR e TAR.GZ no Studio. A CLI também exporta ZIP e 7z, inclusive em volumes. [Formatos e requisitos](docs/compatibilidade.md) |
| 🗂️ **Histórico no mesmo .holo** | Adicione snapshots incrementais e restaure uma versão anterior sem manter uma cópia completa de cada pasta. [Snapshots](docs/snapshots.md) |
| 🔒 **Seu, offline e aberto** | Compactação, montagem e recompilação rodam no computador, e seus arquivos nunca são enviados. O código é aberto sob AGPL-3.0. A internet só é usada, de forma opcional, para procurar atualizações no GitHub e capas de jogos. |

> [!NOTE]
> **Transparência sobre o tamanho.** Hoje o RAR ainda gera arquivos menores na maioria das famílias que medimos. A meta é ficar pelo menos 25% abaixo dele em texto, código e logs, sem desligar a proteção. Os números, o protocolo e os casos em que perdemos ficam públicos em [Desempenho contra o RAR](docs/desempenho-contra-rar.md). Quer ajudar a virar esse jogo? Veja [Como ajudar](#como-ajudar).

## Baixar

No [site do HOLO](https://pedrovitor-dev.github.io/HOLO-Archiver/#download), que destaca o arquivo do seu sistema, ou na [página da versão mais recente](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest):

| Você quer | Baixe |
| --- | --- |
| O aplicativo no Windows | `HOLO-Studio-Setup.exe`. A 1.4.0 inclui as ferramentas de GBA e Nintendo 64 e instala por usuário. [Guia do Studio](docs/studio.md) |
| Instalar sem assistente | `HOLO-Studio-Windows-x64-offline.zip`, com o script `setup.ps1`. |
| A linha de comando | O pacote `holo` para Windows x64, Linux x64 ou macOS com Apple Silicon. [Manual da CLI](docs/cli.md) |
| Os fontes das ferramentas de jogos | `HOLO-Reverse-Sources.zip`, na mesma release dos binários. [Componentes e licenças](docs/components.md) |

Cada arquivo publicado tem um `.sha256` ao lado para conferir o download. O Studio requer Windows 10 ou 11 x64 com .NET Framework 4.8, que já vem com o sistema.

## Recompilar jogos no Windows

Em **Ferramentas → Recompilar jogo…**, abra sua ROM de **Game Boy Advance** ou **Nintendo 64**, confira os dados do cartucho e personalize o menu, a capa e o ícone. O EXE abre com a mesma ROM usada na exportação. Ele oferece remapeamento de teclado e gamepad, FPS, VSync, avanço rápido de 4× com áudio e 12 slots de save state. [Guia de recompilação e atalhos](docs/REVERSE_ENGINE.md#game-boy-advance)

O GBA usa tradução ARM/Thumb e requer um Clang para Windows x64. No N64, o EXE recompila MIPS durante o jogo e oferece proporção 4:3 ou 16:9. Para um port estático de N64, o assistente exporta C com um ELF ou com símbolos da ROM via N64Recomp. [Nintendo 64](docs/REVERSE_ENGINE.md#nintendo-64) · [Próximos consoles](docs/recompiler/ROADMAP.md#prioridade-por-plataforma)

## Uso rápido

**No Windows:** clique com o botão direito numa pasta e escolha **HOLO → Adicionar para .holo**. Para escolher o destino e a proteção, use **Adicionar para o arquivo…**. Para abrir, dê dois cliques no `.holo`. No Windows 11, os comandos ficam em **Mostrar mais opções**.

**Na linha de comando:**

```powershell
holo pack Documentos documentos.holo          # compacta com proteção normal
holo list documentos.holo --long              # lista sem extrair
holo search documentos.holo "nota fiscal"     # busca dentro do arquivo
holo extract documentos.holo relatorio.pdf relatorio.pdf   # extrai um arquivo só
holo verify documentos.holo                   # confere a integridade
holo heal documentos.holo reparado.holo       # grava uma cópia reparada
holo mount documentos.holo                    # Windows: monta como unidade H:
```

A proteção pode ser escolhida com `--protection normal | high | none | chameleon`. O [manual da CLI](docs/cli.md) explica todos os comandos, os códigos de saída e o fluxo de recuperação.

<details>
<summary><b>Compilar a partir do código</b></summary>

Com [Rust](https://rustup.rs) instalado, na raiz do repositório:

```powershell
cargo build --locked --release
cargo run --locked --release -- pack Documentos exemplo.holo
```

O HOLO Studio é compilado no Windows com `./studio/build.ps1`, usando o compilador C# que acompanha o .NET Framework. Os detalhes estão em [Compilar, testar e empacotar](docs/studio.md#compilar-testar-e-empacotar).

</details>

## Como funciona

```mermaid
flowchart LR
    A["Arquivos e pastas"] --> B["FastCDC: blocos pelo conteúdo"]
    B --> C["BLAKE3: blocos repetidos viram um só"]
    C --> D["Roteador: delta, Zstd ou codec aritmético"]
    D --> E["RaptorQ: símbolos de reparo por grupo"]
    E --> F[".holo: dados, paridade e metadados em regiões separadas"]
```

O arquivo é gravado num temporário, sincronizado com o disco e só então renomeado. Uma queda de energia no meio da gravação não deixa um `.holo` pela metade com o nome final. A [arquitetura](docs/architecture.md) descreve o fluxo e o [contrato de compatibilidade](docs/release-format.md) registra quais formatos cada versão lê. A edição montada usa o [formato 0.8](docs/format-v0.8.md) para gravar apenas os grupos alterados.

> [!IMPORTANT]
> A proteção reduz muito o risco de perder dados por dano parcial, mas não substitui backup. Se o arquivo inteiro sumir, o disco morrer ou o dano passar do limite de um grupo, só uma segunda cópia em outro lugar salva os dados.

## Documentação

**Para usar**
- [HOLO Studio](docs/studio.md): janela, atalhos, comandos do Explorador, formatos externos e instalação.
- [Manual da CLI](docs/cli.md): todos os comandos, opções e códigos de saída.
- [Modo Camaleão](docs/chameleon.md): proteção RaptorQ adaptada ao tipo de arquivo.
- [HOLO Reverse Engine](docs/REVERSE_ENGINE.md) para inspeção de jogos e recompilação de rotinas e programas compatíveis.
- [Roteiro do Universal Recompiler](docs/recompiler/ROADMAP.md) com critérios de CPU, runtime e compatibilidade por console.
- [Snapshots incrementais](docs/snapshots.md): como capturar, listar e restaurar versões de uma pasta no mesmo arquivo.
- [Compatibilidade com arquivos externos](docs/compatibilidade.md): formatos, exportação, senhas e volumes.
- [Histórico de mudanças](CHANGELOG.md): o que mudou em cada versão.
- [Idiomas](docs/i18n.md): os oito idiomas do site, da CLI, do HOLO Studio e dos menus dos jogos recompilados, como o idioma é escolhido e como revisar uma tradução.
- [Índice da documentação](docs/README.md), com um resumo em cada idioma.

**Para entender o formato**
- [Arquitetura](docs/architecture.md) e [registro de decisões](docs/decisions.md).
- Especificações: [0.8](docs/format-v0.8.md) (edição incremental), [0.7](docs/format-v0.7.md) (compactação padrão), [0.6](docs/format-v0.6.md), [0.5](docs/format-v0.5.md), [0.4](docs/format-v0.4.md) e [0.3](docs/format-v0.3.md).
- [Contrato de compatibilidade](docs/release-format.md) e [componentes e licenças](docs/components.md).

**Medições e pesquisa**
- [Desempenho contra o RAR](docs/desempenho-contra-rar.md) e [qualidade e desempenho](docs/stage-8-quality.md).
- [Compactação estruturada](docs/structured-compression.md) e [esquemas irregulares e modo sólido](docs/schema-drift-and-solid.md).
- [Viabilidade do modelo próprio](docs/model-evaluation.md), [experimentos](docs/stage-5-experiments.md) e [corpus](docs/stage-5-corpus-results.md) da Etapa 5.

**Para o projeto**
- [Roadmap](docs/roadmap.md) e [candidata à versão estável](docs/release-candidate.md).
- [Site](site/README.md): como rodar, publicar no GitHub Pages e validar a página.

## Como ajudar

O HOLO é feito em público, e há espaço para quem programa e para quem não programa.

| Se você gosta de… | Pode ajudar com… |
| --- | --- |
| **Testar** | Compacte suas pastas reais e [conte o resultado](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues/new?template=resultado-compactacao.yml): tamanho, tempo e comparação com RAR, 7-Zip ou ZIP. Cada caso real orienta o motor. |
| **Achar defeitos** | [Relate um problema](https://github.com/PedroVitor-Dev/HOLO-Archiver/issues/new?template=defeito.yml) com os passos para reproduzir. Um `.holo` que não abre é ouro. |
| **Rust** | Codecs, roteamento, desempenho de pack e unpack, recuperação e portabilidade. |
| **C# e WPF** | HOLO Studio, acessibilidade, prévia de mais formatos e integração com o Explorador. |
| **Escrever** | Documentação, tutoriais e revisão de textos. Se você é falante nativo de inglês, chinês, hindi, espanhol, árabe, francês ou bengali, revise as [traduções automáticas](docs/i18n.md). |
| **Design** | Ícones, telas, temas, o [site](site/README.md) e a experiência de primeiro uso. |

Leia o [guia de contribuição](CONTRIBUTING.md) para preparar o ambiente e abrir o primeiro pull request. Procure as issues marcadas como [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue). Antes de participar, leia o [código de conduta](CODE_OF_CONDUCT.md). Para falhas de segurança, siga a [política de segurança](SECURITY.md) e não abra uma issue pública.

Gostou do projeto? Uma ⭐ no repositório ajuda outras pessoas a encontrá-lo.

## Licença

O HOLO Archiver é software livre sob a [GNU Affero General Public License v3.0 only](LICENSE). Você pode usar, estudar, modificar e redistribuir o programa. Versões modificadas que forem distribuídas, ou oferecidas a outras pessoas por uma rede, devem manter a mesma licença e o código aberto. As versões até a 1.1.2 foram publicadas sob a GPL-3.0-only. Os componentes de terceiros e as respectivas licenças estão em [componentes e licenças](docs/components.md).
