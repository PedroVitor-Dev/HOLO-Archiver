// Arquivos fictícios da demonstração da primeira dobra. Os tamanhos são ilustrativos.
// A prévia segue o que o HOLO Studio faz hoje: mostra fotos e toca vídeos no painel,
// e para outros binários, como PDF, exibe só os detalhes. Por isso a prévia de PDF é um conceito.
// Nomes, tipos e notas de cada idioma ficam em src/i18n/messages, na chave demo.
import { formatMB } from '../i18n/format.ts';
import type { Messages } from '../i18n/index.ts';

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

const specs: { id: DemoFileId; sizeMB: number; storedMB: number; blake3: string; support: 'supported' | 'concept' }[] = [
  {
    id: 'pdf',
    sizeMB: 2.4,
    storedMB: 2.2,
    blake3: '7f3a91c04be25d8e0c6f4a1b93d7e52a18c06bf4e9d2735a0c81fe6b4d29a7e3',
    support: 'concept',
  },
  {
    id: 'image',
    sizeMB: 3.1,
    storedMB: 3.1,
    blake3: 'c21d5e88a04f7b36e9d10a2c5f87b4e61d3a09c7e52f8b14a6d93c0e7b25f1d8',
    support: 'supported',
  },
  {
    id: 'video',
    sizeMB: 12.8,
    storedMB: 12.8,
    blake3: '4be7a0d92c15f36e8a7d0b4c91e2f5a63d8c07b1e4f9a2d56c30e8b7f1a49d26',
    support: 'supported',
  },
];

export const demoIds: DemoFileId[] = specs.map((spec) => spec.id);

/** A proteção normal do formato 0.7 acrescenta cerca de 12% a dados que não comprimem. */
export const protectionFactor = 1.12;

export function demoFiles(demo: Messages['demo']): DemoFile[] {
  return specs.map((spec) => ({
    id: spec.id,
    name: demo.file[spec.id].name,
    type: demo.file[spec.id].type,
    sizeMB: spec.sizeMB,
    storedMB: spec.storedMB,
    blake3: spec.blake3,
    preview: { support: spec.support, note: demo.file[spec.id].note },
  }));
}

export function ratio(file: DemoFile): string {
  return `${Math.round((file.storedMB / file.sizeMB) * 100)}%`;
}

export function archiveSize(locale: string, files: DemoFile[]): string {
  const stored = files.reduce((sum, file) => sum + file.storedMB, 0);
  return formatMB(locale, stored * protectionFactor);
}
