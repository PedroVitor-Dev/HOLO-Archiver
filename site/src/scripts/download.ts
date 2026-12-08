// Destaca o sistema do visitante e, no macOS e no Linux, troca o botão principal pela linha
// de comando. Os links já estão no HTML; nada aqui consulta a rede.
import { clientMessages } from '../i18n/client.ts';
import { detectPlatform } from '../lib/releases.ts';

interface AssetData {
  url: string;
  platform: string;
  label: string;
  platformLabel: string;
  arch: string;
  size: string;
  name: string;
  sha256: string | null;
  checksumUrl: string | null;
  notice: string | null;
  requirements: string | null;
}

export function startDownload(): void {
  const root = document.querySelector<HTMLElement>('[data-download]');
  if (!root || root.dataset.started) return;
  root.dataset.started = 'true';
  const platform = detectPlatform(navigator as Navigator & { userAgentData?: { platform?: string; mobile?: boolean } });
  const hint = root.querySelector<HTMLElement>('[data-platform-hint]');
  if (!platform || !hint) return;
  hint.textContent = clientMessages().hints[platform];
  hint.hidden = false;
  if (platform === 'mobile') return;

  root.querySelectorAll<HTMLElement>(`.dl-item[data-platform="${platform}"]`).forEach((item) => {
    item.classList.add('is-yours');
    item.querySelector<HTMLElement>('.dl-yours')?.removeAttribute('hidden');
  });

  const assets = JSON.parse(root.querySelector('[data-assets]')?.textContent || '[]') as AssetData[];
  const asset = assets.find((item) => item.platform === platform);
  const link = root.querySelector<HTMLAnchorElement>('[data-primary-link]');
  if (!asset || !link || link.href === asset.url) return;
  link.href = asset.url;
  link.textContent = asset.label;
  const set = (name: string, value: string | null) => {
    const element = root.querySelector<HTMLElement>(`[data-fact="${name}"]`);
    if (!element) return;
    element.textContent = value ?? '';
    element.hidden = !value;
  };
  set('platform', asset.platformLabel);
  set('arch', asset.arch);
  set('size', asset.size);
  set('name', asset.name);
  set('sha', asset.sha256);
  set('notice', asset.notice);
  set('req', asset.requirements);
  const shaLink = root.querySelector<HTMLAnchorElement>('[data-fact="sha-link"]');
  if (shaLink && asset.checksumUrl) shaLink.href = asset.checksumUrl;
  const shaRow = root.querySelector<HTMLElement>('[data-fact-row="sha"]');
  if (shaRow) shaRow.hidden = !asset.sha256;
}
