// Link direto do instalador do Windows, tirado do manifesto verificado no build (src/data/releases.json).
// Sem instalador publicado, o botão leva à página de releases do GitHub.
import manifestJson from '../data/releases.json';
import { links } from '../data/site.ts';
import type { ReleaseAsset, ReleaseManifest } from './releases.ts';

const manifest = manifestJson as ReleaseManifest;
const release = manifest.state === 'available' ? (manifest.stable ?? manifest.test) : null;
const asset: ReleaseAsset | null = release?.assets.find((item) => item.kind === 'installer') ?? null;

export const installer = {
  href: asset?.url ?? links.releases,
  /** Falso quando o link é a página de releases, e não o arquivo. */
  direct: !!asset,
  name: asset?.name ?? null,
  size: asset?.size ?? null,
  version: release?.version ?? null,
};
