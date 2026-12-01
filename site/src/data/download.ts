// Versão oferecida no site. Para publicar uma versão nova:
//   1. Copie o HOLO-Studio-Setup.exe novo para site/public/downloads/, no lugar do anterior.
//   2. Atualize version, date e notes abaixo.
//   3. Rode npm run build. O build confere se o arquivo existe e calcula o tamanho e o SHA-256.
// Sem o arquivo em public/downloads, a seção mostra "Download ainda indisponível".

export type Platform = 'windows' | 'linux' | 'macos';

export const release = {
  version: '1.1.2',
  /** Data da versão, no formato AAAA-MM-DD. */
  date: '2026-11-30',
  /** Marque true para uma versão de teste: o site avisa ao lado do botão. */
  test: false,
  notes: [
    'Compactar com HOLO com vários itens selecionados no Explorador cria um único arquivo com o nome da pasta.',
    'Os comandos de extração do Explorador aceitam vários arquivos .holo de uma vez.',
  ],
};

export interface DownloadFile {
  /** Nome do arquivo dentro de public/downloads. */
  file: string;
  platform: Platform;
  arch: string;
  title: string;
  description: string;
  /** Requisitos publicados na documentação do projeto. */
  requirements?: string;
  notice?: string;
}

export const files: DownloadFile[] = [
  {
    file: 'HOLO-Studio-Setup.exe',
    platform: 'windows',
    arch: 'x64',
    title: 'HOLO Studio',
    description: 'Instalador com assistente. Instala por usuário, sem pedir administrador, e desinstala pela lista de aplicativos do Windows.',
    requirements: 'Windows 10 ou 11 x64. O Studio usa o .NET Framework 4.8, que já vem com o sistema.',
    notice:
      'O instalador ainda não tem assinatura digital, então o SmartScreen pode mostrar “O Windows protegeu o computador”. Confira o SHA-256 e escolha Mais informações e depois Executar assim mesmo.',
  },
];

export const platformLabels: Record<Platform, string> = {
  windows: 'Windows',
  linux: 'Linux',
  macos: 'macOS',
};

export const platformHints: Record<Platform | 'mobile', string> = {
  windows: 'Este é o instalador para o seu sistema.',
  macos: 'O HOLO Studio é feito para Windows 10 e 11. Ainda não há versão para macOS neste site.',
  linux: 'O HOLO Studio é feito para Windows 10 e 11. Ainda não há versão para Linux neste site.',
  mobile: 'O HOLO Studio roda no Windows. Abra esta página no computador para baixar.',
};
