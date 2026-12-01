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
  title: string;
  description: string;
  /** Menor número = opção principal do sistema. */
  priority: number;
  /** Aviso publicado na documentação do projeto. */
  notice?: string;
}

export const assetRules: AssetRule[] = [
  {
    id: 'studio-setup',
    match: /^HOLO-Studio-Setup\.exe$/i,
    platform: 'windows',
    arch: 'x64',
    kind: 'installer',
    title: 'HOLO Studio',
    description: 'Instalador com assistente. Instala por usuário, sem pedir administrador.',
    priority: 0,
    notice:
      'O instalador ainda não tem assinatura digital, então o SmartScreen pode mostrar “O Windows protegeu o computador”. Confira o SHA-256 e escolha Mais informações e depois Executar assim mesmo.',
  },
  {
    id: 'studio-zip',
    match: /^HOLO-Studio-Windows-x64-offline\.zip$/i,
    platform: 'windows',
    arch: 'x64',
    kind: 'portable',
    title: 'HOLO Studio em ZIP',
    description: 'Instalação sem assistente, pelo script setup.ps1.',
    priority: 1,
  },
  {
    id: 'cli-windows',
    match: /^holo-windows-.+\.zip$/i,
    platform: 'windows',
    arch: 'x64',
    kind: 'cli',
    title: 'Linha de comando',
    description: 'O executável holo, para usar no terminal.',
    priority: 2,
  },
  {
    id: 'cli-linux',
    match: /^holo-linux-.+\.tar\.gz$/i,
    platform: 'linux',
    arch: 'x64',
    kind: 'cli',
    title: 'Linha de comando',
    description: 'O executável holo, para usar no terminal.',
    priority: 0,
  },
  {
    id: 'cli-macos-arm',
    match: /^holo-macos-arm-.+\.tar\.gz$/i,
    platform: 'macos',
    arch: 'Apple Silicon',
    kind: 'cli',
    title: 'Linha de comando',
    description: 'O executável holo, para usar no terminal.',
    priority: 0,
  },
];

export const checksumSuffix = '.sha256';

export const platformLabels: Record<Platform, string> = {
  windows: 'Windows',
  linux: 'Linux',
  macos: 'macOS',
};

// Requisitos publicados no README e em docs/studio.md. Só aparecem quando há download.
export const requirements: Partial<Record<Platform, string>> = {
  windows: 'Windows 10 ou 11 x64. O Studio usa o .NET Framework 4.8, que já vem com o sistema.',
};

export const platformHints: Record<Platform | 'mobile', string> = {
  windows: 'O botão principal é o instalador do HOLO Studio, feito para o seu sistema.',
  macos: 'O HOLO Studio existe só para Windows. No macOS, use a linha de comando.',
  linux: 'O HOLO Studio existe só para Windows. No Linux, use a linha de comando.',
  mobile: 'O HOLO roda no computador. Abra esta página no Windows, no Linux ou no macOS para baixar.',
};
