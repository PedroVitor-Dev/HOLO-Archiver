// Lógica compartilhada entre o script de build e a página para ler releases do GitHub.
import { assetRules, checksumSuffix } from '../data/download.ts';
import type { AssetKind, AssetRule, Platform } from '../data/download.ts';

export interface ReleaseAsset {
  name: string;
  url: string;
  size: number;
  ruleId: string;
  platform: Platform;
  arch: string;
  kind: AssetKind;
  sha256: string | null;
  checksumUrl: string | null;
}

export interface ReleaseInfo {
  tag: string;
  version: string;
  name: string;
  /** Pré-release no GitHub ou tag com -rc, -beta e afins. */
  test: boolean;
  publishedAt: string | null;
  url: string;
  assets: ReleaseAsset[];
}

/**
 * available: há pelo menos um arquivo público verificado.
 * unavailable: ficou confirmado que não há build público.
 * unknown: a consulta falhou e não havia dados verificados antes.
 */
export type ManifestState = 'available' | 'unavailable' | 'unknown';
export type ManifestReason =
  | 'ok'
  | 'repo-not-public'
  | 'no-releases'
  | 'no-assets'
  | 'assets-not-public'
  | 'api-error';

export interface ReleaseManifest {
  schema: 1;
  repo: string;
  source: 'github-api' | 'fixture';
  checkedAt: string | null;
  state: ManifestState;
  reason: ManifestReason;
  stable: ReleaseInfo | null;
  test: ReleaseInfo | null;
}

export interface GhAsset {
  name: string;
  browser_download_url: string;
  size: number;
  state?: string;
}

export interface GhRelease {
  tag_name: string;
  name: string | null;
  draft: boolean;
  prerelease: boolean;
  published_at: string | null;
  html_url: string;
  assets: GhAsset[];
}

const platformOrder: Platform[] = ['windows', 'macos', 'linux'];

export function findRule(name: string, rules: AssetRule[] = assetRules): AssetRule | null {
  return rules.find((rule) => rule.match.test(name)) ?? null;
}

export function isTestTag(tag: string): boolean {
  return /-(rc|beta|alpha|pre|preview|dev|test)[.\d]*$/i.test(tag);
}

export function toRelease(gh: GhRelease, rules: AssetRule[] = assetRules): ReleaseInfo {
  const byName = new Map(gh.assets.map((asset) => [asset.name.toLowerCase(), asset]));
  const assets: ReleaseAsset[] = [];
  for (const asset of gh.assets) {
    if (asset.state && asset.state !== 'uploaded') continue;
    if (asset.name.toLowerCase().endsWith(checksumSuffix)) continue;
    const rule = findRule(asset.name, rules);
    if (!rule) continue;
    const checksum = byName.get((asset.name + checksumSuffix).toLowerCase());
    assets.push({
      name: asset.name,
      url: asset.browser_download_url,
      size: asset.size,
      ruleId: rule.id,
      platform: rule.platform,
      arch: rule.arch,
      kind: rule.kind,
      sha256: null,
      checksumUrl: checksum?.browser_download_url ?? null,
    });
  }
  const priority = new Map(rules.map((rule) => [rule.id, rule.priority]));
  assets.sort(
    (a, b) =>
      platformOrder.indexOf(a.platform) - platformOrder.indexOf(b.platform) ||
      (priority.get(a.ruleId) ?? 9) - (priority.get(b.ruleId) ?? 9),
  );
  const version = gh.tag_name.replace(/^v/i, '');
  return {
    tag: gh.tag_name,
    version,
    name: gh.name?.trim() || `HOLO Archiver ${version}`,
    test: gh.prerelease || isTestTag(gh.tag_name),
    publishedAt: gh.published_at,
    url: gh.html_url,
    assets,
  };
}

/** A lista vem do GitHub da mais nova para a mais antiga. */
export function pickReleases(
  list: GhRelease[],
  rules: AssetRule[] = assetRules,
): { stable: ReleaseInfo | null; test: ReleaseInfo | null } {
  let stable: ReleaseInfo | null = null;
  let test: ReleaseInfo | null = null;
  for (const gh of list) {
    if (gh.draft) continue;
    const release = toRelease(gh, rules);
    if (release.assets.length === 0) continue;
    if (release.test) {
      // Só interessa uma versão de teste mais nova que a estável.
      if (!test) test = release;
    } else {
      stable = release;
      break;
    }
  }
  return { stable, test };
}

export type DetectedPlatform = Platform | 'mobile' | null;

interface NavigatorLike {
  userAgent: string;
  platform?: string;
  maxTouchPoints?: number;
  userAgentData?: { platform?: string; mobile?: boolean };
}

export function detectPlatform(nav: NavigatorLike): DetectedPlatform {
  const ua = nav.userAgent || '';
  if (nav.userAgentData?.mobile || /Android|iPhone|iPad|iPod|Mobile/i.test(ua)) return 'mobile';
  const platform = (nav.userAgentData?.platform || nav.platform || '').toLowerCase();
  if (platform.includes('win') || /Windows/i.test(ua)) return 'windows';
  if (platform.includes('mac') || /Macintosh|Mac OS X/i.test(ua)) {
    // O iPadOS se apresenta como Mac, mas tem toque.
    return (nav.maxTouchPoints ?? 0) > 1 ? 'mobile' : 'macos';
  }
  if (platform.includes('linux') || /Linux|X11|CrOS/i.test(ua)) return 'linux';
  return null;
}

export function primaryAsset(release: ReleaseInfo, platform: DetectedPlatform): ReleaseAsset | null {
  const wanted: Platform = platform === 'macos' || platform === 'linux' ? platform : 'windows';
  return release.assets.find((asset) => asset.platform === wanted) ?? release.assets[0] ?? null;
}

export function formatBytes(bytes: number, locale = 'pt-BR'): string {
  const units = ['bytes', 'KB', 'MB', 'GB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  const number = value.toLocaleString(locale, { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${number} ${units[unit]}`;
}

export function formatDate(iso: string | null, locale = 'pt-BR'): string {
  if (!iso) return '';
  return new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' }).format(
    new Date(iso),
  );
}
