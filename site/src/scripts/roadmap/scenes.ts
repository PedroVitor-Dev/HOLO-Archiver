// Cenas do roadmap em HTML e CSS. Cada uma lê os textos e exemplos de src/data/roadmap.ts.
import {
  chameleonScene,
  mcpScene,
  mountScene,
  p2pScene,
  roadmap,
  searchScene,
  snapshotScene,
  vaultScene,
} from '../../data/roadmap.ts';
import type { MountFile, SceneId, SnapshotFileState } from '../../data/roadmap.ts';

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
const label = (id: SceneId) => roadmap.find((item) => item.id === id)!.action;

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
  let mounted = false;
  let path: string | null = null;
  let file: MountFile | null = null;
  const action = button(['Montar ', mono(mountScene.archive)]);
  ctx.actions.append(action);
  const win = h('div', { class: 'explorer' });
  ctx.stage.append(win);

  const driveName = `${mountScene.volume} (${mountScene.drive})`;

  function crumb(text: string, onClick: (() => void) | null) {
    if (!onClick) return h('span', { class: 'crumb crumb-current', 'aria-current': 'location' }, text);
    const link = h('button', { type: 'button', class: 'crumb' }, text);
    link.addEventListener('click', onClick);
    return link;
  }

  function render(appearing = false) {
    const crumbs: Node[] = [crumb('Este computador', path === null && !file ? null : () => go(null))];
    if (path !== null) {
      crumbs.push(h('span', { class: 'crumb-sep', 'aria-hidden': 'true' }, '›'));
      crumbs.push(crumb(driveName, path === '' && !file ? null : () => go('')));
      if (path) {
        crumbs.push(h('span', { class: 'crumb-sep', 'aria-hidden': 'true' }, '›'));
        crumbs.push(crumb(path, file ? () => go(path) : null));
      }
    }
    const body = h('div', { class: 'explorer-body' });
    if (path === null) {
      const drives = h('ul', { class: 'drives', 'aria-label': 'Unidades' });
      drives.append(h('li', {}, h('div', { class: 'drive' }, h('span', { class: 'drive-icon' }), h('span', {}, 'Sistema ', mono('(C:)')))));
      if (mounted) {
        const open = h(
          'button',
          { type: 'button', class: `drive drive-holo${appearing ? ' is-new' : ''}` },
          h('span', { class: 'drive-icon' }),
          h('span', {}, mountScene.volume, ' ', mono(`(${mountScene.drive})`)),
          h('span', { class: 'drive-tag' }, 'Somente leitura'),
        );
        open.addEventListener('click', () => go(''));
        drives.append(h('li', {}, open));
      }
      body.append(h('p', { class: 'explorer-group' }, 'Unidades'), drives);
      if (!mounted) {
        body.append(
          h('p', { class: 'explorer-group' }, 'Área de trabalho'),
          h('div', { class: 'desk-file' }, h('span', { class: 'holo-icon' }), mono(mountScene.archive)),
        );
      }
    } else {
      const list = h('ul', { class: 'listing' });
      const entries =
        path === ''
          ? [
              ...mountScene.root.map((folder) => ({ folder: folder.name, file: null as MountFile | null })),
              ...mountScene.rootFiles.map((item) => ({ folder: null as string | null, file: item })),
            ]
          : (mountScene.root.find((folder) => folder.name === path)?.files ?? []).map((item) => ({
              folder: null as string | null,
              file: item as MountFile | null,
            }));
      for (const entry of entries) {
        const row = h(
          'button',
          { type: 'button', class: `listing-row${entry.file && file === entry.file ? ' is-open' : ''}` },
          h('span', { class: entry.folder ? 'folder-icon' : 'file-icon-small' }),
          entry.folder ? h('span', {}, entry.folder) : mono(entry.file!.name),
          entry.file ? h('span', { class: 'mono listing-size' }, entry.file.size) : h('span', { class: 'listing-size' }, 'Pasta'),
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
        viewer.append(h('p', { class: 'viewer-title' }, mono(file.name), h('span', { class: 'drive-tag' }, 'Somente leitura')));
        if (file.image) {
          viewer.append(h('img', { src: `${base}${file.image}`, alt: 'Foto fictícia da orla, aberta direto da unidade H:', width: 1200, height: 800 }));
        } else viewer.append(h('pre', { class: 'viewer-text' }, file.text ?? ''));
        body.append(viewer);
      }
    }
    win.replaceChildren(
      h('div', { class: 'explorer-bar' }, h('span', {}, 'Explorador de Arquivos'), h('span', { class: 'explorer-dots', 'aria-hidden': 'true' })),
      h('nav', { class: 'explorer-path', 'aria-label': 'Caminho' }, ...crumbs),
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
    ctx.announce(`${next.name} aberto direto da unidade ${mountScene.drive}, sem extrair.`);
    win.querySelector<HTMLElement>('.listing-row.is-open')?.focus();
  }

  action.addEventListener('click', () => {
    mounted = !mounted;
    path = null;
    file = null;
    action.replaceChildren(...(mounted ? ['Desmontar ', mono(`${mountScene.drive}`)] : ['Montar ', mono(mountScene.archive)]));
    render(mounted);
    ctx.announce(
      mounted
        ? `${mountScene.archive} montado como unidade ${mountScene.drive}, somente leitura. Abra a unidade para navegar.`
        : `Unidade ${mountScene.drive} desmontada.`,
    );
  });

  render();
  return { destroy() {} };
}

// Snapshots incrementais

const stateLabels: Record<SnapshotFileState, string> = {
  novo: 'novo',
  alterado: 'alterado',
  igual: 'reaproveitado',
  removido: 'removido',
};

function snapshots(ctx: SceneContext): SceneHandle {
  const versions = snapshotScene.versions;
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
    h('div', { class: 'timeline' }, h('label', { for: 'snapshot-range', class: 'timeline-label' }, 'Linha do tempo de ', mono(snapshotScene.archive)), range, ticks),
  );

  const files = h('ul', { class: 'snap-files' });
  const strip = h('div', { class: 'block-strip', role: 'img' });
  const summary = h('p', { class: 'snap-summary' });
  ctx.stage.append(
    h(
      'div',
      { class: 'snapshots' },
      h('div', { class: 'snap-col' }, h('p', { class: 'stage-label' }, 'Arquivos na versão'), files),
      h(
        'div',
        { class: 'snap-col' },
        h('p', { class: 'stage-label' }, 'Blocos gravados'),
        strip,
        summary,
        h(
          'p',
          { class: 'snap-legend' },
          h('span', { class: 'block block-r' }),
          ' reaproveitado ',
          h('span', { class: 'block block-n' }),
          ' novo nesta versão',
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
      ...version.files.map(([name, state]) =>
        h('li', { class: `snap-file snap-${state}` }, h('span', { class: 'snap-glyph', 'aria-hidden': 'true' }), mono(name), h('span', { class: 'snap-state' }, stateLabels[state])),
      ),
    );
    const blocks = [...version.blocks];
    strip.replaceChildren(...blocks.map((kind, i) => h('span', { class: `block block-${kind}`, style: `--i:${i}` })));
    const reused = blocks.filter((kind) => kind === 'r').length;
    const fresh = blocks.length - reused;
    summary.replaceChildren(mono(`${reused}`), ' reaproveitados, ', mono(`${fresh}`), ` ${fresh === 1 ? 'novo' : 'novos'}`);
    strip.setAttribute('aria-label', `${reused} blocos reaproveitados e ${fresh} novos na versão ${version.label}`);
    ctx.announce(`Versão ${version.label}, ${version.date}: ${reused} blocos reaproveitados e ${fresh} novos.`);
  }

  range.addEventListener('input', () => select(Number(range.value)));
  render();
  return { destroy() {} };
}

// Compartilhamento P2P

function p2p(ctx: SceneContext): SceneHandle {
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
    h('p', { class: 'stage-label' }, 'Transferência ilustrativa de ', mono(p2pScene.file), ', ', mono(p2pScene.size)),
    h('div', { class: 'p2p-line' }, machine(p2pScene.from), track, machine(p2pScene.to)),
    h('div', { class: 'p2p-progress', role: 'progressbar', 'aria-label': 'Progresso da transferência', 'aria-valuemin': 0, 'aria-valuemax': total }, bar),
    h('div', { class: 'p2p-meta' }, count, message),
  );
  ctx.stage.append(scene);

  function render() {
    scene.dataset.state = state;
    bar.style.width = `${(done / total) * 100}%`;
    scene.querySelector('.p2p-progress')!.setAttribute('aria-valuenow', String(done));
    count.textContent = `${done} de ${total} blocos`;
    const texts = {
      idle: 'Os blocos saem com o hash de cada um e são conferidos na chegada.',
      running: 'Transferindo e conferindo cada bloco.',
      paused: `Conexão perdida com ${Math.round((pausedAt / total) * 100)}%. Os ${pausedAt} blocos conferidos ficam guardados.`,
      done: 'Transferência concluída. Todos os blocos chegaram e conferem.',
    };
    message.textContent = texts[state];
    const labels = { idle: label('p2p'), running: 'Simular interrupção', paused: 'Retomar', done: 'Transferir de novo' };
    action.textContent = labels[state];
  }

  function tick() {
    done = Math.min(total, done + 1);
    if (done >= total) {
      stop();
      state = 'done';
      ctx.announce('Transferência concluída. Todos os blocos conferem.');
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
      ctx.announce('Transferência iniciada.');
    } else if (state === 'running') {
      stop();
      state = 'paused';
      pausedAt = done;
      render();
      ctx.announce(`Conexão interrompida em ${done} de ${total} blocos.`);
    } else {
      ctx.announce(`Transferência retomada do bloco ${done + 1}, sem recomeçar.`);
      start();
    }
  });

  render();
  return { destroy: stop };
}

// Modo Camaleão

function chameleon(ctx: SceneContext): SceneHandle {
  const levels = chameleonScene.levels;
  const types = chameleonScene.types.map((type) => ({ ...type }));
  const bars = h('ul', { class: 'cham-bars' });
  for (const type of types.filter((item) => item.control)) {
    ctx.actions.append(
      segmented(
        `cham-${type.id}`,
        type.control!,
        levels.map((level) => ({ value: level.id, label: level.label })),
        type.level,
        (value) => {
          type.level = value;
          render();
          const level = levels.find((item) => item.id === value)!;
          ctx.announce(`${type.label}: prioridade ${level.label.toLowerCase()}, ${level.percent}% de redundância.`);
        },
      ),
    );
  }
  const max = Math.max(...levels.map((level) => level.percent));
  ctx.stage.append(
    h(
      'div',
      { class: 'chameleon' },
      h('p', { class: 'stage-label' }, 'Redundância RaptorQ por tipo de arquivo, com percentuais de exemplo'),
      bars,
    ),
  );

  function render() {
    bars.replaceChildren(
      ...types.map((type) => {
        const level = levels.find((item) => item.id === type.level)!;
        return h(
          'li',
          { class: 'cham-row' },
          h('span', { class: 'cham-name' }, type.label),
          h('span', { class: 'cham-track' }, h('span', { class: `cham-fill cham-${level.id}`, style: `--w:${(level.percent / max) * 100}%` })),
          h('span', { class: 'mono cham-value' }, `${level.percent}%`),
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
  const action = button(label('search'));
  ctx.actions.append(action);
  let timer = 0;
  const query = h('span', { class: 'search-query' });
  const results = h('div', { class: 'search-results' });
  ctx.stage.append(
    h(
      'div',
      { class: 'search' },
      h('div', { class: 'search-box' }, h('span', { class: 'search-icon', 'aria-hidden': 'true' }), query, h('span', { class: 'search-scope' }, 'em ', mono(searchScene.archive))),
      results,
    ),
  );

  function empty() {
    query.textContent = 'Buscar no conteúdo';
    query.classList.add('is-placeholder');
    results.replaceChildren(h('p', { class: 'search-empty' }, 'Use o exemplo para buscar dentro do pacote, sem extrair nada.'));
  }

  function receipt() {
    const r = searchScene.receipt;
    return h(
      'figure',
      { class: 'receipt', 'aria-label': 'Comprovante fictício de farmácia, com a linha reconhecida destacada' },
      h('p', { class: 'receipt-store' }, r.store),
      ...r.lines.map((line) => h('p', { class: line === r.highlight ? 'receipt-line is-hit' : 'receipt-line' }, line)),
      h('div', { class: 'receipt-items' }, ...r.items.map(([name, value]) => h('p', {}, h('span', {}, name), h('span', {}, value)))),
      h('p', { class: 'receipt-total' }, h('span', {}, 'TOTAL R$'), h('span', {}, r.total)),
    );
  }

  function show() {
    const [ocr, text] = searchScene.results;
    results.replaceChildren(
      h(
        'article',
        { class: 'result result-ocr' },
        h('p', { class: 'result-path' }, mono(ocr.path), h('span', { class: 'result-tag tag-dashed' }, ocr.tag)),
        receipt(),
      ),
      h(
        'article',
        { class: 'result' },
        h('p', { class: 'result-path' }, mono(text.path), h('span', { class: 'result-tag' }, text.tag)),
        h('p', { class: 'result-snippet' }, 'Guardei o ', h('mark', {}, 'comprovante da farmácia'), ' junto com as notas de março, na pasta de recibos.'),
      ),
    );
    ctx.announce('Dois resultados: um comprovante em imagem, lido por OCR como conceito, e uma anotação em Markdown.');
  }

  action.addEventListener('click', () => {
    window.clearInterval(timer);
    query.classList.remove('is-placeholder');
    const full = searchScene.query;
    if (ctx.reduced) {
      query.textContent = full;
      show();
      return;
    }
    let length = 0;
    query.textContent = '';
    results.replaceChildren(h('p', { class: 'search-empty' }, 'Buscando no índice local…'));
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
  let access = vaultScene.accesses[0].id;
  const list = h('ul', { class: 'vault-files' });
  const heading = h('p', { class: 'vault-access' });
  ctx.actions.append(
    segmented(
      'vault-access',
      'Acesso',
      vaultScene.accesses.map((item) => ({ value: item.id, label: item.label })),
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
      h('div', { class: 'vault-head' }, mono(vaultScene.archive), h('span', { class: 'result-tag tag-dashed' }, 'Proposta de pesquisa')),
      heading,
      list,
      h('p', { class: 'vault-note' }, 'Os arquivos do outro acesso não aparecem nem na listagem.'),
    ),
  );

  function render(changed = false) {
    const current = vaultScene.accesses.find((item) => item.id === access)!;
    heading.replaceChildren(h('span', { class: 'lock-icon', 'aria-hidden': 'true' }), `${current.label} aberto`, h('span', { class: 'vault-dots', 'aria-hidden': 'true' }, '••••••••'));
    list.replaceChildren(...current.files.map((name, i) => h('li', { style: `--i:${i}` }, h('span', { class: 'file-icon-small' }), mono(name))));
    list.classList.remove('is-swapping');
    if (changed && !ctx.reduced) {
      void list.offsetWidth;
      list.classList.add('is-swapping');
    }
    if (changed) ctx.announce(`${current.label}: ${current.files.length} arquivos visíveis. O outro conjunto fica oculto.`);
  }

  render();
  return { destroy() {} };
}

// Integração MCP

function mcp(ctx: SceneContext): SceneHandle {
  const action = button(mcpScene.prompt);
  ctx.actions.append(action);
  const lines = h('ol', { class: 'terminal-lines' });
  ctx.stage.append(
    h(
      'div',
      { class: 'terminal' },
      h('div', { class: 'terminal-bar' }, h('span', {}, 'Terminal ilustrativo'), mono(mcpScene.archive)),
      lines,
    ),
  );
  let timer = 0;

  function idle() {
    lines.replaceChildren(h('li', { class: 'terminal-line is-muted' }, mono('Aguardando um pedido ao agente.')));
  }

  function line(item: (typeof mcpScene.lines)[number]) {
    return h(
      'li',
      { class: `terminal-line who-${item.who || 'out'}` },
      item.who ? h('span', { class: 'mono terminal-who' }, item.who) : h('span', { class: 'terminal-who' }),
      h('span', { class: 'mono terminal-text' }, item.text),
    );
  }

  action.addEventListener('click', () => {
    window.clearInterval(timer);
    lines.replaceChildren();
    action.disabled = true;
    const all = mcpScene.lines;
    const finish = () => {
      action.disabled = false;
      action.textContent = 'Resumir de novo';
      ctx.announce(`Resumo do agente: ${all[all.length - 1].text}`);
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
