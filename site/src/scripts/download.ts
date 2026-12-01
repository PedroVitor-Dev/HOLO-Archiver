// Mostra uma dica de acordo com o sistema do visitante. O link de download já está no HTML.
import { platformHints } from '../data/download.ts';
import { detectPlatform } from '../lib/platform.ts';

export function startDownload(): void {
  const hint = document.querySelector<HTMLElement>('[data-download] [data-platform-hint]');
  if (!hint) return;
  const platform = detectPlatform(navigator as Navigator & { userAgentData?: { platform?: string; mobile?: boolean } });
  if (!platform) return;
  hint.textContent = platformHints[platform];
  hint.hidden = false;
  hint.dataset.platform = platform;
}
