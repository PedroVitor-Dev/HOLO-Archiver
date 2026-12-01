// Abas do roadmap: lista no desktop, seletor no celular, um palco para todas as cenas.
// As cenas só baixam quando a seção chega perto da tela ou quando alguém usa as abas.
import type { SceneId } from '../../data/roadmap.ts';
import type { SceneHandle } from './scenes.ts';

type ScenesModule = typeof import('./scenes.ts');

export function startRoadmap(): void {
  const root = document.querySelector<HTMLElement>('[data-roadmap]');
  if (!root || root.dataset.started) return;
  root.dataset.started = 'true';

  const tabs = [...root.querySelectorAll<HTMLButtonElement>('[data-roadmap-tab]')];
  const panels = [...root.querySelectorAll<HTMLElement>('[data-roadmap-panel]')];
  const select = root.querySelector<HTMLSelectElement>('[data-roadmap-select]')!;
  const stage = root.querySelector<HTMLElement>('[data-roadmap-stage]')!;
  const live = root.querySelector<HTMLElement>('[data-roadmap-live]')!;
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');

  let active = (tabs[0]?.dataset.roadmapTab ?? 'mount') as SceneId;
  let scenes: ScenesModule | null = null;
  let loading: Promise<ScenesModule> | null = null;
  let current: SceneHandle | null = null;

  for (const panel of panels) panel.hidden = panel.dataset.roadmapPanel !== active;

  function load(): Promise<ScenesModule> {
    loading ??= import('./scenes.ts').then((module) => {
      scenes = module;
      mount();
      return module;
    });
    return loading;
  }

  function mount() {
    if (!scenes) return;
    current?.destroy();
    const panel = panels.find((item) => item.dataset.roadmapPanel === active)!;
    const actions = panel.querySelector<HTMLElement>('[data-rm-actions]')!;
    actions.replaceChildren();
    stage.replaceChildren();
    stage.dataset.scene = active;
    current = scenes.startScene(active, {
      stage,
      actions,
      reduced: reduced.matches,
      announce: (message: string) => {
        live.textContent = message;
      },
    });
  }

  function activate(id: SceneId, focusTab = false) {
    if (id === active && current) return;
    active = id;
    for (const tab of tabs) {
      const selected = tab.dataset.roadmapTab === id;
      tab.setAttribute('aria-selected', String(selected));
      tab.tabIndex = selected ? 0 : -1;
      if (selected && focusTab) tab.focus();
    }
    for (const panel of panels) panel.hidden = panel.dataset.roadmapPanel !== id;
    if (select.value !== id) select.value = id;
    if (scenes) mount();
    else void load();
  }

  tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => activate(tab.dataset.roadmapTab as SceneId));
    tab.addEventListener('keydown', (event) => {
      let next = -1;
      if (event.key === 'ArrowDown' || event.key === 'ArrowRight') next = (index + 1) % tabs.length;
      if (event.key === 'ArrowUp' || event.key === 'ArrowLeft') next = (index - 1 + tabs.length) % tabs.length;
      if (event.key === 'Home') next = 0;
      if (event.key === 'End') next = tabs.length - 1;
      if (next >= 0) {
        event.preventDefault();
        activate(tabs[next].dataset.roadmapTab as SceneId, true);
      }
    });
  });

  select.addEventListener('change', () => activate(select.value as SceneId));
  root.addEventListener('focusin', () => void load(), { once: true });

  const observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        observer.disconnect();
        void load();
      }
    },
    { rootMargin: '400px 0px' },
  );
  observer.observe(root);

  if (import.meta.env.DEV) {
    (window as unknown as { __holoRoadmap: unknown }).__holoRoadmap = { load, activate };
  }
}
