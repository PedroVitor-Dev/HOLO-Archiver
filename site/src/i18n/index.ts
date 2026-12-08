// Mensagens de cada idioma, lidas no build. Os arquivos ficam em src/i18n/messages/ e podem ser
// atualizados sem mexer no código. Uma chave ausente usa o texto em português.
import ar from './messages/ar.json';
import bn from './messages/bn.json';
import en from './messages/en.json';
import es from './messages/es.json';
import fr from './messages/fr.json';
import hi from './messages/hi.json';
import ptBR from './messages/pt-BR.json';
import zhHans from './messages/zh-Hans.json';
import { defaultLocale, localeInfo } from './locales.ts';
import type { LocaleCode } from './locales.ts';

export type Messages = typeof ptBR;

const sources: Record<LocaleCode, unknown> = {
  en,
  'zh-Hans': zhHans,
  hi,
  es,
  ar,
  fr,
  bn,
  'pt-BR': ptBR,
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Completa a tradução com o texto de origem onde faltar uma chave. */
function merge(source: unknown, translated: unknown): unknown {
  // Plurais ({ one, other, ... }) mudam de forma entre idiomas: o árabe usa seis, o chinês uma.
  if (isRecord(source) && typeof source.other === 'string') {
    return isRecord(translated) && typeof translated.other === 'string' ? translated : source;
  }
  if (isRecord(source)) {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(source)) out[key] = merge(source[key], isRecord(translated) ? translated[key] : undefined);
    return out;
  }
  if (Array.isArray(source)) {
    if (!Array.isArray(translated) || translated.length !== source.length) return source;
    return source.map((item, index) => merge(item, translated[index]));
  }
  return typeof translated === typeof source ? translated : source;
}

const cache = new Map<string, Messages>();

export function messages(code: string): Messages {
  const locale = localeInfo(code).code as LocaleCode;
  let found = cache.get(locale);
  if (!found) {
    found = (locale === defaultLocale ? ptBR : merge(ptBR, sources[locale])) as Messages;
    cache.set(locale, found);
  }
  return found;
}

/** Diz se o arquivo de um idioma ainda espera revisão de um falante nativo. */
export function pendingReview(code: string): boolean {
  const source = sources[localeInfo(code).code as LocaleCode] as { _meta?: { review?: string } };
  return source?._meta?.review === 'pending';
}

/** Parte das mensagens que os scripts do navegador usam. Vai embutida na página em JSON. */
export function clientMessages(code: string) {
  const m = messages(code);
  return {
    locale: localeInfo(code).code,
    demo: m.demo,
    roadmap: { items: m.roadmap.items },
    scenes: m.scenes,
    hints: m.download.hints,
  };
}

export type ClientMessages = ReturnType<typeof clientMessages>;
