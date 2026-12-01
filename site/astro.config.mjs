// @ts-check
import { defineConfig } from 'astro/config';

// SITE_URL (como https://exemplo.org) gera URLs absolutas para os metadados de
// compartilhamento. SITE_BASE muda o caminho base, como /HOLO-Archiver/ no GitHub Pages.
const site = process.env.SITE_URL || undefined;
const base = process.env.SITE_BASE || '/';

export default defineConfig({
  site,
  base,
  trailingSlash: 'ignore',
  devToolbar: { enabled: false },
  vite: {
    // As capturas do Studio e a logo vêm de docs/images e assets/logo, na raiz do repositório.
    server: { fs: { allow: ['..'] } },
    // O Three.js forma um pedaço de cerca de 550 KB, baixado só quando a esfera aparece.
    build: { chunkSizeWarningLimit: 600 },
  },
});
