// Utilidades do navegador e de formatação, sem dependência do Node.
import type { Platform } from '../data/download.ts';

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

export function formatBytes(bytes: number): string {
  const units = ['bytes', 'KB', 'MB', 'GB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  const number = value.toLocaleString('pt-BR', { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${number} ${units[unit]}`;
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return '';
  return new Intl.DateTimeFormat('pt-BR', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' }).format(
    new Date(`${iso.slice(0, 10)}T12:00:00Z`),
  );
}
