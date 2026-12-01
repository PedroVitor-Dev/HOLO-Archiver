// Gera os arquivos fictícios da demonstração em public/demo:
//   orla.jpg               foto em tons de cinza de uma orla com calçadão de ondas
//   timelapse.webm         6 s de pôr do sol, quadros VP8 tirados de WebP com perdas
//   timelapse-poster.jpg   primeiro quadro do vídeo
//
//   node scripts/make-demo-assets.ts
//
// Não precisa de ffmpeg: cada quadro sai do sharp como WebP com perdas, cujo fluxo VP8
// entra direto num contêiner WebM montado aqui.
import { mkdir, writeFile } from 'node:fs/promises';
import sharp from 'sharp';

const outDir = new URL('../public/demo/', import.meta.url);

function gray(value: number): string {
  const v = Math.max(0, Math.min(255, Math.round(value)));
  return `rgb(${v},${v},${v})`;
}

function sine(x0: number, x1: number, y: number, amp: number, wave: number, phase: number): string {
  const points: string[] = [];
  for (let x = x0; x <= x1; x += 6) {
    points.push(`${x.toFixed(1)},${(y + Math.sin((x / wave) * Math.PI * 2 + phase) * amp).toFixed(1)}`);
  }
  return points.join(' L');
}

/** Cena da orla. t vai de 0 (tarde) a 1 (sol abaixo do horizonte). */
function scene(w: number, h: number, t: number, seed: number): string {
  const horizon = h * 0.55;
  const shore = h * 0.74;
  const sunX = w * (0.66 - 0.08 * t);
  const sunY = h * (0.2 + 0.4 * t);
  const light = 1 - 0.55 * t;
  const parts: string[] = [];

  parts.push(`<defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="${gray(150 * light + 20)}"/>
      <stop offset="1" stop-color="${gray(238 * light + 12)}"/>
    </linearGradient>
    <radialGradient id="sun" cx="${sunX}" cy="${sunY}" r="${w * 0.32}" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#fff" stop-opacity="${0.95 - 0.35 * t}"/>
      <stop offset="0.08" stop-color="#fff" stop-opacity="${0.55 - 0.2 * t}"/>
      <stop offset="1" stop-color="#fff" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="sea" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="${gray(150 * light + 10)}"/>
      <stop offset="1" stop-color="${gray(70 * light + 8)}"/>
    </linearGradient>
    <filter id="soft" x="-20%" y="-50%" width="140%" height="200%"><feGaussianBlur stdDeviation="${w * 0.012}"/></filter>
    <filter id="grain"><feTurbulence type="fractalNoise" baseFrequency="0.85" numOctaves="2" seed="${seed}"/><feColorMatrix type="saturate" values="0"/></filter>
    <clipPath id="above"><rect width="${w}" height="${horizon}"/></clipPath>
  </defs>`);

  parts.push(`<rect width="${w}" height="${h}" fill="url(#sky)"/>`);
  parts.push(`<rect width="${w}" height="${horizon}" fill="url(#sun)" clip-path="url(#above)"/>`);
  parts.push(`<circle cx="${sunX}" cy="${sunY}" r="${w * 0.028}" fill="#fff" fill-opacity="${0.95 - 0.25 * t}" clip-path="url(#above)"/>`);

  // Nuvens que atravessam o quadro.
  const clouds = [
    [0.1, 0.16, 1.0, 0.18],
    [0.42, 0.1, 0.7, 0.12],
    [0.78, 0.24, 1.2, 0.22],
    [0.3, 0.3, 0.8, 0.16],
  ];
  for (const [bx, by, scale, speed] of clouds) {
    const span = w * 1.4;
    const x = ((bx * w + speed * t * w * 1.6) % span) - w * 0.2;
    const y = by * h;
    parts.push(
      `<g filter="url(#soft)" fill="${gray(250 * light)}" fill-opacity="${0.55 - 0.2 * t}">` +
        `<ellipse cx="${x}" cy="${y}" rx="${w * 0.09 * scale}" ry="${h * 0.025 * scale}"/>` +
        `<ellipse cx="${x + w * 0.05 * scale}" cy="${y - h * 0.012}" rx="${w * 0.06 * scale}" ry="${h * 0.022 * scale}"/>` +
        `</g>`,
    );
  }

  // Morros à esquerda, como na entrada de uma baía.
  parts.push(
    `<path d="M0 ${horizon} L0 ${h * 0.38} C ${w * 0.06} ${h * 0.33}, ${w * 0.1} ${h * 0.3}, ${w * 0.14} ${h * 0.36} C ${w * 0.18} ${h * 0.42}, ${w * 0.22} ${h * 0.44}, ${w * 0.3} ${h * 0.5} L ${w * 0.36} ${horizon} Z" fill="${gray(70 * light + 12)}"/>`,
    `<path d="M${w * 0.2} ${horizon} C ${w * 0.24} ${h * 0.47}, ${w * 0.28} ${h * 0.45}, ${w * 0.32} ${h * 0.49} C ${w * 0.36} ${h * 0.52}, ${w * 0.42} ${h * 0.53}, ${w * 0.47} ${horizon} Z" fill="${gray(95 * light + 14)}"/>`,
  );

  // Mar com o reflexo do sol.
  parts.push(`<rect y="${horizon}" width="${w}" height="${shore - horizon}" fill="url(#sea)"/>`);
  for (let i = 0; i < 46; i += 1) {
    const k = i / 46;
    const y = horizon + (shore - horizon) * k ** 1.3;
    const jitter = Math.sin(i * 12.9898 + t * 18) * 0.5 + 0.5;
    const half = w * (0.015 + 0.09 * k) * (0.6 + jitter * 0.6);
    const x = sunX + Math.sin(i * 3.1 + t * 9) * w * 0.02;
    const alpha = (0.7 - 0.45 * t) * (1 - k * 0.6);
    parts.push(`<rect x="${(x - half).toFixed(1)}" y="${y.toFixed(1)}" width="${(half * 2).toFixed(1)}" height="${(1 + k * 2).toFixed(1)}" fill="#fff" fill-opacity="${alpha.toFixed(3)}"/>`);
  }

  // Espuma na beira da praia.
  parts.push(`<path d="M0 ${shore} L${sine(0, w, shore - 3, 2.5, w * 0.16, t * 8)} L${w} ${shore + 4} L0 ${shore + 4} Z" fill="${gray(235 * light + 10)}"/>`);

  // Calçadão de ondas em pedra portuguesa, em perspectiva.
  const rows = 11;
  for (let k = 0; k < rows; k += 1) {
    const a = k / rows;
    const b = (k + 1) / rows;
    const y0 = shore + 4 + (h - shore - 4) * a ** 1.5;
    const y1 = shore + 4 + (h - shore - 4) * b ** 1.5;
    const amp0 = 1.5 + 9 * a;
    const amp1 = 1.5 + 9 * b;
    const wave0 = w * (0.08 + 0.16 * a);
    const wave1 = w * (0.08 + 0.16 * b);
    const top = sine(-10, w + 10, y0, amp0, wave0, 0);
    const bottomPoints: string[] = [];
    for (let x = w + 10; x >= -10; x -= 6) {
      bottomPoints.push(`${x.toFixed(1)},${(y1 + Math.sin((x / wave1) * Math.PI * 2) * amp1).toFixed(1)}`);
    }
    const shade = k % 2 === 0 ? gray(24 + 20 * light) : gray(215 * light + 30);
    parts.push(`<path d="M${top} L${bottomPoints.join(' L')} Z" fill="${shade}"/>`);
  }

  parts.push(`<rect width="${w}" height="${h}" filter="url(#grain)" opacity="0.09"/>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${parts.join('')}</svg>`;
}

// WebM mínimo: cabeçalho EBML, uma trilha V_VP8 e um cluster com SimpleBlocks.

function element(id: number[], payload: Buffer): Buffer {
  const size = Buffer.alloc(8);
  size[0] = 0x01;
  size.writeUIntBE(payload.length, 2, 6);
  return Buffer.concat([Buffer.from(id), size, payload]);
}

function uint(id: number[], value: number): Buffer {
  let hex = value.toString(16);
  if (hex.length % 2) hex = `0${hex}`;
  return element(id, Buffer.from(hex, 'hex'));
}

function text(id: number[], value: string): Buffer {
  return element(id, Buffer.from(value, 'ascii'));
}

function float(id: number[], value: number): Buffer {
  const payload = Buffer.alloc(8);
  payload.writeDoubleBE(value);
  return element(id, payload);
}

/** Tira o fluxo VP8 de um WebP com perdas. */
function vp8FromWebp(webp: Buffer): Buffer {
  if (webp.toString('ascii', 0, 4) !== 'RIFF' || webp.toString('ascii', 8, 12) !== 'WEBP') {
    throw new Error('o sharp não devolveu um WebP');
  }
  let offset = 12;
  while (offset + 8 <= webp.length) {
    const fourcc = webp.toString('ascii', offset, offset + 4);
    const size = webp.readUInt32LE(offset + 4);
    if (fourcc === 'VP8 ') return webp.subarray(offset + 8, offset + 8 + size);
    offset += 8 + size + (size % 2);
  }
  throw new Error('WebP sem fluxo VP8 com perdas');
}

function webm(frames: Buffer[], width: number, height: number, fps: number): Buffer {
  const frameMs = 1000 / fps;
  const header = element(
    [0x1a, 0x45, 0xdf, 0xa3],
    Buffer.concat([
      uint([0x42, 0x86], 1),
      uint([0x42, 0xf7], 1),
      uint([0x42, 0xf2], 4),
      uint([0x42, 0xf3], 8),
      text([0x42, 0x82], 'webm'),
      uint([0x42, 0x87], 2),
      uint([0x42, 0x85], 2),
    ]),
  );
  const info = element(
    [0x15, 0x49, 0xa9, 0x66],
    Buffer.concat([
      uint([0x2a, 0xd7, 0xb1], 1_000_000),
      float([0x44, 0x89], frames.length * frameMs),
      text([0x4d, 0x80], 'holo-site'),
      text([0x57, 0x41], 'holo-site'),
    ]),
  );
  const tracks = element(
    [0x16, 0x54, 0xae, 0x6b],
    element(
      [0xae],
      Buffer.concat([
        uint([0xd7], 1),
        uint([0x73, 0xc5], 1),
        uint([0x9c], 0),
        text([0x22, 0xb5, 0x9c], 'und'),
        text([0x86], 'V_VP8'),
        uint([0x83], 1),
        uint([0x23, 0xe3, 0x83], Math.round(frameMs * 1_000_000)),
        element([0xe0], Buffer.concat([uint([0xb0], width), uint([0xba], height)])),
      ]),
    ),
  );
  const blocks = frames.map((frame, index) => {
    const head = Buffer.alloc(4);
    head[0] = 0x81;
    head.writeInt16BE(Math.round(index * frameMs), 1);
    head[3] = 0x80;
    return element([0xa3], Buffer.concat([head, frame]));
  });
  const cluster = element([0x1f, 0x43, 0xb6, 0x75], Buffer.concat([uint([0xe7], 0), ...blocks]));
  const segment = element([0x18, 0x53, 0x80, 0x67], Buffer.concat([info, tracks, cluster]));
  return Buffer.concat([header, segment]);
}

async function main(): Promise<void> {
  await mkdir(outDir, { recursive: true });

  const photo = await sharp(Buffer.from(scene(1200, 800, 0.3, 7)))
    .grayscale()
    .jpeg({ quality: 78, mozjpeg: true })
    .toBuffer();
  await writeFile(new URL('orla.jpg', outDir), photo);

  const width = 480;
  const height = 320;
  const fps = 12;
  const count = fps * 6;
  const frames: Buffer[] = [];
  for (let i = 0; i < count; i += 1) {
    const svg = scene(width, height, 0.15 + (0.8 * i) / (count - 1), 11 + (i % 4));
    const webp = await sharp(Buffer.from(svg))
      .grayscale()
      .flatten({ background: '#000000' })
      .webp({ quality: 62, effort: 4, smartSubsample: false })
      .toBuffer();
    frames.push(vp8FromWebp(webp));
    if (i === 0) {
      const poster = await sharp(Buffer.from(svg)).grayscale().jpeg({ quality: 80, mozjpeg: true }).toBuffer();
      await writeFile(new URL('timelapse-poster.jpg', outDir), poster);
    }
  }
  const video = webm(frames, width, height, fps);
  await writeFile(new URL('timelapse.webm', outDir), video);
  console.log(
    `orla.jpg ${Math.round(photo.length / 1024)} KB, timelapse.webm ${Math.round(video.length / 1024)} KB em ${count} quadros`,
  );
}

await main();
