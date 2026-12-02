// Worker do fundo: recebe o canvas da página, cria o contexto WebGL e anima o vórtice
// com o próprio ritmo de quadros, longe da thread principal.
import { createBackdrop } from './backdrop-gl.ts';
import type { BackdropState } from './backdrop-gl.ts';

let update: ((state: BackdropState) => void) | null = null;
const pending: BackdropState[] = [];

self.onmessage = async (event: MessageEvent<{ canvas?: OffscreenCanvas; state?: BackdropState }>) => {
  const { canvas, state } = event.data;
  if (canvas) {
    update = await createBackdrop(canvas);
    self.postMessage(update ? 'ready' : 'fail');
    if (update) for (const item of pending.splice(0)) update(item);
    return;
  }
  if (!state) return;
  if (update) update(state);
  else pending.push(state);
};
