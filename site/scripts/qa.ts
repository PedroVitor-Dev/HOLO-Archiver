// Validação do site num navegador real, sem baixar navegador: usa o Edge ou o Chrome instalado.
//
//   node scripts/qa.ts [URL]          padrão http://localhost:4321/
//   HOLO_QA_BROWSER=caminho\do\navegador.exe node scripts/qa.ts
//
// Percorre a demonstração da esfera, as sete abas do roadmap, o menu do celular, a versão sem
// WebGL, o movimento reduzido e a seção de download em 1440, 768 e 360 px. As capturas ficam
// em qa-output/. Termina com código 1 se alguma verificação falhar.
import { existsSync } from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';
import type { Browser, Page } from 'puppeteer-core';

const url = process.argv[2] ?? 'http://localhost:4321/';
const out = new URL('../qa-output/', import.meta.url);
const candidates = [
  process.env.HOLO_QA_BROWSER,
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
].filter((item): item is string => !!item);
const executablePath = candidates.find((item) => existsSync(item));
if (!executablePath) {
  console.error('Nenhum navegador encontrado. Defina HOLO_QA_BROWSER.');
  process.exit(2);
}

const failures: string[] = [];
const notes: string[] = [];

function check(condition: unknown, message: string) {
  if (condition) notes.push(`ok  ${message}`);
  else failures.push(message);
}

async function shot(page: Page, name: string, fullPage = false) {
  await page.screenshot({ path: fileFor(name), fullPage });
}

async function phase(page: Page, value: string, timeout = 8000) {
  await page.waitForFunction((v) => document.querySelector<HTMLElement>('[data-demo]')?.dataset.phase === v, { timeout }, value);
}

async function open(browser: Browser, width: number, height: number, mobile: boolean, query = '') {
  const page = await browser.newPage();
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  page.on('console', (message) => {
    if (message.type() === 'error' && !message.text().startsWith('Failed to load resource')) errors.push(message.text());
  });
  page.on('response', (response) => {
    if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`);
  });
  await page.setViewport({ width, height, deviceScaleFactor: 1, isMobile: mobile, hasTouch: mobile });
  await page.goto(url + query, { waitUntil: 'networkidle0' });
  return { page, errors };
}

async function noOverflow(page: Page, label: string) {
  const sizes = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth, inner: window.innerWidth }));
  check(sizes.scroll <= sizes.inner, `${label}: sem rolagem horizontal (${sizes.scroll} <= ${sizes.inner})`);
}

async function demoFlow(page: Page, label: string, expectRenderer: 'gl' | 'css', autoplay = true) {
  await page.evaluate(() => document.querySelector('[data-demo]')?.scrollIntoView({ block: 'center' }));
  if (expectRenderer === 'gl') {
    await page
      .waitForFunction(() => document.querySelector<HTMLElement>('[data-demo]')?.dataset.renderer === 'gl', { timeout: 10000 })
      .catch(() => undefined);
  } else await new Promise((resolve) => setTimeout(resolve, 1500));
  const renderer = await page.$eval('[data-demo]', (element) => (element as HTMLElement).dataset.renderer);
  check(renderer === expectRenderer, `${label}: cena em ${expectRenderer} (veio ${renderer})`);
  await new Promise((resolve) => setTimeout(resolve, 1400));
  const stage = await page.$('[data-stage]');
  await stage?.screenshot({ path: fileFor(`${label}-1-esfera`) });

  if (expectRenderer === 'gl') {
    // Girar a esfera arrastando em diagonal e depois pelas setas do teclado.
    const box = await stage!.boundingBox();
    if (box) {
      const cx = box.x + box.width / 2;
      const cy = box.y + box.height * 0.42;
      await page.mouse.move(cx - 90, cy + 40);
      await page.mouse.down();
      await page.mouse.move(cx + 90, cy - 50, { steps: 14 });
      await page.mouse.up();
      await new Promise((resolve) => setTimeout(resolve, 900));
      const dragged = await page.$eval('[data-stage]', (element) => Number((element as HTMLElement).dataset.rotation ?? 0));
      check(dragged >= 20, `${label}: arrastar gira a esfera (${dragged}°)`);
      await stage?.screenshot({ path: fileFor(`${label}-1b-girada`) });
      const phase = await page.$eval('[data-demo]', (element) => (element as HTMLElement).dataset.phase);
      check(phase === 'loose', `${label}: girar não comprime nem muda a fase`);
      await page.focus('.stage-gl');
      await page.keyboard.press('Home');
      await new Promise((resolve) => setTimeout(resolve, 1500));
      const home = await page.$eval('[data-stage]', (element) => Number((element as HTMLElement).dataset.rotation ?? -1));
      check(home === 0, `${label}: Home volta a esfera de frente (${home}°)`);
      await page.keyboard.press('ArrowRight');
      await page.keyboard.press('ArrowRight');
      await new Promise((resolve) => setTimeout(resolve, 900));
      const keyed = await page.$eval('[data-stage]', (element) => Number((element as HTMLElement).dataset.rotation ?? 0));
      check(keyed >= 15, `${label}: as setas do teclado giram a esfera (${keyed}°)`);
    }
  }

  await page.click('[data-action="compress"]');
  await new Promise((resolve) => setTimeout(resolve, 900));
  await stage?.screenshot({ path: fileFor(`${label}-2-pressao`) });
  await phase(page, 'sealed');
  await new Promise((resolve) => setTimeout(resolve, 1500));
  await stage?.screenshot({ path: fileFor(`${label}-3-selado`) });
  const sealed = await page.evaluate(() => ({
    focus: document.activeElement?.getAttribute('data-action'),
    label: document.querySelector('[data-sealed]')?.textContent?.replace(/\s+/g, ' ').trim(),
    step: document.querySelector<HTMLElement>('[data-hero]')?.dataset.step,
  }));
  check(sealed.focus === 'open', `${label}: o foco vai para Abrir exemplo.holo`);
  check(sealed.label?.includes('exemplo.holo'), `${label}: aparece exemplo.holo`);
  check(sealed.step === 'open', `${label}: o título destaca Abra.`);

  await page.click('[data-action="open"]');
  await phase(page, 'open');
  await new Promise((resolve) => setTimeout(resolve, 700));
  await stage?.screenshot({ path: fileFor(`${label}-4-painel-pdf`) });
  const opened = await page.evaluate(() => ({
    focus: document.activeElement?.id,
    visible: document.querySelector('[data-panel]')?.hasAttribute('data-visible'),
  }));
  check(opened.visible && opened.focus === 'entry-pdf', `${label}: o painel abre com o foco no PDF`);

  await page.click('[data-entry="image"]');
  await new Promise((resolve) => setTimeout(resolve, 500));
  await stage?.screenshot({ path: fileFor(`${label}-5-painel-imagem`) });
  const image = await page.$eval('[data-preview-for="image"] img', (img) => (img as HTMLImageElement).naturalWidth);
  check(image > 0, `${label}: a prévia da imagem carrega`);

  await page.click('[data-entry="video"]');
  if (!autoplay) {
    // Com movimento reduzido o vídeo não toca sozinho: só fica pronto quando alguém aperta o play.
    await page.$eval('[data-preview-for="video"] video', (v) => void (v as HTMLVideoElement).play());
  }
  await page
    .waitForFunction(() => (document.querySelector('[data-preview-for="video"] video') as HTMLVideoElement)?.readyState >= 2, {
      timeout: 6000,
    })
    .catch(() => undefined);
  await stage?.screenshot({ path: fileFor(`${label}-6-painel-video`) });
  const video = await page.$eval('[data-preview-for="video"] video', (v) => (v as HTMLVideoElement).readyState);
  check(video >= 2, `${label}: o vídeo de demonstração carrega (readyState ${video})`);

  await page.click('[data-action="reset"]');
  await new Promise((resolve) => setTimeout(resolve, 1200));
  const reset = await page.evaluate(() => ({
    phase: document.querySelector<HTMLElement>('[data-demo]')?.dataset.phase,
    focus: (document.activeElement as HTMLInputElement | null)?.value,
    panel: (document.querySelector('[data-panel]') as HTMLElement).hidden,
  }));
  check(reset.phase === 'loose' && reset.focus === 'pdf' && reset.panel, `${label}: Reiniciar volta ao início com o foco no primeiro controle`);

  // Teclado: o controle de pressão chega a 100% com End.
  await page.focus('[data-pressure]');
  await page.keyboard.press('End');
  await phase(page, 'sealed');
  check(true, `${label}: a pressão pelo teclado sela o arquivo`);
  await page.click('[data-action="reset"]');
  await new Promise((resolve) => setTimeout(resolve, 800));
}

function fileFor(name: string) {
  return fileURLToPath(new URL(`${name}.png`, out));
}

async function roadmapFlow(page: Page, label: string, mobile: boolean) {
  await page.evaluate(() => document.getElementById('roadmap')?.scrollIntoView());
  await page.waitForFunction(() => !!document.querySelector('[data-roadmap-stage] > :not(.stage-loading)'), { timeout: 8000 });
  const ids = await page.$$eval('[data-roadmap-tab]', (tabs) => tabs.map((tab) => (tab as HTMLElement).dataset.roadmapTab!));
  check(ids.length === 7, `${label}: sete abas no roadmap`);
  for (const id of ids) {
    if (mobile) await page.select('[data-roadmap-select]', id);
    else await page.click(`[data-roadmap-tab="${id}"]`);
    await new Promise((resolve) => setTimeout(resolve, 300));
    const panel = `#rm-panel-${id}`;
    const visible = await page.$eval(panel, (element) => !(element as HTMLElement).hidden);
    check(visible, `${label}: a aba ${id} mostra o próprio texto`);
    const button = await page.$(`${panel} [data-rm-actions] button`);
    if (button) {
      await button.click();
      await new Promise((resolve) => setTimeout(resolve, id === 'mcp' ? 4200 : id === 'p2p' ? 2600 : 1200));
      if (id === 'p2p') {
        await button.click();
        await new Promise((resolve) => setTimeout(resolve, 500));
        const paused = await page.$eval('.p2p', (element) => (element as HTMLElement).dataset.state);
        check(paused === 'paused', `${label}: a transferência P2P pode ser interrompida`);
        await button.click();
        await new Promise((resolve) => setTimeout(resolve, 1200));
      }
      if (id === 'mount') {
        await page.click('.drive-holo');
        await page.click('.listing-row');
        await new Promise((resolve) => setTimeout(resolve, 200));
        await page.click('.listing-row');
        await new Promise((resolve) => setTimeout(resolve, 300));
        const viewer = await page.$('.viewer');
        check(!!viewer, `${label}: o disco virtual abre um arquivo de exemplo`);
      }
    } else {
      const radio = await page.$(`${panel} [data-rm-actions] input[type="radio"]:not(:checked)`);
      if (radio) await radio.click();
      const range = await page.$(`${panel} [data-rm-actions] input[type="range"]`);
      if (range) {
        await range.focus();
        await page.keyboard.press('Home');
      }
      await new Promise((resolve) => setTimeout(resolve, 700));
    }
    const stage = await page.$('[data-roadmap-stage]');
    await stage?.screenshot({ path: fileFor(`${label}-roadmap-${id}`) });
  }
}

async function run() {
  await mkdir(out, { recursive: true });
  const browser = await puppeteer.launch({
    executablePath,
    headless: true,
    args: ['--ignore-gpu-blocklist', '--enable-unsafe-swiftshader', '--autoplay-policy=no-user-gesture-required'],
  });
  const sizes = [
    { label: 'desktop-1440', width: 1440, height: 900, mobile: false },
    { label: 'tablet-768', width: 768, height: 1024, mobile: false },
    { label: 'celular-360', width: 360, height: 780, mobile: true },
  ];
  for (const size of sizes) {
    const { page, errors } = await open(browser, size.width, size.height, size.mobile);
    await new Promise((resolve) => setTimeout(resolve, 2500));
    await shot(page, `${size.label}-0-primeira-dobra`);
    await noOverflow(page, size.label);
    await demoFlow(page, size.label, 'gl');
    await roadmapFlow(page, size.label, size.width < 960);
    await page.evaluate(() => document.getElementById('download')?.scrollIntoView());
    await new Promise((resolve) => setTimeout(resolve, 500));
    await (await page.$('#download'))?.screenshot({ path: fileFor(`${size.label}-download`) });
    const shown = await page.evaluate(() => ({
      href: document.querySelector<HTMLAnchorElement>('[data-primary-link]')?.href ?? null,
      sha: document.querySelector('[data-fact="sha"]')?.textContent?.trim() ?? '',
      sumHref: document.querySelector<HTMLAnchorElement>('[data-fact="sha-link"]')?.href ?? null,
      hero: document.querySelector('.hero-ctas a')?.getAttribute('href'),
    }));
    check(shown.hero === '#download', `${size.label}: Baixar HOLO leva à seção de download`);
    if (shown.href) {
      // Os links apontam para o GitHub; a conferência sai do Node, como faria um visitante.
      const file = await fetch(shown.href, { headers: { Range: 'bytes=0-0' }, redirect: 'follow' });
      await file.body?.cancel();
      check(file.status === 200 || file.status === 206, `${size.label}: o botão principal baixa ${shown.href.split('/').pop()}`);
      if (shown.sumHref && shown.sha) {
        const sum = await fetch(shown.sumHref, { redirect: 'follow' }).then((response) => response.text());
        check(sum.trim().toLowerCase().startsWith(shown.sha), `${size.label}: o SHA-256 da página confere com o .sha256 publicado`);
      }
    } else {
      const empty = await page.$eval('#download', (element) => element.textContent ?? '');
      check(/Download ainda indisponível|Consultar releases no GitHub/.test(empty), `${size.label}: sem release, a seção explica o que fazer`);
    }
    if (size.mobile) {
      await page.evaluate(() => window.scrollTo(0, 0));
      await page.click('.nav-toggle');
      await new Promise((resolve) => setTimeout(resolve, 300));
      await shot(page, `${size.label}-menu`);
      const menu = await page.evaluate(() => ({
        expanded: document.querySelector('.nav-toggle')?.getAttribute('aria-expanded'),
        links: [...document.querySelectorAll<HTMLAnchorElement>('#nav-list a')]
          .filter((a) => a.offsetParent)
          .map((a) => a.getAttribute('href')),
      }));
      check(menu.expanded === 'true' && menu.links.length === 6 && menu.links.includes('#jogos'),
        `${size.label}: o menu abre com os seis links, incluindo Jogos`);
      await page.keyboard.press('Escape');
      const closed = await page.$eval('.nav-toggle', (element) => element.getAttribute('aria-expanded'));
      check(closed === 'false', `${size.label}: Esc fecha o menu`);
    }
    await noOverflow(page, `${size.label} depois das interações`);
    await shot(page, `${size.label}-pagina`, true);
    check(errors.length === 0, `${size.label}: sem erros no console${errors.length ? `: ${errors.join(' | ')}` : ''}`);
    await page.close();
  }

  // Versão em HTML e CSS: pedida pela URL e com movimento reduzido.
  {
    const { page, errors } = await open(browser, 1440, 900, false, '?render=css');
    await demoFlow(page, 'css-forcado', 'css');
    check(errors.length === 0, 'css-forcado: sem erros no console');
    await page.close();
  }
  {
    const page = await browser.newPage();
    await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
    await page.setViewport({ width: 360, height: 780, isMobile: true, hasTouch: true });
    await page.goto(url, { waitUntil: 'networkidle0' });
    await demoFlow(page, 'movimento-reduzido', 'css', false);
    await page.close();
  }
  await browser.close();

  // Sem WebGL.
  const plain = await puppeteer.launch({ executablePath, headless: true, args: ['--disable-webgl', '--disable-3d-apis'] });
  {
    const page = await plain.newPage();
    await page.setViewport({ width: 768, height: 1024 });
    await page.goto(url, { waitUntil: 'networkidle0' });
    await demoFlow(page, 'sem-webgl', 'css');
    await page.close();
  }
  await plain.close();

  console.log(notes.join('\n'));
  if (failures.length) {
    console.error(`\n${failures.length} falha(s):\n- ${failures.join('\n- ')}`);
    process.exit(1);
  }
  console.log(`\nTudo certo. Capturas em ${fileURLToPath(out)}`);
}

await run();
