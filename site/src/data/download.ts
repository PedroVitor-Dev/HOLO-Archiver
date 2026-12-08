// Regras para reconhecer os arquivos publicados nas releases do GitHub.
// O script scripts/sync-releases.ts aplica estas regras no build. Os ZIPs automáticos
// de código-fonte não aparecem nos assets e nunca são exibidos.

export type Platform = 'windows' | 'linux' | 'macos';
export type AssetKind = 'installer' | 'portable' | 'cli';

export interface AssetRule {
  id: string;
  /** Comparada com o nome do arquivo publicado. */
  match: RegExp;
  platform: Platform;
  arch: string;
  kind: AssetKind;
  /** Chave dos textos em download.assets das mensagens. */
  text: 'studio-setup' | 'studio-zip' | 'cli';
  /** Menor número = opção principal do sistema. */
  priority: number;
}

export const assetRules: AssetRule[] = [
  {
    id: 'studio-setup',
    match: /^HOLO-Studio-Setup\.exe$/i,
    platform: 'windows',
    arch: 'x64',
    kind: 'installer',
    text: 'studio-setup',
    priority: 0,
  },
  {
    id: 'studio-zip',
    match: /^HOLO-Studio-Windows-x64-offline\.zip$/i,
    platform: 'windows',
    arch: 'x64',
    kind: 'portable',
    text: 'studio-zip',
    priority: 1,
  },
  {
    id: 'cli-windows',
    match: /^holo-windows-.+\.zip$/i,
    platform: 'windows',
    arch: 'x64',
    kind: 'cli',
    text: 'cli',
    priority: 2,
  },
  {
    id: 'cli-linux',
    match: /^holo-linux-.+\.tar\.gz$/i,
    platform: 'linux',
    arch: 'x64',
    kind: 'cli',
    text: 'cli',
    priority: 0,
  },
  {
    id: 'cli-macos-arm',
    match: /^holo-macos-arm-.+\.tar\.gz$/i,
    platform: 'macos',
    arch: 'Apple Silicon',
    kind: 'cli',
    text: 'cli',
    priority: 0,
  },
];

export const checksumSuffix = '.sha256';

export const platformLabels: Record<Platform, string> = {
  windows: 'Windows',
  linux: 'Linux',
  macos: 'macOS',
};

// Requisitos e dicas por sistema ficam nas mensagens, em download.requirements e download.hints.
