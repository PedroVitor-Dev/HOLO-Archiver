// Forma da esfera em função da pressão. As duas versões da cena, WebGL e HTML/CSS,
// usam estas contas para contar a mesma história.
import type { DemoFileId } from '../../data/demo.ts';

export type Phase = 'loose' | 'compressing' | 'sealed' | 'opening' | 'open' | 'resetting';

export interface DemoView {
  phase: Phase;
  /** Pressão visível, de 0 a 1, já suavizada. */
  pressure: number;
  /** Oscilação amortecida depois de selar, somada ao raio. */
  settle: number;
  /** Agitação das partículas enquanto a pressão muda. */
  agitation: number;
  /** 0: item fora da esfera; 1: item dentro. */
  presence: Record<DemoFileId, number>;
  /** 0: esfera; 1: placa no lugar do painel. */
  flatten: number;
}

export interface DemoRenderer {
  update(view: DemoView): void;
  /** Volta a cena de frente, quando a versão permite girar. */
  reset?(): void;
  destroy(): void;
}

export const clamp = (value: number, min = 0, max = 1) => Math.min(max, Math.max(min, value));

export function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = clamp((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

export const easeInOut = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);
export const easeOut = (t: number) => 1 - (1 - t) ** 3;

/** Raio relativo: a esfera aberta mede 1 e o arquivo selado, 0,44. */
export function radiusScale(pressure: number, settle = 0): number {
  return (1 - 0.56 * easeInOut(clamp(pressure))) * (1 + settle);
}

/** Deformação da membrana: máxima no meio da compressão, nula nas pontas. */
export function wobble(pressure: number): number {
  return Math.sin(Math.PI * clamp(pressure));
}

/** Abertura no alto da esfera: 1 aberta, 0 fechada. Fecha antes de comprimir. */
export function aperture(pressure: number): number {
  return 1 - smoothstep(0, 0.3, pressure);
}

/** Quanto os itens já convergiram para o centro. */
export function convergence(pressure: number): number {
  return smoothstep(0.06, 0.86, pressure);
}

/** Densidade da membrana e das partículas. */
export function density(pressure: number): number {
  return smoothstep(0.05, 1, pressure);
}

/** Direção da abertura por onde os itens entram, em coordenadas da esfera (y para cima). */
export const apertureDir: [number, number, number] = (() => {
  const v = [-0.46, 0.82, 0.34];
  const length = Math.hypot(v[0], v[1], v[2]);
  return [v[0] / length, v[1] / length, v[2] / length];
})();

export const itemBase: Record<DemoFileId, [number, number, number]> = {
  pdf: [-0.44, 0.14, 0.18],
  image: [0.42, 0.3, -0.08],
  video: [0.02, -0.42, 0.26],
};

export interface ItemPose {
  x: number;
  y: number;
  z: number;
  scale: number;
  opacity: number;
}

/** Posição de um item: entra pela abertura, flutua e converge com a pressão. */
export function itemPose(id: DemoFileId, presence: number, pressure: number, time = 0): ItemPose {
  const [bx, by, bz] = itemBase[id];
  const r = radiusScale(pressure);
  const squeeze = 1 - 0.88 * convergence(pressure);
  const bob = Math.sin(time * 0.9 + bx * 6) * 0.025 * (1 - pressure);
  const inside = [bx * r * squeeze, (by + bob) * r * squeeze, bz * r * squeeze];
  const e = easeOut(clamp(presence));
  const start = apertureDir.map((v) => v * 1.85);
  const control = apertureDir.map((v) => v * 0.9 * r);
  const point = [0, 1, 2].map(
    (i) => (1 - e) * (1 - e) * start[i] + 2 * (1 - e) * e * control[i] + e * e * inside[i],
  );
  return {
    x: point[0],
    y: point[1],
    z: point[2],
    scale: (0.6 + 0.4 * e) * (1 - 0.7 * smoothstep(0.2, 0.95, pressure)),
    opacity: smoothstep(0, 0.35, presence) * (1 - smoothstep(0.8, 0.97, pressure)),
  };
}
