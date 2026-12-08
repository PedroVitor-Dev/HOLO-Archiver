// Estado da demonstração: arquivos, pressão, arquivo selado, painel de prévia e reinício.
// O estado é o mesmo para as duas versões da cena; cada uma só desenha o que recebe.
import { archiveSize, demoFiles, demoIds } from '../../data/demo.ts';
import type { DemoFileId } from '../../data/demo.ts';
import { clientMessages } from '../../i18n/client.ts';
import { fill, plural } from '../../i18n/format.ts';
import { gpuReady } from '../backdrop.ts';
import { CssRenderer } from './css-renderer.ts';
import { clamp, easeInOut } from './shape.ts';
import type { DemoRenderer, DemoView, Phase } from './shape.ts';

const ids = demoIds;
const text = () => clientMessages().demo;
const locale = () => clientMessages().locale;
const allFiles = () => demoFiles(text());

interface Tween {
  key: 'pressure' | 'flatten';
  from: number;
  to: number;
  start: number;
  duration: number;
  done?: () => void;
}

export function startDemo(): void {
  const root = document.querySelector<HTMLElement>('[data-demo]');
  if (!root || root.dataset.started) return;
  root.dataset.started = 'true';
  new DemoController(root);
}

class DemoController {
  private phase: Phase = 'loose';
  private selected = new Set<DemoFileId>(ids);
  private touched = false;
  private target = 0;
  private velocity = 0;
  private settleClock = -1;
  private tweens: Tween[] = [];
  private view: DemoView = {
    phase: 'loose',
    pressure: 0,
    settle: 0,
    agitation: 0,
    presence: { pdf: 0, image: 0, video: 0 },
    flatten: 0,
  };
  private renderer: DemoRenderer;
  private css: CssRenderer;
  private gl: DemoRenderer | null = null;
  private loadingGl = false;
  private raf = 0;
  private last = 0;
  private hold: { x: number; y: number; started: number; active: boolean } | null = null;
  private entered = false;
  private reduced = window.matchMedia('(prefers-reduced-motion: reduce)');

  private hero = document.querySelector<HTMLElement>('[data-hero]');
  private stage: HTMLElement;
  private orb: HTMLElement;
  private sealed: HTMLElement;
  private panel: HTMLElement;
  private checkboxes: HTMLInputElement[];
  private slider: HTMLInputElement;
  private sliderOut: HTMLOutputElement;
  private compressButton: HTMLButtonElement;
  private openButton: HTMLButtonElement;
  private resetButton: HTMLButtonElement;
  private status: HTMLElement;
  private entries: HTMLButtonElement[];

  constructor(private root: HTMLElement) {
    const q = <T extends Element>(selector: string) => root.querySelector<T>(selector)!;
    this.stage = q('[data-stage]');
    this.orb = q('[data-orb]');
    this.sealed = q('[data-sealed]');
    this.panel = q('[data-panel]');
    this.checkboxes = [...root.querySelectorAll<HTMLInputElement>('[data-file]')];
    this.slider = q('[data-pressure]');
    this.sliderOut = q('[data-pressure-out]');
    this.compressButton = q('[data-action="compress"]');
    this.openButton = q('[data-action="open"]');
    this.resetButton = q('[data-action="reset"]');
    this.status = q('[data-status]');
    this.entries = [...root.querySelectorAll<HTMLButtonElement>('[data-entry]')];

    this.css = new CssRenderer(root, this.orb);
    this.renderer = this.css;
    this.bind();
    this.syncSlider();
    this.updateControls();
    this.render();
    this.watchEntrance();
    void this.maybeLoadGl();
    if (import.meta.env.DEV) this.exposeTestHook();
  }

  // Eventos

  private bind() {
    for (const box of this.checkboxes) {
      box.addEventListener('change', () => {
        const id = box.value as DemoFileId;
        if (box.checked) this.selected.add(id);
        else this.selected.delete(id);
        this.touched = true;
        this.entered = true;
        this.updateControls();
        this.updateStep();
        this.announce();
        this.kick();
      });
    }

    this.slider.addEventListener('input', () => {
      if (this.phase !== 'loose' && this.phase !== 'sealed') return;
      this.touched = true;
      this.entered = true;
      this.target = Number(this.slider.value) / 100;
      this.syncSlider();
      if (this.target >= 1 && this.phase === 'loose') this.seal(false);
      else if (this.target < 1 && this.phase === 'sealed') this.setPhase('loose');
      else this.updateStep();
      this.updateControls();
      this.kick();
    });

    this.compressButton.addEventListener('click', () => this.compress());
    this.openButton.addEventListener('click', () => this.open());
    this.resetButton.addEventListener('click', () => this.reset());

    // Pressionar e segurar a esfera também comprime. Arrastar na horizontal gira a câmera,
    // e na vertical a página rola normalmente.
    this.stage.addEventListener('pointerdown', (event) => {
      if (!event.isPrimary || this.phase !== 'loose' || this.selected.size === 0) return;
      if ((event.target as HTMLElement).closest('[data-panel]')) return;
      this.hold = { x: event.clientX, y: event.clientY, started: this.now(), active: false };
      this.kick();
    });
    const endHold = () => {
      this.hold = null;
    };
    window.addEventListener(
      'pointermove',
      (event) => {
        if (this.hold && Math.hypot(event.clientX - this.hold.x, event.clientY - this.hold.y) > 8) endHold();
      },
      { passive: true },
    );
    window.addEventListener('pointerup', endHold);
    window.addEventListener('pointercancel', endHold);
    this.stage.addEventListener('contextmenu', (event) => {
      if (!(event.target as HTMLElement).closest('[data-panel]')) event.preventDefault();
    });

    for (const entry of this.entries) {
      entry.addEventListener('click', () => this.selectEntry(entry.dataset.entry as DemoFileId));
      entry.addEventListener('keydown', (event) => {
        const visible = this.entries.filter((item) => !item.hidden);
        const at = visible.indexOf(entry);
        let next: HTMLButtonElement | undefined;
        if (event.key === 'ArrowDown' || event.key === 'ArrowRight') next = visible[(at + 1) % visible.length];
        if (event.key === 'ArrowUp' || event.key === 'ArrowLeft') next = visible[(at - 1 + visible.length) % visible.length];
        if (event.key === 'Home') next = visible[0];
        if (event.key === 'End') next = visible[visible.length - 1];
        if (next) {
          event.preventDefault();
          this.selectEntry(next.dataset.entry as DemoFileId, true);
        }
      });
    }

    document.querySelectorAll<HTMLAnchorElement>('[data-demo-start]').forEach((link) => {
      link.addEventListener('click', () => {
        this.entered = true;
        this.kick();
        const delay = this.reduced.matches ? 0 : 500;
        window.setTimeout(() => this.firstControl()?.focus({ preventScroll: true }), delay);
      });
    });

    this.reduced.addEventListener('change', () => {
      if (this.reduced.matches) this.useCss();
      else void this.maybeLoadGl();
    });
  }

  private firstControl(): HTMLElement | null {
    if (this.phase === 'open') return this.entries.find((entry) => !entry.hidden) ?? null;
    if (this.phase === 'sealed') return this.openButton;
    return this.checkboxes[0] ?? null;
  }

  // Renderização

  private async maybeLoadGl() {
    const params = new URLSearchParams(window.location.search);
    if (this.reduced.matches || params.get('render') === 'css' || this.gl || this.loadingGl) return;
    // Criar um contexto WebGL só para testar custa caro na primeira visita; o Three.js já devolve nulo sem suporte.
    if (!('WebGLRenderingContext' in window)) return;
    this.loadingGl = true;

    // O Three.js só baixa quando a cena chega perto da tela.
    await new Promise<void>((resolve) => {
      this.releaseGlWait = resolve;
      const observer = new IntersectionObserver(
        (entries) => {
          if (entries.some((entry) => entry.isIntersecting)) {
            observer.disconnect();
            resolve();
          }
        },
        { rootMargin: '300px' },
      );
      observer.observe(this.stage);
    });
    await new Promise<void>((resolve) => {
      if (typeof window.requestIdleCallback === 'function') window.requestIdleCallback(() => resolve(), { timeout: 700 });
      else setTimeout(resolve, 120);
    });

    // Espera o fundo preparar a GPU no worker (no máximo 2,5 s); assim o contexto da esfera abre rápido.
    await Promise.race([gpuReady, new Promise((resolve) => setTimeout(resolve, 2500))]);

    try {
      if (this.reduced.matches) return;
      const { GlRenderer } = await import('./gl-renderer.ts');
      const image = this.orb.querySelector<HTMLImageElement>('[data-item="image"] img')?.src ?? '';
      const video = this.orb.querySelector<HTMLImageElement>('[data-item="video"] img')?.src ?? '';
      const gl = await GlRenderer.create({
        stage: this.stage,
        panel: this.panel,
        items: allFiles().map((file) => ({ id: file.id, name: file.name })),
        images: { image, video },
        onLost: () => this.useCss(),
      });
      if (!gl || this.reduced.matches) {
        gl?.destroy();
        return;
      }
      this.gl = gl;
      this.renderer = gl;
      this.root.dataset.renderer = 'gl';
      this.render();
    } catch (error) {
      console.warn('A cena em WebGL não carregou; a versão em HTML e CSS continua.', error);
      this.useCss();
    } finally {
      this.loadingGl = false;
    }
  }

  private useCss() {
    this.gl?.destroy();
    this.gl = null;
    this.renderer = this.css;
    this.root.dataset.renderer = 'css';
    this.render();
  }

  private render() {
    this.view.phase = this.phase;
    this.renderer.update(this.view);
    const showLabel = this.phase === 'sealed' && this.view.pressure > 0.97;
    if (showLabel && this.sealed.hidden) {
      this.sealed.hidden = false;
      requestAnimationFrame(() => this.sealed.setAttribute('data-visible', ''));
    } else if (!showLabel && !this.sealed.hidden) {
      this.sealed.removeAttribute('data-visible');
      this.sealed.hidden = true;
    }
  }

  /** Começa o laço de animação; ele para sozinho quando nada mais se move. */
  private kick() {
    if (!this.raf) {
      this.last = this.now();
      this.raf = requestAnimationFrame(this.frame);
    }
  }

  /** Relógio da cena. Em desenvolvimento, o gancho de teste pode adiantá-lo. */
  private offset = 0;

  private now(): number {
    return performance.now() + this.offset;
  }

  private frame = () => {
    this.raf = 0;
    const now = this.now();
    const dt = Math.min(0.05, Math.max(0, (now - this.last) / 1000));
    this.last = now;
    const moving = this.step(now, dt);
    this.render();
    if (moving) this.kick();
  };

  private releaseGlWait: (() => void) | null = null;

  /**
   * Só no servidor de desenvolvimento: avança a cena sem depender de requestAnimationFrame
   * nem de IntersectionObserver, que param quando o navegador de teste fica em segundo plano.
   */
  private exposeTestHook() {
    const hook = {
      start: () => {
        this.entered = true;
        this.releaseGlWait?.();
        this.kick();
        return hook.state();
      },
      tick: (ms = 1000, step = 16) => {
        for (let elapsed = 0; elapsed < ms; elapsed += step) {
          this.offset += step;
          cancelAnimationFrame(this.raf);
          this.raf = 0;
          this.frame();
          (this.gl as unknown as { forceFrame?: (dt: number) => void } | null)?.forceFrame?.(step / 1000);
        }
        return hook.state();
      },
      state: () => ({
        phase: this.phase,
        renderer: this.root.dataset.renderer,
        target: this.target,
        pressure: Number(this.view.pressure.toFixed(4)),
        flatten: Number(this.view.flatten.toFixed(4)),
        presence: { ...this.view.presence },
      }),
    };
    (window as unknown as { __holoDemo: typeof hook }).__holoDemo = hook;
  }

  private get instant(): boolean {
    return this.reduced.matches && !this.gl;
  }

  private step(now: number, dt: number): boolean {
    const instant = this.instant;
    const before = this.view.pressure;
    let moving = false;

    // Pressionar e segurar a esfera.
    if (this.hold) {
      if (!this.hold.active && now - this.hold.started > 160) this.hold.active = true;
      if (this.hold.active && this.phase === 'loose') {
        this.touched = true;
        this.entered = true;
        this.target = clamp(this.target + dt / 1.5);
        this.syncSlider();
        this.updateStep();
        this.updateControls();
        if (this.target >= 1) {
          this.hold = null;
          this.seal(false);
        }
      }
      moving = true;
    }

    // Transições com duração definida.
    this.tweens = this.tweens.filter((tween) => {
      const t = instant ? 1 : clamp((now - tween.start) / tween.duration);
      const value = tween.from + (tween.to - tween.from) * easeInOut(t);
      if (tween.key === 'pressure') {
        this.target = value;
        this.view.pressure = value;
        this.velocity = 0;
        this.syncSlider();
      } else this.view.flatten = value;
      if (t >= 1) {
        tween.done?.();
        return false;
      }
      moving = true;
      return true;
    });

    // A pressão segue o alvo com uma mola amortecida, sem oscilar.
    if (!this.tweens.some((tween) => tween.key === 'pressure')) {
      if (instant) {
        this.view.pressure = this.target;
        this.velocity = 0;
      } else {
        const omega = 9;
        const x = this.view.pressure - this.target;
        const e = Math.exp(-omega * dt);
        const nextX = (x + (this.velocity + omega * x) * dt) * e;
        this.velocity = (this.velocity - omega * (this.velocity + omega * x) * dt) * e;
        this.view.pressure = this.target + nextX;
      }
      if (Math.abs(this.view.pressure - this.target) > 0.0004 || Math.abs(this.velocity) > 0.0004) moving = true;
      else {
        this.view.pressure = this.target;
        this.velocity = 0;
      }
    }

    // A membrana se agita enquanto a pressão muda.
    const speed = dt > 0 ? Math.abs(this.view.pressure - before) / dt : 0;
    const goal = instant ? 0 : clamp(speed * 0.7);
    this.view.agitation += (goal - this.view.agitation) * (1 - Math.exp(-dt * 6));
    if (this.view.agitation > 0.003) moving = true;
    else this.view.agitation = 0;

    // Os itens entram e saem pela abertura.
    for (const id of ids) {
      const target = this.entered && this.selected.has(id) ? 1 : 0;
      const current = this.view.presence[id];
      if (instant) this.view.presence[id] = target;
      else if (current !== target) {
        const delta = dt / 0.95;
        this.view.presence[id] = target > current ? Math.min(target, current + delta) : Math.max(target, current - delta);
      }
      if (this.view.presence[id] !== target) moving = true;
    }

    // Depois de selar, o movimento desacelera até parar.
    if (this.settleClock >= 0) {
      this.settleClock += dt;
      const t = this.settleClock;
      this.view.settle = instant ? 0 : 0.04 * Math.exp(-5 * t) * Math.sin(17 * t);
      if (t > 1.6 || instant) {
        this.settleClock = -1;
        this.view.settle = 0;
      } else moving = true;
    }
    return moving;
  }

  // Percurso

  private watchEntrance() {
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          observer.disconnect();
          this.entered = true;
          this.kick();
        }
      },
      { threshold: 0.3 },
    );
    observer.observe(this.stage);
  }

  private compress() {
    if (this.phase !== 'loose' || this.selected.size === 0) return;
    this.touched = true;
    this.entered = true;
    this.hold = null;
    this.setPhase('compressing');
    const from = this.view.pressure;
    this.tweens.push({
      key: 'pressure',
      from,
      to: 1,
      start: this.now(),
      duration: 1900 * (1 - from) + 350,
      done: () => this.seal(true),
    });
    this.kick();
  }

  private seal(moveFocus: boolean) {
    this.target = 1;
    this.settleClock = 0;
    const files = allFiles().filter((file) => this.selected.has(file.id));
    const size = this.root.querySelector('[data-archive-size]');
    if (size) size.textContent = archiveSize(locale(), files);
    this.setPhase('sealed');
    this.syncSlider();
    if (moveFocus) this.openButton.focus();
    this.kick();
  }

  private open() {
    if (this.phase !== 'sealed') return;
    const files = allFiles().filter((file) => this.selected.has(file.id));
    for (const entry of this.entries) entry.hidden = !this.selected.has(entry.dataset.entry as DemoFileId);
    const meta = this.root.querySelector('[data-panel-meta]');
    if (meta) {
      meta.textContent = plural(locale(), files.length, text().panelMeta, { size: archiveSize(locale(), files) });
    }
    this.selectEntry(files[0].id);

    // O painel precisa caber no palco. No celular, o palco cresce para recebê-lo.
    this.panel.hidden = false;
    this.panel.setAttribute('data-measure', '');
    const natural = this.panel.offsetHeight;
    this.panel.removeAttribute('data-measure');
    if (natural > this.stage.clientHeight) {
      this.stage.style.aspectRatio = 'auto';
      this.stage.style.height = `${natural}px`;
    }
    this.setPhase('opening');

    const finish = () => {
      this.panel.removeAttribute('data-morphing');
      this.panel.setAttribute('data-visible', '');
      this.setPhase('open');
      this.entries.find((entry) => !entry.hidden)?.focus();
    };

    if (!this.gl && !this.instant) this.morphCssPanel();
    this.tweens.push({
      key: 'flatten',
      from: this.view.flatten,
      to: 1,
      start: this.now(),
      duration: this.gl ? 1050 : 640,
      done: finish,
    });
    this.kick();
  }

  /** Sem WebGL, o painel nasce do círculo da esfera e se abre até o retângulo final. */
  private morphCssPanel() {
    const panelRect = this.panel.getBoundingClientRect();
    const orbRect = this.orb.getBoundingClientRect();
    const scale = Number(this.root.style.getPropertyValue('--r')) || 0.44;
    const sink = Number(this.root.style.getPropertyValue('--sink')) || 0;
    const size = orbRect.width * scale;
    const dx = orbRect.left + orbRect.width / 2 - (panelRect.left + panelRect.width / 2);
    // A esfera comprimida desceu dentro da caixa; o painel nasce de onde ela está.
    const dy = orbRect.top + orbRect.height * (0.5 + 0.34 * sink) - (panelRect.top + panelRect.height / 2);
    this.panel.setAttribute('data-morphing', '');
    this.panel.animate(
      [
        {
          transform: `translate(${dx}px, ${dy}px) scale(${size / panelRect.width}, ${size / panelRect.height})`,
          borderRadius: `${panelRect.width / 2}px / ${panelRect.height / 2}px`,
          opacity: 1,
        },
        { transform: 'none', borderRadius: '18px', opacity: 1 },
      ],
      { duration: 640, easing: 'cubic-bezier(0.2, 0.7, 0.1, 1)', fill: 'forwards' },
    );
  }

  private reset() {
    const wasOpen = this.phase === 'open' || this.phase === 'opening';
    this.tweens = [];
    this.hold = null;
    this.panel.getAnimations().forEach((animation) => animation.cancel());
    this.panel.removeAttribute('data-visible');
    this.panel.removeAttribute('data-morphing');
    this.panel.hidden = true;
    this.root.querySelectorAll('video').forEach((video) => video.pause());
    this.stage.style.removeProperty('height');
    this.stage.style.removeProperty('aspect-ratio');

    this.selected = new Set(ids);
    for (const box of this.checkboxes) box.checked = true;
    for (const id of ids) this.view.presence[id] = 0;
    this.target = 0;
    this.touched = false;
    this.settleClock = -1;
    this.view.settle = 0;
    if (wasOpen && !this.instant) {
      this.tweens.push({ key: 'flatten', from: this.view.flatten, to: 0, start: this.now(), duration: 700 });
    } else this.view.flatten = 0;
    this.renderer.reset?.();
    this.setPhase('loose');
    this.syncSlider();
    this.status.textContent = text().statusReset;
    this.kick();
    this.checkboxes[0]?.focus();
  }

  private selectEntry(id: DemoFileId, focus = false) {
    const preview = this.root.querySelector<HTMLElement>('[data-preview]');
    for (const entry of this.entries) {
      const active = entry.dataset.entry === id;
      entry.setAttribute('aria-selected', String(active));
      entry.tabIndex = active ? 0 : -1;
      if (active && focus) entry.focus();
      if (active) preview?.setAttribute('aria-labelledby', entry.id);
    }
    this.root.querySelectorAll<HTMLElement>('[data-preview-for]').forEach((pane) => {
      const active = pane.dataset.previewFor === id;
      pane.hidden = !active;
      const video = pane.querySelector('video');
      if (!video) return;
      if (active) {
        if (!video.getAttribute('src') && video.dataset.src) video.src = video.dataset.src;
        if (!this.reduced.matches) void video.play().catch(() => undefined);
      } else video.pause();
    });
  }

  private setPhase(phase: Phase) {
    this.phase = phase;
    this.root.dataset.phase = phase;
    this.updateControls();
    this.updateStep();
    this.announce();
    this.render();
    this.kick();
  }

  /** Os pilares sob o título acompanham o passo: Compress ao compactar, Explore do arquivo pronto em diante. */
  private updateStep() {
    if (!this.hero) return;
    const phase = this.phase;
    const step =
      phase === 'compressing' || (phase === 'loose' && this.touched)
        ? 'compress'
        : phase === 'sealed' || phase === 'opening' || phase === 'open'
          ? 'explore'
          : '';
    this.hero.dataset.step = step;
  }

  private updateControls() {
    const loose = this.phase === 'loose';
    const sealed = this.phase === 'sealed';
    const compressing = this.phase === 'compressing';
    for (const box of this.checkboxes) box.disabled = !loose;
    this.slider.disabled = !(loose || sealed);
    this.compressButton.hidden = !(loose || compressing);
    this.compressButton.disabled = !loose || this.selected.size === 0;
    this.compressButton.textContent = compressing ? text().compressing : text().compress;
    this.openButton.hidden = !sealed;
    const pristine = loose && !this.touched && this.target === 0 && this.selected.size === ids.length;
    this.resetButton.hidden = pristine;
    this.resetButton.disabled = compressing || this.phase === 'opening';
  }

  private announce() {
    let message = '';
    const t = text();
    const archive = { archive: t.archiveName };
    if (this.phase === 'loose') {
      const count = this.selected.size;
      message = count === 0 ? t.statusEmpty : plural(locale(), count, t.statusLoose);
    } else if (this.phase === 'compressing') message = fill(t.statusCompressing, archive);
    else if (this.phase === 'sealed') message = fill(t.statusSealed, archive);
    else if (this.phase === 'opening') message = fill(t.statusOpening, archive);
    else if (this.phase === 'open') message = fill(t.statusOpen, archive);
    if (message && this.status.textContent !== message) this.status.textContent = message;
  }

  private syncSlider() {
    const percent = Math.round(this.target * 100);
    if (Number(this.slider.value) !== percent) this.slider.value = String(percent);
    this.slider.style.setProperty('--fill', `${percent}%`);
    this.slider.setAttribute('aria-valuetext', `${percent}%`);
    this.sliderOut.textContent = `${percent}%`;
  }
}
