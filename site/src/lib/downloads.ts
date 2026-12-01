// Só no build: confere os arquivos de public/downloads e calcula tamanho e SHA-256.
// O npm roda os scripts dentro de site/, então o caminho parte dali.
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { files } from '../data/download.ts';
import type { DownloadFile } from '../data/download.ts';

export interface PublishedFile extends DownloadFile {
  /** Caminho relativo à base do site. */
  href: string;
  size: number;
  sha256: string;
}

let cache: Promise<PublishedFile[]> | null = null;

export function publishedFiles(): Promise<PublishedFile[]> {
  cache ??= Promise.all(
    files.map(async (entry): Promise<PublishedFile | null> => {
      const location = path.resolve(process.cwd(), 'public', 'downloads', entry.file);
      try {
        const bytes = await readFile(location);
        return {
          ...entry,
          href: `downloads/${encodeURIComponent(entry.file)}`,
          size: bytes.length,
          sha256: createHash('sha256').update(bytes).digest('hex'),
        };
      } catch {
        console.warn(`Download: ${entry.file} não está em public/downloads e fica fora do site.`);
        return null;
      }
    }),
  ).then((list) => list.filter((item): item is PublishedFile => item !== null));
  return cache;
}
