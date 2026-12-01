## O que muda

<!-- Descreva o problema e a solução em poucas frases. Para uma issue, escreva "Closes #número". -->

## Como testei

<!-- Comandos, casos manuais e plataformas. Para compactação ou desempenho, informe o corpus e os números antes e depois. -->

## Checklist

- [ ] `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` e `cargo test --release --locked` passam.
- [ ] Mudanças no Studio: `./studio/build.ps1` compila e `./studio/explorer-smoke.ps1` passa.
- [ ] Mudanças no site: `npm run build` e `npm run qa` passam em `site/`.
- [ ] A documentação e o [histórico](https://github.com/PedroVitor-Dev/HOLO-Archiver/blob/main/CHANGELOG.md), na seção **Não lançado**, foram atualizados se a mudança afeta quem usa o HOLO.
- [ ] Mudanças no formato seguem as regras de [Mudanças no formato](https://github.com/PedroVitor-Dev/HOLO-Archiver/blob/main/CONTRIBUTING.md#mudanças-no-formato).
- [ ] Os commits seguem o padrão Conventional Commits, em inglês.
- [ ] Li o [guia de contribuição](https://github.com/PedroVitor-Dev/HOLO-Archiver/blob/main/CONTRIBUTING.md) e concordo em distribuir esta contribuição sob a AGPL-3.0-only.
