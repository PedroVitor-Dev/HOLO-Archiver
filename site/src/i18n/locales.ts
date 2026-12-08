// Idiomas do site. A ordem segue o número total de falantes (Ethnologue 2025).
// O português fica na raiz e serve de alternativa quando o idioma do navegador não é suportado.
// A mesma regra de escolha vale para o Studio, o menu do Explorador e a CLI (docs/i18n.md).

export interface Locale {
  /** Etiqueta BCP 47 usada em lang, hreflang e nos arquivos de mensagens. */
  code: string;
  /** Pasta da rota. Vazia para o idioma padrão, publicado na raiz. */
  path: string;
  /** Nome do idioma escrito nele mesmo, para o seletor. */
  name: string;
  dir: 'ltr' | 'rtl';
  /** Valor de og:locale. */
  og: string;
}

export const locales = [
  { code: 'en', path: 'en', name: 'English', dir: 'ltr', og: 'en_US' },
  { code: 'zh-Hans', path: 'zh', name: '简体中文', dir: 'ltr', og: 'zh_CN' },
  { code: 'hi', path: 'hi', name: 'हिन्दी', dir: 'ltr', og: 'hi_IN' },
  { code: 'es', path: 'es', name: 'Español', dir: 'ltr', og: 'es_ES' },
  { code: 'ar', path: 'ar', name: 'العربية', dir: 'rtl', og: 'ar_AR' },
  { code: 'fr', path: 'fr', name: 'Français', dir: 'ltr', og: 'fr_FR' },
  { code: 'bn', path: 'bn', name: 'বাংলা', dir: 'ltr', og: 'bn_BD' },
  { code: 'pt-BR', path: '', name: 'Português', dir: 'ltr', og: 'pt_BR' },
] as const satisfies readonly Locale[];

export type LocaleCode = (typeof locales)[number]['code'];

export const defaultLocale: LocaleCode = 'pt-BR';

/** Chave do localStorage com a escolha do visitante, que vale mais que o idioma do navegador. */
export const storageKey = 'holo-lang';

export function localeInfo(code: string): Locale {
  return locales.find((locale) => locale.code === code) ?? locales.find((locale) => locale.code === defaultLocale)!;
}

/**
 * Escolhe o primeiro idioma suportado de uma lista de preferências (como navigator.languages).
 * Compara só o idioma principal. O chinês tradicional (zh-Hant, zh-TW, zh-HK, zh-MO) não é
 * suportado, então passa para a próxima preferência. Sem nenhum suportado, devolve o português.
 */
export function matchLocale(preferences: readonly string[]): LocaleCode {
  for (const raw of preferences) {
    const tag = raw.trim().toLowerCase().replace(/_/g, '-');
    const [language] = tag.split('-');
    if (language === 'zh') {
      if (/^zh-(hant|tw|hk|mo)\b/.test(tag)) continue;
      return 'zh-Hans';
    }
    if (language === 'pt') return 'pt-BR';
    const found = locales.find((locale) => locale.code === language);
    if (found) return found.code;
  }
  return defaultLocale;
}

/** Endereço da página de um idioma, a partir do caminho base do site. */
export function localeHref(base: string, code: string): string {
  const root = base.replace(/\/?$/, '/');
  const { path } = localeInfo(code);
  return path ? `${root}${path}/` : root;
}
