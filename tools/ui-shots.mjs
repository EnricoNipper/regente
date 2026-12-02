#!/usr/bin/env node
// Abre a interface no Chromium (pela devbridge), tira screenshots das telas e
// confere comportamentos básicos. Uso:
//   node tools/ui-shots.mjs [saida] [url]
// Precisa do Playwright: PLAYWRIGHT=/caminho/para/node_modules/playwright
import path from 'node:path';
import fs from 'node:fs';
import { createRequire } from 'node:module';

const out = path.resolve(process.argv[2] || 'docs/screenshots');
const base = process.argv[3] || 'http://127.0.0.1:7788/';
const pwPath = process.env.PLAYWRIGHT || path.join(process.env.HOME, 'pixforce/platapix/frontend-playwright-tests-data-streaming-platform/node_modules/playwright');
const require = createRequire(import.meta.url);
const { chromium } = require(pwPath);
fs.mkdirSync(out, { recursive: true });

const results = [];
const check = (name, ok, extra = '') => { results.push({ name, ok }); console.log(`${ok ? '✓' : '✗'} ${name}${extra ? ' · ' + extra : ''}`); };

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1600, height: 960 }, deviceScaleFactor: 1 });
const errors = [];
page.on('pageerror', e => errors.push(String(e)));
page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });

const shot = async (name) => { await page.waitForTimeout(900); await page.screenshot({ path: path.join(out, name + '.png') }); console.log('  → ' + name + '.png'); };
const rpc = (method, params = {}) => page.evaluate(([m, p]) => window.Reg.rpc(m, p), [method, params]);

await page.goto(base);
await page.waitForFunction(() => window.Reg && window.Reg.S.state && document.querySelectorAll('.term').length > 0, null, { timeout: 15000 });
await page.waitForTimeout(1500);

// mosaico
await rpc('view', { mode: 'mosaico' });
await page.waitForTimeout(800);
const termCount = await page.locator('.tiles .term').count();
check('mosaico mostra os 6 terminais', termCount === 6, String(termCount));
const overlap = await page.evaluate(() => {
  const rs = [...document.querySelectorAll('.tiles .term')].map(e => e.getBoundingClientRect());
  for (let i = 0; i < rs.length; i++) for (let j = i + 1; j < rs.length; j++) {
    const a = rs[i], b = rs[j];
    if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) return true;
  }
  return false;
});
check('mosaico sem sobreposição', !overlap);
const xtermText = await page.evaluate(() => [...window.Reg.views.values()].map(v => { const b = v.xterm.buffer.active; let s = ''; for (let i = 0; i < b.length; i++) s += (b.getLine(i)?.translateToString(true) || '') + '\n'; return s; }).join('|'));
check('terminais mostram a saída real do PTY', /Claude Code/.test(xtermText));
await shot('01-mosaico');

// fixar outro terminal na área 1
const revisor = await page.evaluate(() => window.Reg.floor().terminals.find(t => t.name === 'Revisor').id);
await rpc('pin', { target: revisor, area: 1 });
await page.waitForTimeout(900);
const pinned = await page.evaluate(id => {
  const el = document.querySelector(`.term[data-id="${id}"]`);
  return el.classList.contains('pinned') && el.getBoundingClientRect().width > 700;
}, revisor);
check('pin move o Revisor para a área 1 (grande)', pinned);
const execPinned = await page.evaluate(() => window.Reg.floor().terminals.find(t => t.name.startsWith('Executor')).pinned);
check('o Executor voltou para a grade', execPinned == null);
const exec = await page.evaluate(() => window.Reg.floor().terminals.find(t => t.name.startsWith('Executor')).id);
await rpc('pin', { target: exec, area: 1 });

// colmeia
await rpc('view', { mode: 'colmeia' });
await page.waitForTimeout(1100);
const centerOk = await page.evaluate(id => document.querySelector(`.term[data-id="${id}"]`).classList.contains('center'), exec);
check('colmeia põe o terminal fixado no centro', centerOk);
await shot('02-colmeia');

// canvas
await rpc('view', { mode: 'canvas' });
await page.waitForTimeout(600);
await page.evaluate(() => window.RegCanvas.fitAll());
await page.waitForTimeout(400);
check('canvas mostra os terminais no mundo', (await page.locator('#world .term').count()) === 6);
await shot('03-canvas');

// colmeia de volta, depois a paleta
await rpc('view', { mode: 'colmeia' });
await page.waitForTimeout(800);
await page.keyboard.press('Control+k');
await page.waitForTimeout(300);
check('Ctrl+K abre a paleta', await page.locator('.palette').isVisible());
await page.keyboard.type('fixar rev');
await shot('04-paleta');
await page.keyboard.press('Escape');

// troca de modo pelo atalho
const before = await page.evaluate(() => window.Reg.floor().mode);
await page.keyboard.press('Control+Alt+m');
await page.waitForTimeout(700);
const after = await page.evaluate(() => window.Reg.floor().mode);
check('Ctrl+Alt+M alterna o modo', before !== after, `${before} → ${after}`);
await rpc('view', { mode: 'mosaico' });

// folha de novo terminal
await page.click('#newTermBtn');
await page.waitForTimeout(500);
check('folha de novo terminal abre', await page.locator('.sheet').isVisible());
await shot('05-novo-terminal');
await page.keyboard.press('Escape');

// ilha
await page.click('#island');
await page.waitForTimeout(400);
check('a ilha abre a lista de agentes', await page.locator('.island-panel').isVisible());
await shot('06-ilha');
await page.mouse.click(400, 600);

// ajustes
for (const [sec, name] of [['roles', '07-ajustes-roles'], ['skills', '08-ajustes-skills'], ['flows', '09-ajustes-fluxos'], ['shortcuts', '10-ajustes-atalhos']]) {
  await page.evaluate(s => { window.Reg.closeLayer && document.querySelectorAll('.scrim').forEach(() => window.Reg.closeLayer()); window.RegSettings.open(s); }, sec);
  await page.waitForTimeout(900);
  await shot(name);
}
await page.waitForTimeout(300);
await page.evaluate(() => window.RegSettings.open('flows'));
await page.waitForTimeout(900);
const flowEditor = await page.locator('.set-detail textarea.editor').first().inputValue().catch(() => '');
check('ajustes › fluxos carrega o YAML', /nome:/.test(flowEditor));

// tema claro
await page.evaluate(() => { while (document.querySelector('.scrim')) window.Reg.closeLayer(); });
await rpc('settings.set', { theme: 'light' });
await page.waitForTimeout(700);
await shot('11-colmeia-claro'.replace('colmeia', 'mosaico'));
await rpc('settings.set', { theme: 'dark' });

check('sem erros de JavaScript', errors.length === 0, errors.slice(0, 3).join(' | '));
await browser.close();
const failed = results.filter(r => !r.ok).length;
console.log(`\n${results.length - failed}/${results.length} checagens ok`);
process.exit(failed ? 1 : 0);
