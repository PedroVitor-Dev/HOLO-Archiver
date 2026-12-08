import type { APIRoute, GetStaticPaths } from 'astro';
import { messages } from '../i18n/index.ts';
import { logoTile, shareImage, trimmedLogo } from '../lib/brand.ts';
import { shareImageFile, shareLocales } from '../lib/share.ts';

const images: Record<string, () => Promise<Buffer>> = {
  // Logo branca recortada, sem redesenho, para o cabeçalho e o rodapé.
  'logo-mark': trimmedLogo,
  'favicon-32': () => logoTile(32, { radius: 6, scale: 0.78 }),
  'favicon-64': () => logoTile(64, { radius: 12, scale: 0.78 }),
  'apple-touch-icon': () => logoTile(180, { scale: 0.62 }),
  'icon-512': () => logoTile(512, { scale: 0.6 }),
};
for (const code of shareLocales) {
  images[shareImageFile(code).replace(/\.png$/, '')] = () => shareImage(messages(code).share);
}

export const getStaticPaths: GetStaticPaths = () => Object.keys(images).map((icon) => ({ params: { icon } }));

export const GET: APIRoute = async ({ params }) => {
  const make = images[params.icon ?? ''];
  if (!make) return new Response(null, { status: 404 });
  const body = await make();
  return new Response(new Uint8Array(body), { headers: { 'Content-Type': 'image/png' } });
};
