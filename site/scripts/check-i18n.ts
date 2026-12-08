// Confere as mensagens de cada idioma contra o português (src/i18n/messages/pt-BR.json):
// mesmas chaves, mesmo tamanho de listas, os mesmos {valores} em cada texto e plurais com "other".
// Também exige _meta.review: "pending" (tradução automática) ou "reviewed" (revisada por um
// falante nativo). Termina com código 1 se algo não bater.
//
//   node scripts/check-i18n.ts
import { readdir, readFile } from 'node:fs/promises';

const folder = new URL('../src/i18n/messages/', import.meta.url);
const read = async (name: string) => JSON.parse(await readFile(new URL(name, folder), 'utf8')) as unknown;
const source = await read('pt-BR.json');
const problems: string[] = [];
const pending: string[] = [];

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const names = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
const placeholders = (text: string) => names(text).join(',');
const withoutCount = (text: string) => names(text).filter((name) => name !== 'count').join(',');

function compare(file: string, path: string, expected: unknown, actual: unknown) {
  if (actual === undefined) return problems.push(`${file}: falta ${path}`);
  if (isRecord(expected) && typeof expected.other === 'string') {
    if (!isRecord(actual) || typeof actual.other !== 'string') return problems.push(`${file}: ${path} deve ser um plural com "other"`);
    for (const [form, text] of Object.entries(actual)) {
      if (typeof text !== 'string') problems.push(`${file}: ${path}.${form} deve ser texto`);
      // Uma forma de plural pode escrever o número por extenso ("ملف واحد") e omitir {count}.
      else if (withoutCount(text) !== withoutCount(expected.other))
        problems.push(`${file}: ${path}.${form} usa {${placeholders(text)}}, o original usa {${placeholders(expected.other)}}`);
    }
    return;
  }
  if (isRecord(expected)) {
    if (!isRecord(actual)) return problems.push(`${file}: ${path} deve ser um objeto`);
    for (const key of Object.keys(expected)) compare(file, path ? `${path}.${key}` : key, expected[key], actual[key]);
    for (const key of Object.keys(actual)) if (!(key in expected)) problems.push(`${file}: chave a mais ${path ? `${path}.` : ''}${key}`);
    return;
  }
  if (Array.isArray(expected)) {
    if (!Array.isArray(actual) || actual.length !== expected.length)
      return problems.push(`${file}: ${path} deve ser uma lista com ${expected.length} itens`);
    expected.forEach((item, index) => compare(file, `${path}[${index}]`, item, actual[index]));
    return;
  }
  if (typeof expected !== typeof actual) return problems.push(`${file}: ${path} deve ser ${typeof expected}`);
  if (typeof expected === 'string' && placeholders(expected) !== placeholders(actual as string))
    problems.push(`${file}: ${path} usa {${placeholders(actual as string)}}, o original usa {${placeholders(expected)}}`);
  if (typeof actual === 'string' && !actual.trim() && (expected as string).trim()) problems.push(`${file}: ${path} está vazio`);
}

for (const name of (await readdir(folder)).filter((item) => item.endsWith('.json') && item !== 'pt-BR.json').sort()) {
  const messages = await read(name);
  const review = isRecord(messages) && isRecord(messages._meta) ? messages._meta.review : undefined;
  if (review !== 'pending' && review !== 'reviewed') problems.push(`${name}: _meta.review deve ser "pending" ou "reviewed"`);
  if (review === 'pending') pending.push(name.replace(/\.json$/, ''));
  const { _meta: _ignored, ...rest } = isRecord(messages) ? messages : {};
  const { _meta: _source, ...expected } = source as Record<string, unknown>;
  compare(name, '', expected, rest);
}

if (pending.length) console.log(`Pendentes de revisão por falante nativo: ${pending.join(', ')}`);
if (problems.length) {
  for (const problem of problems) console.error(problem);
  process.exit(1);
}
console.log('Mensagens do site completas em todos os idiomas.');
