// Modo Canvas: terminais, notas, portais e árvores de arquivos soltos num plano
// infinito, com conexões. Arrastar pelo cabeçalho move; o canto redimensiona; o
// botão + na borda puxa uma conexão até outro nó.
(function () {
  'use strict';
  const R = () => window.Reg;
  let view = { x: 0, y: 0, zoom: 1 };
  let floorId = null;
  const nodes = new Map(); // id -> { el, kind }
  const noteCache = new Map();
  let saveViewTimer = null;

  function world() { return document.getElementById('world'); }
  function canvasEl() { return document.getElementById('canvas'); }
  function applyView() {
    world().style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.zoom})`;
    document.getElementById('zoomLabel').textContent = Math.round(view.zoom * 100) + '%';
    canvasEl().style.backgroundPosition = `${view.x}px ${view.y}px`;
    canvasEl().style.backgroundSize = `${24 * view.zoom}px ${24 * view.zoom}px`;
  }
  function persistView() {
    clearTimeout(saveViewTimer);
    saveViewTimer = setTimeout(() => R().rpc('canvas.view', { floor: floorId, ...view }).catch(() => {}), 400);
  }
  const toWorld = (cx, cy) => {
    const r = canvasEl().getBoundingClientRect();
    return { x: (cx - r.left - view.x) / view.zoom, y: (cy - r.top - view.y) / view.zoom };
  };

  // markdown mínimo (títulos, listas, tarefas, código, citações, links, negrito/itálico)
  function md(text) {
    const { esc } = R();
    const inline = s => esc(s)
      .replace(/`([^`]+)`/g, '<code>$1</code>')
      .replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
      .replace(/(^|[^*])\*([^*]+)\*/g, '$1<i>$2</i>')
      .replace(/\[([^\]]+)\]\((https?:[^)\s]+)\)/g, '<a href="$2" data-href="$2">$1</a>');
    const out = [];
    let list = null, code = null;
    const closeList = () => { if (list) { out.push(`</${list}>`); list = null; } };
    for (const raw of String(text || '').split('\n')) {
      if (code !== null) {
        if (/^```/.test(raw)) { out.push(`<pre><code>${esc(code)}</code></pre>`); code = null; } else code += (code ? '\n' : '') + raw;
        continue;
      }
      if (/^```/.test(raw)) { closeList(); code = ''; continue; }
      let m;
      if ((m = /^(#{1,3})\s+(.*)/.exec(raw))) { closeList(); out.push(`<h${m[1].length}>${inline(m[2])}</h${m[1].length}>`); }
      else if ((m = /^\s*[-*]\s+\[( |x)\]\s+(.*)/i.exec(raw))) { if (list !== 'ul') { closeList(); out.push('<ul style="list-style:none;padding-left:.2em">'); list = 'ul'; } out.push(`<li><input type="checkbox" disabled ${m[1].toLowerCase() === 'x' ? 'checked' : ''}>${inline(m[2])}</li>`); }
      else if ((m = /^\s*[-*]\s+(.*)/.exec(raw))) { if (list !== 'ul') { closeList(); out.push('<ul>'); list = 'ul'; } out.push(`<li>${inline(m[1])}</li>`); }
      else if ((m = /^\s*\d+[.)]\s+(.*)/.exec(raw))) { if (list !== 'ol') { closeList(); out.push('<ol>'); list = 'ol'; } out.push(`<li>${inline(m[1])}</li>`); }
      else if ((m = /^>\s?(.*)/.exec(raw))) { closeList(); out.push(`<blockquote>${inline(m[1])}</blockquote>`); }
      else if (!raw.trim()) { closeList(); }
      else { closeList(); out.push(`<p>${inline(raw)}</p>`); }
    }
    if (code !== null) out.push(`<pre><code>${esc(code)}</code></pre>`);
    closeList();
    return out.join('');
  }

  function place(el, rect) {
    el.style.transform = '';
    el.style.left = rect.x + 'px';
    el.style.top = rect.y + 'px';
    el.style.width = rect.w + 'px';
    el.style.height = rect.h + 'px';
  }

  function nodeShell(id, kind, glyph, title, color, extra = []) {
    const { h } = R();
    const el = h('div', { class: 'node', dataset: { id, kind } });
    el.style.setProperty('--c', R().hexRgb(color));
    el.append(
      h('header', { class: 'node-head' }, h('span', { class: 'glyph' }, glyph), h('b', { title }, title), h('span', { class: 'grow' }), ...extra),
      h('div', { class: 'node-body' }),
      h('div', { class: 'handle', title: 'Conectar' }, '+'),
      h('div', { class: 'resize' }),
    );
    return el;
  }

  async function loadNote(n, el) {
    const body = el.querySelector('.node-body');
    try {
      const r = await R().rpc('note', { action: 'get', id: n.id });
      noteCache.set(n.id, r.content);
      if (!body.querySelector('textarea')) body.innerHTML = md(r.content) || '<p style="color:var(--label-3)">Nota vazia. Clique duas vezes para escrever.</p>';
    } catch (e) { body.textContent = e.message; }
  }
  function editNote(n, el) {
    const { h } = R();
    const body = el.querySelector('.node-body');
    if (body.querySelector('textarea')) return;
    const ta = h('textarea', { spellcheck: 'false' });
    ta.value = noteCache.get(n.id) || '';
    body.replaceChildren(ta);
    ta.focus();
    const save = async () => {
      const content = ta.value;
      if (content !== noteCache.get(n.id)) {
        try { const r = await R().rpc('note', { action: 'save', id: n.id, content }); noteCache.set(n.id, content); if (r.text && r.text.includes('mudou')) R().toast(r.text); } catch (e) { R().toast(e.message, true); }
      }
      body.innerHTML = md(content);
    };
    ta.addEventListener('blur', save);
    ta.addEventListener('keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); ta.blur(); } });
  }

  async function fillTree(container, dir, depth) {
    const { h } = R();
    try {
      const r = await R().rpc('fs.list', { dir });
      container.replaceChildren(...r.entries.map(en => {
        const full = r.dir.replace(/\/$/, '') + '/' + en.name;
        const rowEl = h('div', { class: 'tree-row', style: { paddingLeft: depth * 14 + 4 + 'px' }, title: full },
          h('span', { class: 'tw' }, en.dir ? '▸' : ''), h('span', {}, en.dir ? '📁' : '📄'), h('span', {}, en.name));
        const kids = h('div');
        rowEl.addEventListener('click', e => {
          e.stopPropagation();
          if (en.dir) {
            const open = rowEl.dataset.open === '1';
            rowEl.dataset.open = open ? '0' : '1';
            rowEl.firstChild.textContent = open ? '▸' : '▾';
            if (open) kids.replaceChildren(); else fillTree(kids, full, depth + 1);
          } else {
            R().menu([
              { title: en.name },
              /\.(md|txt|markdown)$/i.test(en.name) && { icon: '✎', label: 'Abrir como nota (edita o arquivo)', action: () => R().act('note', { action: 'import', file: full }) },
              { icon: '⧉', label: 'Copiar caminho', action: () => { R().post({ t: 'clipboard-set', text: full }); R().toast('Caminho copiado'); } },
            ], { x: e.clientX, y: e.clientY });
          }
        });
        return h('div', {}, rowEl, kids);
      }), ...(r.truncated ? [h('div', { class: 'tree-row', style: { color: 'var(--label-3)' } }, '… mais itens')] : []));
    } catch (e) { container.textContent = e.message; }
  }

  function buildNode(kind, item) {
    const { h, act, confirmBox, promptBox, menu } = R();
    if (kind === 'note') {
      const more = h('button', { class: 'tbtn', title: 'Opções' }, '•••');
      const el = nodeShell(item.id, kind, '✎', item.name, item.color || '#FFD60A', [item.locked && h('span', { class: 'chip gray' }, '🔒'), more]);
      el.querySelector('.node-body').classList.add('md');
      el.querySelector('.node-body').addEventListener('dblclick', () => editNote(item, el));
      el.querySelector('.node-body').addEventListener('click', e => { const a = e.target.closest('a[data-href]'); if (a) { e.preventDefault(); R().post({ t: 'open-url', url: a.dataset.href }); } });
      more.addEventListener('click', e => {
        e.stopPropagation();
        menu([
          { title: item.name },
          { icon: '✎', label: 'Editar', action: () => editNote(item, el) },
          { icon: '🔒', label: item.locked ? 'Destravar' : 'Travar (agentes só leem)', action: () => act('note', { action: 'save', id: item.id, content: noteCache.get(item.id) || '', locked: !item.locked }) },
          { icon: 'Aa', label: 'Renomear…', action: async () => { const n = await promptBox('Renomear nota', 'Com nome fixo, a nota não muda de nome quando a primeira linha muda.', item.name, 'Renomear'); if (n && n.trim()) act('arrange', { target: item.id, name: n.trim() }); } },
          { icon: '●', label: 'Cor', sub: R().COLORS.map(([c, l]) => ({ label: l, action: () => act('arrange', { target: item.id, color: c }) })) },
          { sep: true },
          { icon: '✕', label: 'Apagar nota…', danger: true, action: async () => { if (await confirmBox(`Apagar "${item.name}"?`, 'A nota sai do canvas. Uma cópia fica nos backups; arquivos importados ficam no disco.', 'Apagar', true)) act('node.remove', { id: item.id }); } },
        ], e.currentTarget);
      });
      loadNote(item, el);
      return el;
    }
    // árvore de arquivos
    const el = nodeShell(item.id, 'tree', '▤', item.dir, '#30D158', [h('button', { class: 'tbtn', title: 'Remover', onclick: e => { e.stopPropagation(); act('node.remove', { id: item.id }); } }, '✕')]);
    fillTree(el.querySelector('.node-body'), item.dir, 0);
    return el;
  }

  function drawWires(f) {
    const svg = document.getElementById('wires');
    const center = id => {
      const n = nodes.get(id);
      if (!n) return null;
      const el = n.el;
      return { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight };
    };
    const ns = 'http://www.w3.org/2000/svg';
    svg.replaceChildren();
    for (const c of f.connections) {
      const a = center(c.a), b = center(c.b);
      if (!a || !b) continue;
      const ax = a.x + a.w, ay = a.y + a.h / 2, bx = b.x, by = b.y + b.h / 2;
      const flip = bx < ax;
      const [x1, y1, x2, y2] = flip ? [a.x, ay, b.x + b.w, by] : [ax, ay, bx, by];
      const dx = Math.max(60, Math.abs(x2 - x1) / 2) * (flip ? -1 : 1);
      const d = `M${x1},${y1} C${x1 + dx},${y1} ${x2 - dx},${y2} ${x2},${y2}`;
      const colorOf = id => { const t = f.terminals.find(x => x.id === id); return t ? t.color : (f.notes.find(x => x.id === id)?.color || '#0A84FF'); };
      const hit = document.createElementNS(ns, 'path');
      hit.setAttribute('d', d);
      hit.setAttribute('class', 'hit');
      hit.addEventListener('click', e => R().menu([{ title: 'Conexão' }, { icon: '✂', label: 'Desconectar', danger: true, action: () => R().act('node.disconnect', { a: c.a, b: c.b }) }], { x: e.clientX, y: e.clientY }));
      const p = document.createElementNS(ns, 'path');
      p.setAttribute('d', d);
      p.setAttribute('stroke', colorOf(c.a));
      p.style.filter = `drop-shadow(0 0 4px ${colorOf(c.a)}66)`;
      svg.append(hit, p);
    }
  }

  function render(f, views, modeChanged) {
    const w = world();
    if (floorId !== f.id || modeChanged) {
      floorId = f.id;
      view = { x: f.view?.x || 0, y: f.view?.y || 0, zoom: f.view?.zoom || 1 };
    }
    applyView();
    const want = new Set();
    for (const t of f.terminals) {
      const v = views.get(t.id);
      if (!v) continue;
      want.add(t.id);
      if (v.el.parentElement !== w) w.append(v.el);
      v.el.classList.remove('collapsed', 'center');
      v.el.style.zIndex = '';
      v.el.style.transition = 'none';
      if (!v.el.classList.contains('dragging')) place(v.el, t.canvas);
      nodes.set(t.id, { el: v.el, kind: 'term' });
      v.scheduleFit();
    }
    for (const pt of f.portals) {
      const pv = R().portalViews.get(pt.id);
      if (!pv) continue;
      want.add(pt.id);
      if (pv.el.parentElement !== w) w.append(pv.el);
      pv.el.classList.remove('collapsed', 'center');
      pv.el.style.zIndex = '';
      pv.el.style.transition = 'none';
      if (!pv.el.classList.contains('dragging')) place(pv.el, pt.canvas);
      nodes.set(pt.id, { el: pv.el, kind: 'pview' });
    }
    const others = [...f.notes.map(n => ['note', n]), ...f.filetrees.map(t => ['tree', t])];
    for (const [kind, item] of others) {
      want.add(item.id);
      let n = nodes.get(item.id);
      const sig = JSON.stringify([item.name, item.url, item.color, item.locked, item.dir]);
      if (n && n.sig !== sig) { n.el.remove(); n = null; }
      if (!n) { n = { el: buildNode(kind, item), kind, sig }; nodes.set(item.id, n); w.append(n.el); }
      if (!n.el.classList.contains('dragging')) place(n.el, item.canvas);
    }
    for (const [id, n] of nodes) if (!want.has(id)) { if (n.kind !== 'term' && n.kind !== 'pview') n.el.remove(); nodes.delete(id); }
    drawWires(f);
  }

  function leave(views) {
    for (const [id, n] of nodes) if (n.kind !== 'term' && n.kind !== 'pview') n.el.remove();
    nodes.clear();
    document.getElementById('wires').replaceChildren();
    for (const v of views.values()) { v.el.style.left = v.el.style.top = '0px'; }
  }

  function reloadNote(id) {
    const n = nodes.get(id);
    const f = R().floor();
    const item = f && f.notes.find(x => x.id === id);
    if (n && item) loadNote(item, n.el);
  }

  function reveal(id) {
    const n = nodes.get(id);
    if (!n) return;
    const c = canvasEl().getBoundingClientRect();
    view.x = c.width / 2 - (n.el.offsetLeft + n.el.offsetWidth / 2) * view.zoom;
    view.y = c.height / 2 - (n.el.offsetTop + n.el.offsetHeight / 2) * view.zoom;
    applyView();
    persistView();
  }

  function fitAll() {
    const f = R().floor();
    const rects = [...f.terminals, ...f.notes, ...f.portals, ...f.filetrees].map(x => x.canvas);
    if (!rects.length) return;
    const minX = Math.min(...rects.map(r => r.x)), minY = Math.min(...rects.map(r => r.y));
    const maxX = Math.max(...rects.map(r => r.x + r.w)), maxY = Math.max(...rects.map(r => r.y + r.h));
    const c = canvasEl().getBoundingClientRect();
    view.zoom = Math.max(0.2, Math.min(1.2, Math.min((c.width - 80) / (maxX - minX), (c.height - 120) / (maxY - minY))));
    view.x = (c.width - (maxX - minX) * view.zoom) / 2 - minX * view.zoom;
    view.y = (c.height - 40 - (maxY - minY) * view.zoom) / 2 - minY * view.zoom;
    applyView();
    persistView();
  }

  function zoomAt(factor, cx, cy) {
    const c = canvasEl().getBoundingClientRect();
    cx = cx ?? c.left + c.width / 2; cy = cy ?? c.top + c.height / 2;
    const before = toWorld(cx, cy);
    view.zoom = Math.max(0.2, Math.min(2.5, view.zoom * factor));
    view.x = cx - c.left - before.x * view.zoom;
    view.y = cy - c.top - before.y * view.zoom;
    applyView();
    persistView();
  }

  // ---------- interação ----------
  function setup() {
    const cv = canvasEl();
    cv.addEventListener('wheel', e => {
      // Ctrl+scroll dá zoom no canvas mesmo com o mouse sobre um terminal ou nota.
      if (e.ctrlKey) {
        e.preventDefault();
        e.stopPropagation();
        zoomAt(Math.exp(-e.deltaY * 0.0022), e.clientX, e.clientY);
        return;
      }
      if (e.target.closest('.term-body, .node-body')) return;
      e.preventDefault();
      view.x -= e.deltaX; view.y -= e.deltaY; applyView(); persistView();
    }, { passive: false, capture: true });

    cv.addEventListener('mousedown', e => {
      if (e.button !== 0) return;
      const handle = e.target.closest('.handle');
      const resize = e.target.closest('.resize');
      const head = e.target.closest('.node-head, .term-head');
      const nodeEl = e.target.closest('.node, .term');
      if (handle && nodeEl) return startConnect(e, nodeEl);
      if (resize && nodeEl) return startResize(e, nodeEl);
      if (head && nodeEl && !e.target.closest('button, input')) return startMove(e, nodeEl);
      if (!nodeEl) return startPan(e);
    });

    document.querySelector('.canvas-tools').addEventListener('click', async e => {
      const b = e.target.closest('button');
      if (!b) return;
      const c = cv.getBoundingClientRect();
      const mid = toWorld(c.left + c.width / 2, c.top + c.height / 2);
      const { act, promptBox, floor } = R();
      if (b.dataset.zoom === 'in') zoomAt(1.2);
      else if (b.dataset.zoom === 'out') zoomAt(1 / 1.2);
      else if (b.dataset.zoom === 'reset') { view.zoom = 1; applyView(); persistView(); }
      else if (b.dataset.zoom === 'fit') fitAll();
      else if (b.dataset.add === 'note') act('note', { action: 'create', content: '# Nova nota\n', x: mid.x - 160, y: mid.y - 120 });
      else if (b.dataset.add === 'tree') { const d = await promptBox('Árvore de arquivos', 'Pasta para mostrar no canvas.', floor().dir, 'Adicionar'); if (d) act('filetree.create', { dir: d, x: mid.x - 150, y: mid.y - 180 }); }
      else if (b.dataset.add === 'portal') R().newPortal();
    });
  }

  function itemOf(id) {
    const f = R().floor();
    return f.terminals.find(x => x.id === id) || f.notes.find(x => x.id === id) || f.portals.find(x => x.id === id) || f.filetrees.find(x => x.id === id);
  }

  function startPan(e) {
    const cv = canvasEl();
    cv.classList.add('panning');
    const sx = e.clientX - view.x, sy = e.clientY - view.y;
    const move = ev => { view.x = ev.clientX - sx; view.y = ev.clientY - sy; applyView(); };
    const up = () => { cv.classList.remove('panning'); removeEventListener('mousemove', move); removeEventListener('mouseup', up); persistView(); };
    addEventListener('mousemove', move);
    addEventListener('mouseup', up);
  }

  function startMove(e, el) {
    const id = el.dataset.id;
    const item = itemOf(id);
    if (!item) return;
    e.preventDefault();
    const start = { ...item.canvas };
    const p0 = toWorld(e.clientX, e.clientY);
    el.classList.add('dragging');
    const move = ev => {
      const p = toWorld(ev.clientX, ev.clientY);
      item.canvas.x = Math.round(start.x + p.x - p0.x);
      item.canvas.y = Math.round(start.y + p.y - p0.y);
      place(el, item.canvas);
      drawWires(R().floor());
    };
    const up = () => {
      el.classList.remove('dragging');
      removeEventListener('mousemove', move);
      removeEventListener('mouseup', up);
      R().rpc('node.move', { id, ...item.canvas }).catch(err => R().toast(err.message, true));
    };
    addEventListener('mousemove', move);
    addEventListener('mouseup', up);
  }

  function startResize(e, el) {
    const id = el.dataset.id;
    const item = itemOf(id);
    if (!item) return;
    e.preventDefault();
    e.stopPropagation();
    const start = { ...item.canvas };
    const p0 = toWorld(e.clientX, e.clientY);
    el.classList.add('dragging');
    const move = ev => {
      const p = toWorld(ev.clientX, ev.clientY);
      item.canvas.w = Math.max(220, Math.round(start.w + p.x - p0.x));
      item.canvas.h = Math.max(140, Math.round(start.h + p.y - p0.y));
      place(el, item.canvas);
      drawWires(R().floor());
    };
    const up = () => {
      el.classList.remove('dragging');
      removeEventListener('mousemove', move);
      removeEventListener('mouseup', up);
      R().rpc('node.move', { id, ...item.canvas }).catch(err => R().toast(err.message, true));
      const v = R().views.get(id);
      v && v.scheduleFit();
    };
    addEventListener('mousemove', move);
    addEventListener('mouseup', up);
  }

  function startConnect(e, el) {
    e.preventDefault();
    e.stopPropagation();
    const svg = document.getElementById('wires');
    const ns = 'http://www.w3.org/2000/svg';
    const temp = document.createElementNS(ns, 'path');
    temp.setAttribute('class', 'temp');
    svg.append(temp);
    const x1 = el.offsetLeft + el.offsetWidth, y1 = el.offsetTop + el.offsetHeight / 2;
    let target = null;
    const move = ev => {
      const p = toWorld(ev.clientX, ev.clientY);
      temp.setAttribute('d', `M${x1},${y1} C${x1 + 80},${y1} ${p.x - 80},${p.y} ${p.x},${p.y}`);
      const under = document.elementFromPoint(ev.clientX, ev.clientY)?.closest('.node, .term');
      if (target && target !== under) target.classList.remove('selected');
      target = under && under !== el ? under : null;
      target && target.classList.add('selected');
    };
    const up = () => {
      removeEventListener('mousemove', move);
      removeEventListener('mouseup', up);
      temp.remove();
      if (target) {
        target.classList.remove('selected');
        R().act('node.connect', { a: el.dataset.id, b: target.dataset.id }, 'Conectados');
      }
    };
    addEventListener('mousemove', move);
    addEventListener('mouseup', up);
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', setup);
  else setup();

  window.RegCanvas = { render, leave, reloadNote, reveal, fitAll };
})();
