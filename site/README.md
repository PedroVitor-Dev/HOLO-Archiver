# Site do HOLO Archiver

Página de apresentação e download do HOLO Archiver, feita com [Astro](https://astro.build) e TypeScript e publicada no GitHub Pages em <https://pedrovitor-dev.github.io/HOLO-Archiver/>. O JavaScript só carrega nas áreas interativas: a esfera da primeira dobra, as abas do roadmap e a dica de sistema no download. O Three.js baixa sob demanda, quando a esfera chega perto da tela.

## Rodar

Requer Node.js 22.18 ou mais novo. Os comandos rodam dentro de `site/`.

```powershell
npm install
npm run dev        # http://localhost:4321
npm run build      # atualiza as releases, confere os tipos e gera dist/
npm run preview    # serve o dist/ gerado
npm run qa         # valida o site num navegador real (veja abaixo)
```

`SITE_URL` (como `https://pedrovitor-dev.github.io`) gera URLs absolutas para os metadados de compartilhamento. `SITE_BASE` muda o caminho base quando o site não fica na raiz do domínio, como `/HOLO-Archiver/` no GitHub Pages. Sem rede, `npm run build:offline` pula a consulta às releases.

## Publicação no GitHub Pages

O workflow [Site](../.github/workflows/site.yml) compila e publica o site quando algo muda em `site/`, na logo ou nas capturas do `main`, quando uma release é publicada, depois de cada execução bem-sucedida do workflow de release e quando é disparado à mão. Ele define `SITE_URL` e `SITE_BASE` a partir da configuração do Pages.

Na primeira vez, ative o Pages em **Settings > Pages > Build and deployment > Source: GitHub Actions**.

## Download

Os links saem das releases públicas de `PedroVitor-Dev/HOLO-Archiver`. No build, `scripts/sync-releases.ts`:

- reconhece os arquivos pelas regras de `src/data/download.ts` e ignora os ZIPs automáticos de código-fonte;
- só aceita um arquivo depois de baixar o primeiro byte dele sem autenticação, como faria um visitante;
- lê o SHA-256 do `.sha256` publicado ao lado de cada arquivo;
- marca como versão de teste uma pré-release ou uma tag com `-rc`, `-beta` e afins;
- grava o resultado em `src/data/releases.json`, que fica no Git como reserva. Se a consulta falhar, o build usa a última lista conferida. Links e hashes de uma versão nova aparecem quando os arquivos estiverem públicos no GitHub e passarem pela conferência automática.

Sem release pública, a seção mostra "Download ainda indisponível" e um link para acompanhar o projeto. Se a consulta falhar sem nenhuma lista anterior, mostra "Consultar releases no GitHub". Para testar outros cenários, `node scripts/sync-releases.ts --fixture lista.json` usa uma lista salva da API; a página avisa que são dados de teste.

## Onde mudar cada coisa

| Arquivo | Conteúdo |
| --- | --- |
| `src/data/site.ts` | Título, descrição, navegação, licença e links do repositório. |
| `src/data/demo.ts` | Arquivos fictícios da demonstração, tamanhos ilustrativos e textos da prévia. |
| `src/data/roadmap.ts` | Os sete recursos: status, frase de benefício, frase de funcionamento, situação real e dados de cada cena. |
| `src/data/download.ts` | Regras que reconhecem cada arquivo da release, requisitos e avisos. |
| `src/data/benchmarks.ts` | A comparação com o RAR, com o contexto do teste. Atualize junto com `docs/desempenho-contra-rar.md`. |

As animações ficam em `src/scripts/` e leem esses dados, então mudar status, textos e exemplos não exige mexer nelas.

Os status do roadmap são `disponivel`, `parcial`, `em-desenvolvimento`, `planejado` e `pesquisa`. O desenho do anel diz o quanto já existe: cheio, metade, um quarto, contorno e tracejado.

## Logo e capturas

- A logo vem de `../assets/logo/Logo branco SF.png`, sem redesenho. `src/lib/brand.ts` só recorta as margens transparentes e redimensiona. Os favicons, o ícone da Apple, a marca do cabeçalho (`logo-mark.png`) e a imagem de compartilhamento (`og.png`, 1200 por 630) saem de `src/pages/[icon].png.ts` no build. Para trocar a logo, substitua o arquivo em `assets/logo/` e rode o build.
- As capturas do HOLO Studio vêm de `../docs/images/` e são refeitas com `studio/screenshots.ps1`.
- A área **Jogos** também usa uma captura do launcher Nintendo 64 gerado com o cartucho de diagnóstico e a marca do HOLO. O roteiro por console fica na documentação do Reverse Engine.
- Os arquivos fictícios da demonstração (`public/demo/orla.jpg`, `timelapse.webm` e o pôster) saem de `npm run demo-assets`, que não precisa de ffmpeg.

## Versões da cena

- **WebGL**, com a membrana de vidro fumê, as partículas e os três arquivos.
- **HTML e CSS**, mostrada na primeira pintura enquanto o 3D carrega, em aparelhos sem WebGL e para quem prefere movimento reduzido. Para ver essa versão de propósito, abra a página com `?render=css`.

As duas compartilham o estado em `src/scripts/demo/controller.ts`: escolher arquivos, comprimir pelo botão, pelo controle de pressão (teclado incluído) ou segurando a esfera, abrir `exemplo.holo` no painel de prévia e reiniciar com o foco de volta ao primeiro controle.

## Validação

`npm run qa` abre o site no Edge ou no Chrome instalado, sem baixar navegador (`HOLO_QA_BROWSER` aponta outro executável). Com o servidor de desenvolvimento ou o `npm run preview` no ar, passe a URL: `npm run qa -- http://localhost:4322/`.

O script percorre, em 1440, 768 e 360 px, a demonstração do início ao fim, as sete abas do roadmap, o menu do celular e o download, e confere que não há rolagem horizontal nem erros no console. Também baixa o primeiro byte do arquivo do botão principal e compara o SHA-256 da página com o `.sha256` publicado. Depois repete a demonstração com `?render=css`, com movimento reduzido e com o WebGL desligado. As capturas ficam em `qa-output/`, fora do Git.

## Licença

O site faz parte do HOLO Archiver e segue a mesma licença, a [GNU AGPL v3.0 only](../LICENSE). As fontes Archivo e Martian Mono são distribuídas sob a SIL Open Font License 1.1.

## Direção visual

Preto profundo (`#000`), grafite nas superfícies, linhas finas e tipografia branca. Não há cor de destaque: o estado aparece pelo preenchimento e pelo tipo de linha. Títulos e texto usam Archivo, com largura variável; a Martian Mono aparece só em extensões, nomes de arquivo, tamanhos e estados técnicos. As fontes são servidas pelo próprio site, sem chamadas a serviços externos.
