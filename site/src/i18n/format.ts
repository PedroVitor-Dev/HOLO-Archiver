// Formatação compartilhada entre o build e o navegador. Os textos usam {nome} para valores
// e objetos { one, other, ... } para plurais, escolhidos por Intl.PluralRules.

export type Plural = Partial<Record<Intl.LDMLPluralRule, string>> & { other: string };
export type Vars = Record<string, string | number>;

export function fill(template: string, vars: Vars = {}): string {
  return template.replace(/\{(\w+)\}/g, (match, name: string) => (name in vars ? String(vars[name]) : match));
}

export function plural(locale: string, count: number, forms: Plural, vars: Vars = {}): string {
  const rule = new Intl.PluralRules(locale).select(count);
  return fill(forms[rule] ?? forms.other, { count: formatNumber(locale, count), ...vars });
}

/** Divide um texto em partes, trocando cada {nome} pelo valor dado, que pode ser um nó do DOM. */
export function parts<T>(template: string, vars: Record<string, T>): (string | T)[] {
  const out: (string | T)[] = [];
  let last = 0;
  for (const match of template.matchAll(/\{(\w+)\}/g)) {
    if (!(match[1] in vars)) continue;
    if (match.index > last) out.push(template.slice(last, match.index));
    out.push(vars[match[1]]);
    last = match.index + match[0].length;
  }
  if (last < template.length) out.push(template.slice(last));
  return out;
}

export function formatNumber(locale: string, value: number, digits?: number): string {
  return value.toLocaleString(locale, digits === undefined ? {} : { minimumFractionDigits: digits, maximumFractionDigits: digits });
}

export function formatMB(locale: string, value: number): string {
  return `${formatNumber(locale, value, 1)} MB`;
}
