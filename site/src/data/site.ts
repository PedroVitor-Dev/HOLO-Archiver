// Endereços e dados gerais do site. Os textos de cada idioma ficam em src/i18n/messages.

export const repoSlug = 'PedroVitor-Dev/HOLO-Archiver';
const repoUrl = `https://github.com/${repoSlug}`;
const blob = `${repoUrl}/blob/main`;

export const links = {
  github: repoUrl,
  releases: `${repoUrl}/releases`,
  license: `${blob}/LICENSE`,
  studioGuide: `${blob}/docs/studio.md`,
  games: `${blob}/docs/REVERSE_ENGINE.md`,
  snapshots: `${blob}/docs/snapshots.md`,
  chameleon: `${blob}/docs/chameleon.md`,
  formats: `${blob}/docs/compatibilidade.md`,
  incrementalFormat: `${blob}/docs/format-v0.8.md`,
  cliManual: `${blob}/docs/cli.md`,
  roadmapDoc: `${blob}/docs/roadmap.md`,
  performance: `${blob}/docs/desempenho-contra-rar.md#entrega-4--contêiner-07-na-cli`,
  format: `${blob}/docs/format-v0.7.md`,
  security: `${blob}/SECURITY.md`,
  contributing: `${blob}/CONTRIBUTING.md`,
  changelog: `${blob}/CHANGELOG.md`,
  docsIndex: `${blob}/docs/README.md`,
};

// Confirmada em LICENSE e em Cargo.toml (license = "AGPL-3.0-only").
export const license = {
  short: 'AGPL-3.0',
  full: 'GNU Affero General Public License v3.0 only',
};

export const meta = {
  shareImage: 'og.png',
  themeColor: '#000000',
};

/**
 * Âncoras da navegação. O rótulo de cada uma vem da chave nav das mensagens. `only` limita a âncora a um
 * idioma: o vídeo de apresentação é dublado em português e só aparece em pt-BR.
 */
export const nav: readonly {
  href: string;
  key: 'demo' | 'video' | 'features' | 'games' | 'roadmap' | 'download';
  only?: string;
}[] = [
  { href: '#demo', key: 'demo' },
  { href: '#video', key: 'video', only: 'pt-BR' },
  { href: '#recursos', key: 'features' },
  { href: '#jogos', key: 'games' },
  { href: '#roadmap', key: 'roadmap' },
  { href: '#download', key: 'download' },
];
