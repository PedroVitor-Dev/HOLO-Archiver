// Endereços e textos gerais do site. Mude aqui links, licença e navegação.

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
};

// Confirmada em LICENSE e em Cargo.toml (license = "AGPL-3.0-only").
export const license = {
  short: 'AGPL-3.0',
  full: 'GNU Affero General Public License v3.0 only',
};

export const meta = {
  title: 'HOLO Archiver: compacte, abra e encontre',
  description:
    'Compactador de código aberto. Crie .holo, abra ZIP, 7z, RAR e TAR.GZ, monte arquivos como unidades virtuais e recupere dados danificados.',
  shareImage: 'og.png',
  themeColor: '#000000',
};

export const nav = [
  { href: '#demo', label: 'Demo' },
  { href: '#recursos', label: 'Recursos' },
  { href: '#jogos', label: 'Jogos' },
  { href: '#roadmap', label: 'Roadmap' },
  { href: '#download', label: 'Download' },
];
