// Fundo da primeira dobra: um vórtice de névoa em tons de cinza que gira devagar em volta
// do ponto onde a esfera repousa, com estrelas e um arco fino de luz na borda.
// Aqui ficam as medidas e o ritmo; a pintura fica em backdrop-gl.ts, de preferência num worker.
// Sem WebGL, fica o degradê do CSS.
import { anchor } from './demo/anchor.ts';
import type { BackdropGeometry, BackdropState } from './backdrop-gl.ts';

type Update = (state: BackdropState) => void;

let settle: () => void = () => undefined;
/**
 * Resolve quando o fundo terminou de abrir o WebGL (ou desistiu). Na primeira visita, o navegador
 * leva centenas de milissegundos para preparar a GPU; a esfera espera isso acontecer no worker
 * para não pagar o mesmo custo travando a thread principal.
 */
export const gpuReady = new Promise<void>((resolve) => {
  settle = resolve;
});

/** Liga o fundo animado ao herói. */
export function startBackdrop(): void {
  const hero = document.querySelector<HTMLElement>('[data-hero]');
  const host = hero?.querySelector<HTMLElement>('[data-backdrop]');
  const stage = hero?.querySelector<HTMLElement>('[data-stage]');
  const copy = hero?.querySelector<HTMLElement>('.hero-copy');
  const demo = hero?.querySelector<HTMLElement>('[data-demo]');
  if (!hero || !host || !stage || !copy || !demo || !('WebGLRenderingContext' in window)) {
    settle();
    return;
  }
  // Deixa a página pintar primeiro; o fundo entra logo depois, com um esmaecimento.
  requestAnimationFrame(() => setTimeout(() => void setup(hero, host, stage, copy, demo), 0));
}

/** Cria a pintura num worker com OffscreenCanvas ou, sem suporte, na thread principal. */
async function connect(canvas: HTMLCanvasElement): Promise<Update | null> {
  if ('transferControlToOffscreen' in canvas && typeof Worker === 'function') {
    try {
      const offscreen = canvas.transferControlToOffscreen();
      const worker = new Worker(new URL('./backdrop-worker.ts', import.meta.url), { type: 'module' });
      const ok = await new Promise<boolean>((resolve) => {
        worker.onmessage = (event) => resolve(event.data === 'ready');
        worker.onerror = () => resolve(false);
        worker.postMessage({ canvas: offscreen }, [offscreen]);
      });
      if (!ok) {
        worker.terminate();
        return null;
      }
      return (state) => worker.postMessage({ state });
    } catch {
      return null;
    }
  }
  const { createBackdrop } = await import('./backdrop-gl.ts');
  return createBackdrop(canvas);
}

async function setup(hero: HTMLElement, host: HTMLElement, stage: HTMLElement, copy: HTMLElement, demo: HTMLElement) {
  const canvas = document.createElement('canvas');
  canvas.className = 'hero-backdrop-gl';
  canvas.setAttribute('aria-hidden', 'true');
  const update = await connect(canvas);
  settle();
  if (!update) return;

  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
  // A névoa é macia: meia resolução basta e poupa a GPU.
  let scale = 1;
  let width = 1;
  let height = 1;
  const box = { stageLeft: 0, stageTop: 0, stageW: 1, stageH: 1, copyRight: 0 };

  const measure = () => {
    const rect = host.getBoundingClientRect();
    const stageRect = stage.getBoundingClientRect();
    const copyRect = copy.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    scale = dpr * (rect.width < 700 ? 0.75 : 0.6);
    width = Math.max(1, Math.round(rect.width * scale));
    height = Math.max(1, Math.round(rect.height * scale));
    box.stageLeft = stageRect.left - rect.left;
    box.stageTop = stageRect.top - rect.top;
    box.stageW = stageRect.width;
    box.stageH = stageRect.height;
    // Em uma coluna, o texto fica acima do palco e não precisa do esmaecimento lateral.
    box.copyRight = copyRect.bottom <= stageRect.top + 1 ? 0 : copyRect.right - rect.left;
  };

  const geometry = (): BackdropGeometry => {
    const unit = box.stageH * scale;
    const cyTop = (box.stageTop + anchor.floorY * box.stageH) * scale;
    const orbTop = (box.stageTop + anchor.orbY * box.stageH) * scale;
    // Uma estrela por célula de 22 px de CSS, com o ponto de 1 a 2 px.
    const cell = 22 * scale;
    return {
      width,
      height,
      cx: (box.stageLeft + anchor.floorX * box.stageW) * scale,
      cy: height - cyTop,
      // A esfera em unidades do palco, relativa ao centro do vórtice.
      orbY: (cyTop - orbTop) / unit,
      orbR: anchor.orbR,
      unit,
      tilt: Math.min(anchor.tilt, 0.3),
      fadeX: box.copyRight * scale,
      starCell: cell,
      starSharp: (cell * cell) / (1.2 * scale * scale),
    };
  };

  let visible = true;
  let sent = '';
  const send = () => {
    const state: BackdropState = {
      geometry: geometry(),
      phase: demo.dataset.phase ?? '',
      running: visible && !document.hidden && !reduced.matches,
    };
    // Só manda quando algo mudou: a esfera se move, a fase muda ou a janela muda de tamanho.
    const key = JSON.stringify(state);
    if (key === sent) return;
    sent = key;
    update(state);
  };

  // Laço leve: só confere se a esfera ou a fase mudaram. A animação em si roda no worker.
  let raf = 0;
  const watch = () => {
    raf = 0;
    send();
    if (visible && !document.hidden) raf = requestAnimationFrame(watch);
  };
  const refresh = () => {
    measure();
    send();
    if (!raf && visible && !document.hidden) raf = requestAnimationFrame(watch);
  };

  host.append(canvas);
  host.dataset.ready = '';
  new ResizeObserver(refresh).observe(hero);
  new IntersectionObserver((entries) => {
    visible = entries.some((entry) => entry.isIntersecting);
    refresh();
  }).observe(hero);
  document.addEventListener('visibilitychange', refresh);
  reduced.addEventListener('change', refresh);
  canvas.addEventListener('webglcontextlost', () => {
    cancelAnimationFrame(raf);
    raf = 0;
    canvas.remove();
    delete host.dataset.ready;
  });
  refresh();
}
