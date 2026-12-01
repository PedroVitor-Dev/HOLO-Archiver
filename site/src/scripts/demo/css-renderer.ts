// Versão em HTML e CSS da esfera: primeira pintura, aparelhos sem WebGL e movimento reduzido.
import type { DemoFileId } from '../../data/demo.ts';
import { aperture, convergence, density, easeInOut, itemPose, radiusScale, smoothstep, wobble } from './shape.ts';
import type { DemoRenderer, DemoView } from './shape.ts';

export class CssRenderer implements DemoRenderer {
  private items = new Map<DemoFileId, HTMLElement>();

  constructor(
    private root: HTMLElement,
    private orb: HTMLElement,
  ) {
    orb.querySelectorAll<HTMLElement>('[data-item]').forEach((element) => {
      this.items.set(element.dataset.item as DemoFileId, element);
    });
  }

  update(view: DemoView): void {
    const p = view.pressure;
    const style = this.root.style;
    style.setProperty('--r', radiusScale(p, view.settle).toFixed(4));
    style.setProperty('--wob', (wobble(p) + view.agitation * 0.3).toFixed(4));
    style.setProperty('--ap', aperture(p).toFixed(4));
    style.setProperty('--dens', density(p).toFixed(4));
    style.setProperty('--conv', convergence(p).toFixed(4));
    style.setProperty('--sink', easeInOut(smoothstep(0.3, 1, p)).toFixed(4));

    // Posições em frações do raio: o CSS converte para a largura da esfera.
    for (const [id, element] of this.items) {
      const pose = itemPose(id, view.presence[id], p);
      element.style.setProperty('--bx', pose.x.toFixed(4));
      element.style.setProperty('--by', pose.y.toFixed(4));
      element.style.setProperty('--is', pose.scale.toFixed(4));
      element.style.setProperty('--io', (pose.opacity * (1 - view.flatten)).toFixed(4));
    }
    this.orb.style.opacity = view.flatten > 0 ? String(1 - view.flatten) : '';
  }

  destroy(): void {
    // Os elementos pertencem ao HTML da página; não há nada para liberar.
  }
}
