// Arquivos fictícios da demonstração da primeira dobra. Os tamanhos são ilustrativos.
// A prévia segue o que o HOLO Studio faz hoje: mostra fotos e toca vídeos no painel,
// e para outros binários, como PDF, exibe só os detalhes. Por isso a prévia de PDF é um conceito.

export type DemoFileId = 'pdf' | 'image' | 'video';

export interface DemoFile {
  id: DemoFileId;
  name: string;
  type: string;
  /** Tamanho original ilustrativo, em MB. */
  sizeMB: number;
  /** Bytes guardados antes da proteção, como a coluna Comprimido do Studio. */
  storedMB: number;
  blake3: string;
  preview: {
    support: 'supported' | 'concept';
    note: string;
  };
}

export const demoFiles: DemoFile[] = [
  {
    id: 'pdf',
    name: 'relatorio.pdf',
    type: 'Documento PDF',
    sizeMB: 2.4,
    storedMB: 2.2,
    blake3: '7f3a91c04be25d8e0c6f4a1b93d7e52a18c06bf4e9d2735a0c81fe6b4d29a7e3',
    preview: {
      support: 'concept',
      note: 'Conceito. O HOLO Studio ainda não mostra PDF: hoje ele exibe tamanho, taxa e BLAKE3 e extrai só este arquivo.',
    },
  },
  {
    id: 'image',
    name: 'orla.jpg',
    type: 'Imagem JPEG',
    sizeMB: 3.1,
    storedMB: 3.1,
    blake3: 'c21d5e88a04f7b36e9d10a2c5f87b4e61d3a09c7e52f8b14a6d93c0e7b25f1d8',
    preview: {
      support: 'supported',
      note: 'Como no HOLO Studio: a foto aparece no painel, sem extrair o arquivo.',
    },
  },
  {
    id: 'video',
    name: 'timelapse.mp4',
    type: 'Vídeo MP4',
    sizeMB: 12.8,
    storedMB: 12.8,
    blake3: '4be7a0d92c15f36e8a7d0b4c91e2f5a63d8c07b1e4f9a2d56c30e8b7f1a49d26',
    preview: {
      support: 'supported',
      note: 'Como no HOLO Studio: o vídeo toca no painel, sem extrair o arquivo.',
    },
  },
];

export const demo = {
  label: 'Demonstração interativa',
  archiveName: 'exemplo.holo',
  /** A proteção normal do formato 0.7 acrescenta cerca de 12% a dados que não comprimem. */
  protectionFactor: 1.12,
  disclaimer: 'Arquivos fictícios incluídos no site. Tamanhos ilustrativos.',
  sizeNote: 'Ilustrativo, com a proteção normal. Foto e vídeo já vêm comprimidos e quase não diminuem.',
};

export function formatMB(value: number): string {
  return `${value.toLocaleString('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} MB`;
}

export function ratio(file: DemoFile): string {
  return `${Math.round((file.storedMB / file.sizeMB) * 100)}%`;
}

export function archiveSize(files: DemoFile[]): string {
  const stored = files.reduce((sum, file) => sum + file.storedMB, 0);
  return formatMB(stored * demo.protectionFactor);
}
