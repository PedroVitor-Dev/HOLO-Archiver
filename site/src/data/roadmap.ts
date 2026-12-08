// Roadmap exibido no site. Mude status e exemplos aqui; os textos de cada idioma ficam em
// src/i18n/messages, nas chaves roadmap e scenes. As cenas leem os dois.
// Todos os arquivos, nomes, tamanhos e percentuais das cenas são fictícios.

export type Status = 'disponivel' | 'parcial' | 'em-desenvolvimento' | 'planejado' | 'pesquisa';

export const statusOrder: Status[] = ['disponivel', 'parcial', 'em-desenvolvimento', 'planejado', 'pesquisa'];

export type SceneId = 'mount' | 'snapshots' | 'p2p' | 'chameleon' | 'search' | 'vault' | 'mcp';

export const roadmap: { id: SceneId; status: Status }[] = [
  { id: 'mount', status: 'disponivel' },
  { id: 'snapshots', status: 'parcial' },
  { id: 'p2p', status: 'planejado' },
  { id: 'chameleon', status: 'em-desenvolvimento' },
  { id: 'search', status: 'parcial' },
  { id: 'vault', status: 'pesquisa' },
  { id: 'mcp', status: 'planejado' },
];

// Dados das cenas. Os nomes de arquivo e os textos vêm das mensagens, por chave.

export type MountFileKey = 'minutes' | 'budget' | 'photo' | 'readme';

export interface MountFile {
  key: MountFileKey;
  /** Tamanho ilustrativo: valor e unidade. */
  size: [number, 'KB' | 'MB'];
  image?: string;
}

export const mountScene = {
  drive: 'H:',
  root: [
    {
      key: 'documents',
      files: [
        { key: 'minutes', size: [3, 'KB'] },
        { key: 'budget', size: [12, 'KB'] },
      ],
    },
    {
      key: 'photos',
      files: [{ key: 'photo', size: [3.1, 'MB'], image: 'demo/orla.jpg' }],
    },
  ] as { key: 'documents' | 'photos'; files: MountFile[] }[],
  rootFiles: [{ key: 'readme', size: [1, 'KB'] }] as MountFile[],
};

export type SnapshotFileState = 'novo' | 'alterado' | 'igual' | 'removido';
export type SnapshotFileKey = 'notes' | 'budget' | 'draft' | 'photo1' | 'photo2' | 'contract';

export const snapshotScene = {
  versions: [
    {
      label: 'v1',
      files: [
        ['notes', 'novo'],
        ['budget', 'novo'],
        ['draft', 'novo'],
      ],
      // n = bloco novo, r = bloco reaproveitado de uma versão anterior
      blocks: 'nnnnnnnnnnnnnnnnnn',
    },
    {
      label: 'v2',
      files: [
        ['notes', 'igual'],
        ['budget', 'alterado'],
        ['draft', 'igual'],
      ],
      blocks: 'rrrrrrnnrrrrrrrrrr',
    },
    {
      label: 'v3',
      files: [
        ['notes', 'alterado'],
        ['budget', 'igual'],
        ['draft', 'igual'],
        ['photo1', 'novo'],
        ['photo2', 'novo'],
      ],
      blocks: 'rnrrrrrrrrrrrrrrrrnnnnnn',
    },
    {
      label: 'v4',
      files: [
        ['notes', 'igual'],
        ['budget', 'igual'],
        ['draft', 'removido'],
        ['photo1', 'igual'],
        ['photo2', 'igual'],
        ['contract', 'novo'],
      ],
      blocks: 'rrrrrrrrrrrrrrrrrrrrnnn',
    },
  ] as { label: string; files: [SnapshotFileKey, SnapshotFileState][]; blocks: string }[],
};

export const p2pScene = {
  blocks: 40,
  /** Duração da transferência completa na cena, em milissegundos. */
  durationMs: 9000,
};

export type ChameleonLevel = 'baixa' | 'normal' | 'alta';
export type ChameleonType = 'documento' | 'foto' | 'video' | 'outro';

export const chameleonScene = {
  // Percentuais de exemplo para cada prioridade.
  levels: [
    { id: 'baixa', percent: 3 },
    { id: 'normal', percent: 10 },
    { id: 'alta', percent: 20 },
  ] as { id: ChameleonLevel; percent: number }[],
  types: [
    { id: 'documento', control: true, level: 'normal' },
    { id: 'foto', control: false, level: 'normal' },
    { id: 'video', control: true, level: 'normal' },
    { id: 'outro', control: false, level: 'baixa' },
  ] as { id: ChameleonType; control: boolean; level: ChameleonLevel }[],
};
