# Site do HOLO Archiver

Página de apresentação e download do HOLO Archiver, feita com [Astro](https://astro.build) e TypeScript. O JavaScript só carrega nas áreas interativas: a esfera da primeira dobra, as abas do roadmap e a dica de sistema no download. O Three.js baixa sob demanda, quando a esfera chega perto da tela.

## Rodar

Requer Node.js 22.18 ou mais novo. Os comandos rodam dentro de `site/`.

```powershell
npm install
npm run dev        # http://localhost:4321
npm run build      # confere os tipos e gera dist/
npm run preview    # serve o dist/ gerado
npm run qa         # valida o site num navegador real (veja abaixo)
```

`SITE_URL` (como `https://holo.exemplo.com`) gera URLs absolutas para os metadados de compartilhamento. `SITE_BASE` muda o caminho base quando o site não fica na raiz do domínio, como `/holo/`.

## Publicar uma versão nova do instalador

1. Copie o `HOLO-Studio-Setup.exe` novo para `site/public/downloads/`, no lugar do anterior.
2. Em `src/data/download.ts`, atualize `version`, `date` e `notes`. Marque `test: true` para uma versão de teste.
3. Rode `npm run build`.

O build confere se o arquivo existe e calcula o tamanho e o SHA-256 mostrados na página. Também publica `downloads/HOLO-Studio-Setup.exe.sha256` no formato do `sha256sum`. Sem o arquivo, a seção mostra "Download ainda indisponível" e o botão leva à demonstração. O instalador da 1.1.2 que está aqui foi compilado da tag `v1.1.2` com `studio/build.ps1`.

## Onde mudar cada coisa

| Arquivo | Conteúdo |
| --- | --- |
| `src/data/site.ts` | Título, descrição e navegação. |
| `src/data/demo.ts` | Arquivos fictícios da demonstração, tamanhos ilustrativos e textos da prévia. |
| `src/data/roadmap.ts` | Os sete recursos: status, frase de benefício, frase de funcionamento, situação real e dados de cada cena. |
| `src/data/download.ts` | Versão publicada, notas, requisitos e avisos do instalador. |
| `src/data/benchmarks.ts` | O texto sobre o RAR. O site não publica números de bancada que o visitante não possa conferir. |

As animações ficam em `src/scripts/` e leem esses dados, então mudar status, textos e exemplos não exige mexer nelas.

Os status do roadmap são `disponivel`, `parcial`, `em-desenvolvimento`, `planejado` e `pesquisa`. O desenho do anel diz o quanto já existe: cheio, metade, um quarto, contorno e tracejado.

## Logo e capturas

- A logo vem de `../assets/logo/Logo branco SF.png`, sem redesenho. `src/lib/brand.ts` só recorta as margens transparentes e redimensiona. Os favicons, o ícone da Apple, a marca do cabeçalho (`logo-mark.png`) e a imagem de compartilhamento (`og.png`, 1200 por 630) saem de `src/pages/[icon].png.ts` no build. Para trocar a logo, substitua o arquivo em `assets/logo/` e rode o build.
- As capturas do HOLO Studio vêm de `../docs/images/` e são refeitas com `studio/screenshots.ps1`.
- Os arquivos fictícios da demonstração (`public/demo/orla.jpg`, `timelapse.webm` e o pôster) saem de `npm run demo-assets`, que não precisa de ffmpeg.

## Versões da cena

- **WebGL**, com a membrana de vidro fumê, as partículas e os três arquivos.
- **HTML e CSS**, mostrada na primeira pintura enquanto o 3D carrega, em aparelhos sem WebGL e para quem prefere movimento reduzido. Para ver essa versão de propósito, abra a página com `?render=css`.

As duas compartilham o estado em `src/scripts/demo/controller.ts`: escolher arquivos, comprimir pelo botão, pelo controle de pressão (teclado incluído) ou segurando a esfera, abrir `exemplo.holo` no painel de prévia e reiniciar com o foco de volta ao primeiro controle.

## Validação

`npm run qa` abre o site no Edge ou no Chrome instalado, sem baixar navegador (`HOLO_QA_BROWSER` aponta outro executável). Com o servidor de desenvolvimento ou o `npm run preview` no ar, passe a URL: `npm run qa -- http://localhost:4322/`.

O script percorre, em 1440, 768 e 360 px, a demonstração do início ao fim, as sete abas do roadmap, o menu do celular, o download e o `.sha256`, e confere que não há rolagem horizontal nem erros no console. Depois repete a demonstração com `?render=css`, com movimento reduzido e com o WebGL desligado. As capturas ficam em `qa-output/`, fora do Git.

## Direção visual

Preto profundo (`#000`), grafite nas superfícies, linhas finas e tipografia branca. Não há cor de destaque: o estado aparece pelo preenchimento e pelo tipo de linha. Títulos e texto usam Archivo, com largura variável; a Martian Mono aparece só em extensões, nomes de arquivo, tamanhos e estados técnicos. As fontes são servidas pelo próprio site, sem chamadas a serviços externos.
