// Cenas do roadmap em HTML e CSS. Os exemplos vêm de src/data/roadmap.ts e os textos do idioma
// da página, embutidos pelo layout (src/i18n).
import { chameleonScene, mountScene, p2pScene, snapshotScene } from '../../data/roadmap.ts';
import type { MountFile, SceneId } from '../../data/roadmap.ts';
import { clientMessages } from '../../i18n/client.ts';
import { fill, formatNumber, parts, plural } from '../../i18n/format.ts';

export interface SceneContext {
  stage: HTMLElement;
  actions: HTMLElement;
  reduced: boolean;
  announce: (message: string) => void;
}

export interface SceneHandle {
  destroy(): void;
}

type Child = Node | string | null | undefined | false;
type Attrs = Record<string, string | number | boolean | null | undefined>;

function h<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...children: Child[]): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attrs)) {
    if (value === false || value === null || value === undefined) continue;
    element.setAttribute(name, value === true ? '' : String(value));
  }
  for (const child of children) {
    if (child === null || child === undefined || child === false) continue;
    element.append(child);
  }
  return element;
}

const mono = (text: string) => h('span', { class: 'mono' }, text);
const base = import.meta.env.BASE_URL.replace(/\/?$/, '/');
const messages = () => clientMessages();
const scenes = () => messages().scenes;
const label = (id: SceneId) => messages().roadmap.items[id].action;
const number = (value: number) => formatNumber(messages().locale, value);

/** Texto com valores em fonte mono, como em "Montar {archive}". */
function rich(template: string, vars: Record<string, string>): (string | Node)[] {
  const nodes: Record<string, Node> = {};
  for (const [name, value] of Object.entries(vars)) nodes[name] = mono(value);
  return parts(template, nodes);
}

function button(text: Child | Child[], primary = true): HTMLButtonElement {
  const content = Array.isArray(text) ? text : [text];
  return h('button', { type: 'button', class: primary ? 'btn btn-primary btn-small' : 'btn btn-quiet btn-small' }, ...content);
}

/** Botões de opção com aparência de seletor segmentado. */
function segmented(name: string, legend: string, options: { value: string; label: string }[], value: string, onChange: (value: string) => void) {
  const fieldset = h('fieldset', { class: 'segmented' }, h('legend', {}, legend));
  const group = h('div', { class: 'segmented-options' });
  for (const option of options) {
    const input = h('input', { type: 'radio', name, value: option.value });
    input.checked = option.value === value;
    input.addEventListener('change', () => onChange(option.value));
    group.append(h('label', { class: 'segmented-option' }, input, h('span', {}, option.label)));
  }
  fieldset.append(group);
  return fieldset;
}

// Disco virtual

function mountDrive(ctx: SceneContext): SceneHandle {
  const t = scenes().mount;
  let mounted = false;
  let path: string | null = null;
  let file: MountFile | null = null;
  const drive = mountScene.drive;
  const name = (item: MountFile) => t.files[item.key].name;
  const size = (item: MountFile) => `${number(item.size[0])} ${item.size[1]}`;
  const folderName = (key: string) => t.folders[key as keyof typeof t.folders];
  const action = button(rich(t.mount, { archive: t.archive }));
  ctx.actions.append(action);
  const win = h('div', { class: 'explorer' });
  ctx.stage.append(win);

  const driveName = `${t.volume} (${drive})`;

  function crumb(text: string, onClick: (() => void) | null) {
    if (!onClick) return h('span', { class: 'crumb crumb-current', 'aria-current': 'location' }, text);
    const link = h('button', { type: 'button', class: 'crumb' }, text);
    link.addEventListener('click', onClick);
    return link;
  }

  function render(appearing = false) {
    const crumbs: Node[] = [crumb(t.thisPc, path === null && !file ? null : () => go(null))];
    if (path !== null) {
      crumbs.push(h('span', { class: 'crumb-sep', 'aria-hidden': 'true' }, '›'));
      crumbs.push(crumb(driveName, path === '' && !file ? null : () => go('')));
      if (path) {
        crumbs.push(h('span', { class: 'crumb-sep', 'aria-hidden': 'true' }, '›'));
        crumbs.push(crumb(folderName(path), file ? () => go(path) : null));
      }
    }
    const body = h('div', { class: 'explorer-body' });
    if (path === null) {
      const drives = h('ul', { class: 'drives', 'aria-label': t.drives });
      drives.append(h('li', {}, h('div', { class: 'drive' }, h('span', { class: 'drive-icon' }), h('span', {}, ...rich(t.system, { drive: '(C:)' })))));
      if (mounted) {
        const open = h(
          'button',
          { type: 'button', class: `drive drive-holo${appearing ? ' is-new' : ''}` },
          h('span', { class: 'drive-icon' }),
          h('span', {}, t.volume, ' ', mono(`(${drive})`)),
          h('span', { class: 'drive-tag' }, t.readOnly),
        );
        open.addEventListener('click', () => go(''));
        drives.append(h('li', {}, open));
      }
      body.append(h('p', { class: 'explorer-group' }, t.drives), drives);
      if (!mounted) {
        body.append(
          h('p', { class: 'explorer-group' }, t.desktop),
          h('div', { class: 'desk-file' }, h('span', { class: 'holo-icon' }), mono(t.archive)),
        );
      }
    } else {
      const list = h('ul', { class: 'listing' });
      const entries =
        path === ''
          ? [
              ...mountScene.root.map((folder) => ({ folder: folder.key as string | null, file: null as MountFile | null })),
              ...mountScene.rootFiles.map((item) => ({ folder: null as string | null, file: item })),
            ]
          : (mountScene.root.find((folder) => folder.key === path)?.files ?? []).map((item) => ({
              folder: null as string | null,
              file: item as MountFile | null,
            }));
      for (const entry of entries) {
        const row = h(
          'button',
          { type: 'button', class: `listing-row${entry.file && file === entry.file ? ' is-open' : ''}` },
          h('span', { class: entry.folder ? 'folder-icon' : 'file-icon-small' }),
          entry.folder ? h('span', {}, folderName(entry.folder)) : mono(name(entry.file!)),
          entry.file ? h('span', { class: 'mono listing-size' }, size(entry.file)) : h('span', { class: 'listing-size' }, t.folder),
        );
        row.addEventListener('click', () => {
          if (entry.folder) go(entry.folder);
          else openFile(entry.file!);
        });
        list.append(h('li', {}, row));
      }
      body.append(list);
      if (file) {
        const viewer = h('div', { class: 'viewer' });
        viewer.append(h('p', { class: 'viewer-title' }, mono(name(file)), h('span', { class: 'drive-tag' }, t.readOnly)));
        const content = t.files[file.key] as { name: string; text?: string };
        if (file.image) {
          viewer.append(h('img', { src: `${base}${file.image}`, alt: t.imageAlt, width: 1200, height: 800 }));
        } else viewer.append(h('pre', { class: 'viewer-text' }, content.text ?? ''));
        body.append(viewer);
      }
    }
    win.replaceChildren(
      h('div', { class: 'explorer-bar' }, h('span', {}, t.explorer), h('span', { class: 'explorer-dots', 'aria-hidden': 'true' })),
      h('nav', { class: 'explorer-path', 'aria-label': t.path }, ...crumbs),
      body,
    );
  }

  function go(next: string | null) {
    path = next;
    file = null;
    render();
    win.querySelector<HTMLElement>('.listing-row, .drive-holo')?.focus();
  }

  function openFile(next: MountFile) {
    file = next;
    render();
    ctx.announce(fill(t.opened, { name: name(next), drive }));
    win.querySelector<HTMLElement>('.listing-row.is-open')?.focus();
  }

  action.addEventListener('click', () => {
    mounted = !mounted;
    path = null;
    file = null;
    action.replaceChildren(...(mounted ? rich(t.unmount, { drive }) : rich(t.mount, { archive: t.archive })));
    render(mounted);
    ctx.announce(mounted ? fill(t.mounted, { archive: t.archive, drive }) : fill(t.unmounted, { drive }));
  });

  render();
  return { destroy() {} };
}

// Snapshots incrementais

function snapshots(ctx: SceneContext): SceneHandle {
  const t = scenes().snapshots;
  const versions = snapshotScene.versions.map((version, i) => ({ ...version, date: t.dates[i] }));
  let index = versions.length - 1;
  const range = h('input', {
    type: 'range',
    min: 0,
    max: versions.length - 1,
    step: 1,
    value: index,
    id: 'snapshot-range',
    class: 'timeline-range',
  });
  const ticks = h(
    'div',
    { class: 'timeline-ticks', 'aria-hidden': 'true' },
    ...versions.map((version, i) => {
      const tick = h('button', { type: 'button', tabindex: -1, class: 'timeline-tick' }, mono(version.label), h('span', {}, version.date));
      tick.addEventListener('click', () => select(i));
      return tick;
    }),
  );
  ctx.actions.append(
    h('div', { class: 'timeline' }, h('label', { for: 'snapshot-range', class: 'timeline-label' }, ...rich(t.timeline, { archive: t.archive })), range, ticks),
  );

  const files = h('ul', { class: 'snap-files' });
  const strip = h('div', { class: 'block-strip', role: 'img' });
  const summary = h('p', { class: 'snap-summary' });
  ctx.stage.append(
    h(
      'div',
      { class: 'snapshots' },
      h('div', { class: 'snap-col' }, h('p', { class: 'stage-label' }, t.filesLabel), files),
      h(
        'div',
        { class: 'snap-col' },
        h('p', { class: 'stage-label' }, t.blocksLabel),
        strip,
        summary,
        h(
          'p',
          { class: 'snap-legend' },
          h('span', { class: 'block block-r' }),
          ` ${t.legendReused} `,
          h('span', { class: 'block block-n' }),
          ` ${t.legendNew}`,
        ),
      ),
    ),
  );

  function select(i: number) {
    index = i;
    range.value = String(i);
    render();
  }

  function render() {
    const version = versions[index];
    range.setAttribute('aria-valuetext', `${version.label}, ${version.date}`);
    ticks.querySelectorAll('.timeline-tick').forEach((tick, i) => tick.classList.toggle('is-active', i === index));
    files.replaceChildren(
      ...version.files.map(([key, state]) =>
        h('li', { class: `snap-file snap-${state}` }, h('span', { class: 'snap-glyph', 'aria-hidden': 'true' }), mono(t.files[key]), h('span', { class: 'snap-state' }, t.states[state])),
      ),
    );
    const blocks = [...version.blocks];
    strip.replaceChildren(...blocks.map((kind, i) => h('span', { class: `block block-${kind}`, style: `--i:${i}` })));
    const reused = blocks.filter((kind) => kind === 'r').length;
    const fresh = blocks.length - reused;
    const counts = { reused: number(reused), fresh: number(fresh), version: version.label, date: version.date };
    const freshWord = plural(messages().locale, fresh, t.freshWord);
    summary.replaceChildren(...parts(t.summary, { reused: mono(counts.reused), fresh: mono(counts.fresh), freshWord }));
    strip.setAttribute('aria-label', fill(t.stripAria, counts));
    ctx.announce(fill(t.announce, counts));
  }

  range.addEventListener('input', () => select(Number(range.value)));
  render();
  return { destroy() {} };
}

// Compartilhamento P2P

function p2p(ctx: SceneContext): SceneHandle {
  const t = scenes().p2p;
  const total = p2pScene.blocks;
  let done = 0;
  let state: 'idle' | 'running' | 'paused' | 'done' = 'idle';
  let timer = 0;
  let pausedAt = 0;
  const action = button(label('p2p'));
  ctx.actions.append(action);

  const bar = h('span', { class: 'p2p-fill' });
  const count = h('span', { class: 'mono p2p-count' });
  const message = h('p', { class: 'p2p-message' });
  const track = h('div', { class: 'p2p-track', 'aria-hidden': 'true' }, ...Array.from({ length: 5 }, (_, i) => h('span', { class: 'p2p-packet', style: `--d:${i * 0.28}s` })));
  const machine = (name: string) =>
    h('div', { class: 'p2p-machine' }, h('span', { class: 'machine-icon', 'aria-hidden': 'true' }), h('span', {}, name));
  const scene = h(
    'div',
    { class: 'p2p' },
    h('p', { class: 'stage-label' }, ...rich(t.label, { file: t.file, size: t.size })),
    h('div', { class: 'p2p-line' }, machine(t.from), track, machine(t.to)),
    h('div', { class: 'p2p-progress', role: 'progressbar', 'aria-label': t.progress, 'aria-valuemin': 0, 'aria-valuemax': total }, bar),
    h('div', { class: 'p2p-meta' }, count, message),
  );
  ctx.stage.append(scene);

  function render() {
    scene.dataset.state = state;
    bar.style.width = `${(done / total) * 100}%`;
    scene.querySelector('.p2p-progress')!.setAttribute('aria-valuenow', String(done));
    count.textContent = fill(t.count, { done: number(done), total: number(total) });
    const texts = {
      idle: t.idle,
      running: t.running,
      paused: fill(t.paused, { percent: number(Math.round((pausedAt / total) * 100)), done: number(pausedAt) }),
      done: t.done,
    };
    message.textContent = texts[state];
    const labels = { idle: label('p2p'), running: t.interrupt, paused: t.resume, done: t.again };
    action.textContent = labels[state];
  }

  function tick() {
    done = Math.min(total, done + 1);
    if (done >= total) {
      stop();
      state = 'done';
      ctx.announce(t.announceDone);
    }
    render();
  }

  function start() {
    stop();
    state = 'running';
    if (ctx.reduced) {
      done = total;
      state = 'done';
    } else timer = window.setInterval(tick, p2pScene.durationMs / total);
    render();
  }

  function stop() {
    window.clearInterval(timer);
    timer = 0;
  }

  action.addEventListener('click', () => {
    if (state === 'idle' || state === 'done') {
      if (state === 'done') done = 0;
      start();
      ctx.announce(t.announceStart);
    } else if (state === 'running') {
      stop();
      state = 'paused';
      pausedAt = done;
      render();
      ctx.announce(fill(t.announcePause, { done: number(done), total: number(total) }));
    } else {
      ctx.announce(fill(t.announceResume, { next: number(done + 1) }));
      start();
    }
  });

  render();
  return { destroy: stop };
}

// Modo Camaleão

function chameleon(ctx: SceneContext): SceneHandle {
  const t = scenes().chameleon;
  const levels = chameleonScene.levels.map((level) => ({ ...level, label: t.levels[level.id] }));
  const types = chameleonScene.types.map((type) => ({ ...type, label: t.types[type.id] }));
  const bars = h('ul', { class: 'cham-bars' });
  for (const type of types.filter((item) => item.control)) {
    ctx.actions.append(
      segmented(
        `cham-${type.id}`,
        t.controls[type.id as keyof typeof t.controls],
        levels.map((level) => ({ value: level.id, label: level.label })),
        type.level,
        (value) => {
          type.level = value as typeof type.level;
          render();
          const level = levels.find((item) => item.id === value)!;
          ctx.announce(fill(t.announce, { type: type.label, level: level.label.toLocaleLowerCase(messages().locale), percent: number(level.percent) }));
        },
      ),
    );
  }
  const max = Math.max(...levels.map((level) => level.percent));
  ctx.stage.append(
    h(
      'div',
      { class: 'chameleon' },
      h('p', { class: 'stage-label' }, t.label),
      bars,
    ),
  );

  function render() {
    bars.replaceChildren(
      ...types.map((type) => {
        const level = levels.find((item) => item.id === type.level)!;
        const percent = `${number(level.percent)}%`;
        return h(
          'li',
          { class: 'cham-row' },
          h('span', { class: 'cham-name' }, type.label),
          h('span', { class: 'cham-track' }, h('span', { class: `cham-fill cham-${level.id}`, style: `--w:${(level.percent / max) * 100}%` })),
          h('span', { class: 'mono cham-value' }, percent),
          h('span', { class: 'cham-level' }, level.label),
        );
      }),
    );
  }

  render();
  return { destroy() {} };
}

// Busca semântica e OCR

function search(ctx: SceneContext): SceneHandle {
  const t = scenes().search;
  const action = button(label('search'));
  ctx.actions.append(action);
  let timer = 0;
  const query = h('span', { class: 'search-query' });
  const results = h('div', { class: 'search-results' });
  ctx.stage.append(
    h(
      'div',
      { class: 'search' },
      h('div', { class: 'search-box' }, h('span', { class: 'search-icon', 'aria-hidden': 'true' }), query, h('span', { class: 'search-scope' }, ...rich(t.scope, { archive: t.archive }))),
      results,
    ),
  );

  function empty() {
    query.textContent = t.placeholder;
    query.classList.add('is-placeholder');
    results.replaceChildren(h('p', { class: 'search-empty' }, t.empty));
  }

  function receipt() {
    return h(
      'figure',
      { class: 'receipt', 'aria-label': t.receiptAria },
      h('p', { class: 'receipt-store' }, t.store),
      ...t.receiptLines.map((line) => h('p', { class: line === t.highlight ? 'receipt-line is-hit' : 'receipt-line' }, line)),
      h('div', { class: 'receipt-items' }, ...t.items.map(([name, value]) => h('p', {}, h('span', {}, name), h('span', {}, value)))),
      h('p', { class: 'receipt-total' }, h('span', {}, t.totalLabel), h('span', {}, t.total)),
    );
  }

  function show() {
    const [before, hit, after] = t.snippet.split(/\[|\]/);
    results.replaceChildren(
      h(
        'article',
        { class: 'result result-ocr' },
        h('p', { class: 'result-path' }, mono(t.ocrPath), h('span', { class: 'result-tag tag-dashed' }, t.ocrTag)),
        receipt(),
      ),
      h(
        'article',
        { class: 'result' },
        h('p', { class: 'result-path' }, mono(t.textPath), h('span', { class: 'result-tag' }, t.textTag)),
        h('p', { class: 'result-snippet' }, before, hit ? h('mark', {}, hit) : null, after),
      ),
    );
    ctx.announce(t.announce);
  }

  action.addEventListener('click', () => {
    window.clearInterval(timer);
    query.classList.remove('is-placeholder');
    const full = t.query;
    if (ctx.reduced) {
      query.textContent = full;
      show();
      return;
    }
    let length = 0;
    query.textContent = '';
    results.replaceChildren(h('p', { class: 'search-empty' }, t.searching));
    timer = window.setInterval(() => {
      length += 1;
      query.textContent = full.slice(0, length);
      if (length >= full.length) {
        window.clearInterval(timer);
        show();
      }
    }, 34);
  });

  empty();
  return { destroy: () => window.clearInterval(timer) };
}

// Cofre Duplo

function vault(ctx: SceneContext): SceneHandle {
  const t = scenes().vault;
  const accesses = [
    { id: 'a', label: t.accessA, files: t.filesA },
    { id: 'b', label: t.accessB, files: t.filesB },
  ];
  let access = accesses[0].id;
  const list = h('ul', { class: 'vault-files' });
  const heading = h('p', { class: 'vault-access' });
  ctx.actions.append(
    segmented(
      'vault-access',
      t.access,
      accesses.map((item) => ({ value: item.id, label: item.label })),
      access,
      (value) => {
        access = value;
        render(true);
      },
    ),
  );
  ctx.stage.append(
    h(
      'div',
      { class: 'vault' },
      h('div', { class: 'vault-head' }, mono(t.archive), h('span', { class: 'result-tag tag-dashed' }, t.research)),
      heading,
      list,
      h('p', { class: 'vault-note' }, t.note),
    ),
  );

  function render(changed = false) {
    const current = accesses.find((item) => item.id === access)!;
    heading.replaceChildren(h('span', { class: 'lock-icon', 'aria-hidden': 'true' }), fill(t.opened, { access: current.label }), h('span', { class: 'vault-dots', 'aria-hidden': 'true' }, '••••••••'));
    list.replaceChildren(...current.files.map((name, i) => h('li', { style: `--i:${i}` }, h('span', { class: 'file-icon-small' }), mono(name))));
    list.classList.remove('is-swapping');
    if (changed && !ctx.reduced) {
      void list.offsetWidth;
      list.classList.add('is-swapping');
    }
    if (changed) ctx.announce(fill(t.announce, { access: current.label, count: number(current.files.length) }));
  }

  render();
  return { destroy() {} };
}

// Integração MCP

function mcp(ctx: SceneContext): SceneHandle {
  const t = scenes().mcp;
  const action = button(label('mcp'));
  ctx.actions.append(action);
  const lines = h('ol', { class: 'terminal-lines' });
  ctx.stage.append(
    h(
      'div',
      { class: 'terminal' },
      h('div', { class: 'terminal-bar' }, h('span', {}, t.terminal), mono(t.archive)),
      lines,
    ),
  );
  let timer = 0;

  function idle() {
    lines.replaceChildren(h('li', { class: 'terminal-line is-muted' }, mono(t.waiting)));
  }

  function line(item: (typeof t.lines)[number]) {
    // A classe segue o papel (agente, mcp ou saída); o rótulo do agente segue o idioma.
    const who = item.who === 'agent' ? 'agente' : item.who;
    const shown = item.who === 'agent' ? t.agent : item.who;
    return h(
      'li',
      { class: `terminal-line who-${who || 'out'}` },
      shown ? h('span', { class: 'mono terminal-who' }, shown) : h('span', { class: 'terminal-who' }),
      h('span', { class: 'mono terminal-text' }, item.text),
    );
  }

  action.addEventListener('click', () => {
    window.clearInterval(timer);
    lines.replaceChildren();
    action.disabled = true;
    const all = t.lines;
    const finish = () => {
      action.disabled = false;
      action.textContent = t.again;
      ctx.announce(fill(t.announce, { text: all[all.length - 1].text }));
    };
    if (ctx.reduced) {
      lines.append(...all.map(line));
      finish();
      return;
    }
    let index = 0;
    timer = window.setInterval(() => {
      lines.append(line(all[index]));
      index += 1;
      if (index >= all.length) {
        window.clearInterval(timer);
        finish();
      }
    }, 420);
  });

  idle();
  return { destroy: () => window.clearInterval(timer) };
}

const builders: Record<SceneId, (ctx: SceneContext) => SceneHandle> = {
  mount: mountDrive,
  snapshots,
  p2p,
  chameleon,
  search,
  vault,
  mcp,
};

export function startScene(id: SceneId, ctx: SceneContext): SceneHandle {
  return builders[id](ctx);
}
