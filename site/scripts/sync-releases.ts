// Atualiza src/data/releases.json com as releases públicas de PedroVitor-Dev/HOLO-Archiver.
//
//   node scripts/sync-releases.ts                      consulta a API pública do GitHub
//   node scripts/sync-releases.ts --fixture lista.json  usa uma lista salva da API, para testes
//   node scripts/sync-releases.ts --offline            não consulta nada (também com HOLO_SITE_OFFLINE=1)
//
// Um arquivo só entra no manifesto depois de baixar sem autenticação, como para um visitante,
// e o SHA-256 só aparece quando a release publica o .sha256 dele.
// Se a consulta falhar, o manifesto anterior fica como está e o build continua.
import { readFile, writeFile } from 'node:fs/promises';
import { repoSlug } from '../src/data/site.ts';
import { pickReleases } from '../src/lib/releases.ts';
import type {
  GhRelease,
  ManifestReason,
  ManifestState,
  ReleaseAsset,
  ReleaseInfo,
  ReleaseManifest,
} from '../src/lib/releases.ts';

const manifestUrl = new URL('../src/data/releases.json', import.meta.url);
const api = `https://api.github.com/repos/${repoSlug}`;
const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || '';
const userAgent = 'holo-archiver-site';
const argv = process.argv.slice(2);
const fixtureAt = argv.indexOf('--fixture');
const fixturePath = fixtureAt >= 0 ? argv[fixtureAt + 1] : null;
const offline = argv.includes('--offline') || process.env.HOLO_SITE_OFFLINE === '1';

function manifest(
  state: ManifestState,
  reason: ManifestReason,
  source: ReleaseManifest['source'],
  stable: ReleaseInfo | null = null,
  test: ReleaseInfo | null = null,
): ReleaseManifest {
  return { schema: 1, repo: repoSlug, source, checkedAt: null, state, reason, stable, test };
}

async function readPrevious(): Promise<ReleaseManifest | null> {
  try {
    return JSON.parse(await readFile(manifestUrl, 'utf8')) as ReleaseManifest;
  } catch {
    return null;
  }
}

async function getJson(url: string): Promise<{ status: number; body: unknown }> {
  const headers: Record<string, string> = {
    Accept: 'application/vnd.github+json',
    'User-Agent': userAgent,
    'X-GitHub-Api-Version': '2022-11-28',
  };
  // O token só aumenta o limite de consultas à API. Os downloads são conferidos sem ele.
  if (token) headers.Authorization = `Bearer ${token}`;
  const response = await fetch(url, { headers, signal: AbortSignal.timeout(15_000) });
  const body = response.status === 200 ? await response.json() : null;
  return { status: response.status, body };
}

/** Confere se o arquivo baixa sem autenticação, pedindo só o primeiro byte. */
async function downloadsPublicly(url: string): Promise<boolean> {
  try {
    const response = await fetch(url, {
      headers: { Range: 'bytes=0-0', 'User-Agent': userAgent },
      redirect: 'follow',
      signal: AbortSignal.timeout(20_000),
    });
    await response.body?.cancel();
    return response.status === 200 || response.status === 206;
  } catch {
    return false;
  }
}

async function readChecksum(url: string): Promise<string | null> {
  try {
    const response = await fetch(url, {
      headers: { 'User-Agent': userAgent },
      redirect: 'follow',
      signal: AbortSignal.timeout(15_000),
    });
    if (!response.ok) return null;
    const match = /^([a-f0-9]{64})\b/im.exec(await response.text());
    return match ? match[1].toLowerCase() : null;
  } catch {
    return null;
  }
}

async function verify(release: ReleaseInfo | null): Promise<ReleaseInfo | null> {
  if (!release) return null;
  const checked = await Promise.all(
    release.assets.map(async (asset): Promise<ReleaseAsset | null> => {
      if (!(await downloadsPublicly(asset.url))) {
        console.warn(`  ${asset.name}: não baixa sem autenticação, fica de fora.`);
        return null;
      }
      const sha256 = asset.checksumUrl ? await readChecksum(asset.checksumUrl) : null;
      return { ...asset, sha256, checksumUrl: sha256 ? asset.checksumUrl : null };
    }),
  );
  const assets = checked.filter((asset): asset is ReleaseAsset => asset !== null);
  return assets.length ? { ...release, assets } : null;
}

async function fromGithub(): Promise<ReleaseManifest> {
  const repo = await getJson(api);
  const isPrivate = repo.status === 200 && (repo.body as { private?: boolean }).private === true;
  if (repo.status === 404 || isPrivate) {
    console.log(`O repositório ${repoSlug} não está público: download indisponível.`);
    return manifest('unavailable', 'repo-not-public', 'github-api');
  }
  if (repo.status !== 200) throw new Error(`a API respondeu ${repo.status} para o repositório`);

  const releases = await getJson(`${api}/releases?per_page=30`);
  if (releases.status !== 200) throw new Error(`a API respondeu ${releases.status} para as releases`);
  const list = releases.body as GhRelease[];
  if (!list.some((release) => !release.draft)) return manifest('unavailable', 'no-releases', 'github-api');
  const picked = pickReleases(list);
  if (!picked.stable && !picked.test) return manifest('unavailable', 'no-assets', 'github-api');

  const [stable, test] = await Promise.all([verify(picked.stable), verify(picked.test)]);
  if (!stable && !test) return manifest('unavailable', 'assets-not-public', 'github-api');
  return manifest('available', 'ok', 'github-api', stable, test);
}

async function main(): Promise<void> {
  const previous = await readPrevious();
  let next: ReleaseManifest;

  if (fixturePath) {
    const list = JSON.parse(await readFile(fixturePath, 'utf8')) as GhRelease[];
    const { stable, test } = pickReleases(list);
    next =
      stable || test
        ? manifest('available', 'ok', 'fixture', stable, test)
        : manifest('unavailable', 'no-assets', 'fixture');
  } else if (offline) {
    console.log('Releases: consulta desligada, o manifesto atual fica como está.');
    return;
  } else {
    try {
      next = await fromGithub();
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      console.warn(`Releases: a consulta falhou (${reason}).`);
      if (previous) {
        console.warn('Releases: o manifesto anterior fica como está.');
        return;
      }
      next = manifest('unknown', 'api-error', 'github-api');
    }
  }

  const comparable = (value: ReleaseManifest) => JSON.stringify({ ...value, checkedAt: null });
  if (previous && comparable(previous) === comparable(next)) {
    console.log(`Releases: sem mudanças (${next.state}, ${next.reason}).`);
    return;
  }
  next.checkedAt = new Date().toISOString();
  await writeFile(manifestUrl, JSON.stringify(next, null, 2) + '\n');
  console.log(`Releases: manifesto atualizado (${next.state}, ${next.reason}).`);
}

await main();
