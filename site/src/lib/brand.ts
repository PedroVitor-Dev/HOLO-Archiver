// Gera favicons e a imagem de compartilhamento a partir da logo original, no build.
// A logo fica em assets/logo/, na raiz do repositório, e nunca é redesenhada: só recortada
// e redimensionada. O npm roda os scripts dentro de site/, então o caminho parte dali.
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import opentype from 'opentype.js';
import sharp from 'sharp';

const root = process.cwd();
export const logoWhitePath = path.resolve(root, '../assets/logo/Logo branco SF.png');

let cachedLogo: Promise<Buffer> | null = null;

/** Logo branca sem as margens transparentes do arquivo original. */
export function trimmedLogo(): Promise<Buffer> {
  cachedLogo ??= sharp(logoWhitePath).trim().png().toBuffer();
  return cachedLogo;
}

/** Logo branca centralizada num quadrado preto. */
export async function logoTile(size: number, options: { radius?: number; scale?: number } = {}): Promise<Buffer> {
  const { radius = 0, scale = 0.72 } = options;
  const logo = await sharp(await trimmedLogo())
    .resize({ height: Math.round(size * scale), width: Math.round(size * scale), fit: 'inside' })
    .toBuffer();
  const meta = await sharp(logo).metadata();
  const tile = Buffer.from(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}"><rect width="${size}" height="${size}" rx="${radius}" fill="#000"/></svg>`,
  );
  return sharp(tile)
    .composite([
      {
        input: logo,
        left: Math.round((size - (meta.width ?? 0)) / 2),
        top: Math.round((size - (meta.height ?? 0)) / 2),
      },
    ])
    .png()
    .toBuffer();
}

type Font = ReturnType<typeof opentype.parse>;
const fonts = new Map<number, Promise<Font>>();

function archivo(weight: 500 | 700 | 800): Promise<Font> {
  let font = fonts.get(weight);
  if (!font) {
    const file = path.resolve(root, `node_modules/@fontsource/archivo/files/archivo-latin-${weight}-normal.woff`);
    font = readFile(file).then((buffer) =>
      opentype.parse(buffer.buffer.slice(buffer.byteOffset, buffer.byteOffset + buffer.byteLength)),
    );
    fonts.set(weight, font);
  }
  return font;
}

/** Texto em Archivo convertido em contorno SVG, letra a letra, com kerning. */
export async function textPath(
  text: string,
  x: number,
  y: number,
  size: number,
  weight: 500 | 700 | 800,
  tracking = 0,
): Promise<string> {
  const font = await archivo(weight);
  const scale = size / font.unitsPerEm;
  let cursor = x;
  let previous: ReturnType<Font['charToGlyph']> | null = null;
  let data = '';
  for (const char of text) {
    const glyph = font.charToGlyph(char);
    if (previous) cursor += font.getKerningValue(previous, glyph) * scale;
    data += glyph.getPath(cursor, y, size).toPathData(2);
    cursor += (glyph.advanceWidth ?? 0) * scale + tracking * size;
    previous = glyph;
  }
  return data;
}

function random(seed: number): () => number {
  let value = seed;
  return () => {
    value = (value * 16807) % 2147483647;
    return (value - 1) / 2147483646;
  };
}

/** Imagem de 1200 por 630 para links compartilhados. */
export async function shareImage(): Promise<Buffer> {
  const width = 1200;
  const height = 630;
  const cx = 880;
  const cy = 318;
  const r = 218;
  const next = random(42);
  const dots: string[] = [];
  for (let i = 0; i < 150; i += 1) {
    const angle = next() * Math.PI * 2;
    const distance = Math.sqrt(next()) * r * 0.86;
    const size = 0.7 + next() * 1.8;
    const alpha = 0.25 + next() * 0.7;
    dots.push(
      `<circle cx="${(cx + Math.cos(angle) * distance).toFixed(1)}" cy="${(cy + Math.sin(angle) * distance * 0.96).toFixed(1)}" r="${size.toFixed(2)}" fill="#fff" fill-opacity="${alpha.toFixed(2)}"/>`,
    );
  }
  const [title1, title2, title3, sub1, sub2, word] = await Promise.all([
    textPath('Compacte.', 96, 268, 96, 800, -0.02),
    textPath('Abra.', 96, 360, 96, 800, -0.02),
    textPath('Encontre.', 96, 452, 96, 800, -0.02),
    textPath('Crie arquivos .holo e visualize o', 96, 532, 27, 500),
    textPath('conteúdo antes de extrair.', 96, 568, 27, 500),
    textPath('HOLO Archiver', 160, 120, 30, 700),
  ]);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
    <defs>
      <radialGradient id="body" cx="0.44" cy="0.4" r="0.62">
        <stop offset="0" stop-color="#3a3a3c" stop-opacity="0.55"/>
        <stop offset="0.72" stop-color="#0d0d0e" stop-opacity="0.85"/>
        <stop offset="0.93" stop-color="#2a2a2b" stop-opacity="0.9"/>
        <stop offset="1" stop-color="#e8e8e8" stop-opacity="0.75"/>
      </radialGradient>
      <linearGradient id="softbox" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#fff" stop-opacity="0.55"/>
        <stop offset="1" stop-color="#fff" stop-opacity="0"/>
      </linearGradient>
      <radialGradient id="floor" cx="0.5" cy="0.5" r="0.5">
        <stop offset="0" stop-color="#fff" stop-opacity="0.12"/>
        <stop offset="1" stop-color="#fff" stop-opacity="0"/>
      </radialGradient>
      <clipPath id="ball"><circle cx="${cx}" cy="${cy}" r="${r}"/></clipPath>
      <filter id="blur"><feGaussianBlur stdDeviation="6"/></filter>
    </defs>
    <rect width="${width}" height="${height}" fill="#000"/>
    <ellipse cx="${cx}" cy="${cy + r + 34}" rx="${r * 0.9}" ry="16" fill="url(#floor)"/>
    <circle cx="${cx}" cy="${cy}" r="${r}" fill="url(#body)"/>
    <g clip-path="url(#ball)">${dots.join('')}
      <rect x="${cx - r * 0.72}" y="${cy - r * 0.86}" width="${r * 0.62}" height="${r * 0.34}" rx="${r * 0.12}" fill="url(#softbox)" transform="rotate(-24 ${cx - r * 0.4} ${cy - r * 0.7})" filter="url(#blur)"/>
    </g>
    <circle cx="${cx}" cy="${cy}" r="${r - 0.75}" fill="none" stroke="#fff" stroke-opacity="0.45" stroke-width="1.5"/>
    <path d="${title1}${title2}${title3}" fill="#fff"/>
    <path d="${sub1}${sub2}" fill="#9a9a9a"/>
    <path d="${word}" fill="#fff"/>
  </svg>`;
  const logo = await sharp(await trimmedLogo()).resize({ height: 58 }).toBuffer();
  return sharp(Buffer.from(svg))
    .composite([{ input: logo, left: 96, top: 76 }])
    .png({ compressionLevel: 9 })
    .toBuffer();
}
