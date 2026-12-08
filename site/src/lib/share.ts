// Imagem de compartilhamento de cada idioma. A fonte Archivo só cobre a escrita latina, então
// chinês, hindi, árabe e bengali usam a imagem em inglês até haver uma fonte com essas escritas.
export const shareLocales = ['pt-BR', 'en', 'es', 'fr'] as const;

export function shareImageFile(code: string): string {
  if (code === 'pt-BR') return 'og.png';
  return `og-${(shareLocales as readonly string[]).includes(code) ? code : 'en'}.png`;
}
