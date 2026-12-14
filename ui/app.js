// Regente · interface principal.
// Fala com o daemon por linhas JSON (pela ponte do app GTK ou, no navegador, pela
// ponte de desenvolvimento em tools/devbridge.mjs). O estado vem inteiro do daemon;
// aqui só desenhamos e mandamos pedidos.
(() => {
  'use strict';

  // append/replaceChildren do DOM viram texto com false/null/undefined; aqui eles
  // são ignorados, para os filhos condicionais (`cond && el`) funcionarem
  for (const proto of [Element.prototype, DocumentFragment.prototype]) {
    for (const name of ['append', 'replaceChildren', 'prepend']) {
      const orig = proto[name];
      proto[name] = function (...kids) { return orig.apply(this, kids.flat().filter(k => k != null && k !== false && k !== '')); };
    }
  }
  const $ = (sel, el = document) => el.querySelector(sel);
  const h = (tag, attrs = {}, ...kids) => {
    // svg must live in the SVG namespace, otherwise its children are never drawn
    const el = tag === 'svg' ? document.createElementNS('http://www.w3.org/2000/svg', 'svg') : document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v == null || v === false) continue;
      if (k === 'class') el.setAttribute('class', v);
      else if (k === 'html') el.innerHTML = v;
      else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
      else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
      else if (k === 'dataset') Object.assign(el.dataset, v);
      else el.setAttribute(k, v === true ? '' : v);
    }
    for (const kid of kids.flat()) {
      if (kid == null || kid === false) continue;
      el.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
    }
    return el;
  };
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const START = window.__REGENTE_START__ || {};

  // ---------- ponte ----------
  let post;
  if (window.ipc && window.ipc.postMessage) {
    post = m => window.ipc.postMessage(JSON.stringify(m));
  } else {
    // navegador comum: ponte de desenvolvimento (SSE + POST)
    post = m => {
      if (m.t === 'send') fetch('/send', { method: 'POST', body: m.line }).catch(() => {});
      else if (m.t === 'clipboard-set') navigator.clipboard?.writeText(m.text).catch(() => {});
      else if (m.t === 'clipboard-get') navigator.clipboard?.readText().then(t => window.__clip(m.id, t)).catch(() => window.__clip(m.id, ''));
      else if (m.t === 'open-url' || m.t === 'portal-show') window.open(m.url, '_blank');
    };
    const es = new EventSource('/events');
    es.onmessage = ev => {
      const msg = JSON.parse(ev.data);
      if (msg.kind === 'daemon') window.__daemon(msg.ok);
      else if (msg.kind === 'lines') window.__rx(msg.lines);
    };
    es.onerror = () => window.__daemon(false);
  }

  // ---------- rpc ----------
  let nextId = 1;
  const pending = new Map();
  function rpc(method, params = {}) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject, method });
      post({ t: 'send', line: JSON.stringify({ id, method, params }) });
      setTimeout(() => {
        if (pending.has(id)) { pending.delete(id); reject(new Error('o daemon não respondeu')); }
      }, method === 'flow' || method === 'floor' ? 180000 : 60000);
    });
  }
  async function act(method, params, okMsg) {
    try {
      const r = await rpc(method, params);
      if (okMsg) toast(typeof okMsg === 'function' ? okMsg(r) : okMsg);
      return r;
    } catch (e) {
      toast(e.message || String(e), true);
      throw e;
    }
  }
  const clipWaiters = new Map();
  window.__clip = (id, text) => { const w = clipWaiters.get(id); clipWaiters.delete(id); w && w(text); };
  function clipboardRead() {
    return new Promise(res => { const id = nextId++; clipWaiters.set(id, res); post({ t: 'clipboard-get', id }); });
  }

  window.__rx = lines => {
    for (const line of lines) {
      let msg = line;
      if (typeof line === 'string') { try { msg = JSON.parse(line); } catch { continue; } }
      if (msg.event) { onEvent(msg.event, msg.data); continue; }
      const p = pending.get(msg.id);
      if (!p) continue;
      pending.delete(msg.id);
      msg.ok ? p.resolve(msg.result) : p.reject(new Error(msg.error || 'erro'));
    }
  };
  window.__daemon = ok => {
    S.connected = ok;
    const c = $('#conn');
    c.classList.toggle('ok', ok);
    c.lastElementChild.textContent = ok ? 'conectado' : 'sem daemon';
    if (ok && !S.subscribed) { S.subscribed = true; subscribe(); }
    if (!ok) S.subscribed = false;
  };
  async function subscribe() {
    try {
      const snap = await rpc('subscribe', { ui: !!window.ipc });
      applySnapshot(snap);
      loadFlows();
      loadKit();
      loadUsage(false);
      handleStart();
    } catch (e) { toast('não consegui falar com o daemon: ' + e.message, true); }
  }

  // ---------- estado ----------
  const S = {
    state: null, runtime: {}, connected: false, focused: null, peek: null,
    flows: [], attnMsg: null, started: false,
  };
  const ws = () => S.state && (S.state.workspaces.find(w => w.id === S.state.active_workspace) || S.state.workspaces[0]);
  const floor = () => { const w = ws(); return w && (w.floors.find(f => f.id === w.active_floor) || w.floors[0]); };
  const status = id => (S.runtime[id] && S.runtime[id].status) || 'parado';
  // Client-side clock of when each terminal entered its current state (the daemon
  // does not send one, so it restarts when the window is reopened).
  const since = new Map();
  function trackSince() {
    const now = Date.now();
    for (const id of Object.keys(S.runtime)) {
      const st = status(id), prev = since.get(id);
      if (!prev || prev.st !== st) since.set(id, { st, at: now });
    }
  }
  // short form for cards: 40s, 12m, 1h 05m
  const fmtShort = ms => {
    const s = Math.max(0, Math.floor(ms / 1000));
    if (s < 60) return `${s}s`;
    if (s < 3600) return `${Math.floor(s / 60)}m`;
    return `${Math.floor(s / 3600)}h ${String(Math.floor((s % 3600) / 60)).padStart(2, '0')}m`;
  };
  const fmtElapsed = ms => {
    const s = Math.max(0, Math.floor(ms / 1000));
    if (s < 60) return `${s}s`;
    if (s < 3600) return `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`;
    return `${Math.floor(s / 3600)}h ${String(Math.floor((s % 3600) / 60)).padStart(2, '0')}m`;
  };
  const roleOf = t => t.role && S.state.roles.find(r => r.id === t.role);
  const hexRgb = hex => {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex || '');
    if (!m) return '242 167 127';
    const n = parseInt(m[1], 16);
    return `${n >> 16} ${(n >> 8) & 255} ${n & 255}`;
  };
  const ordered = f => [...f.terminals].sort((a, b) => ((a.pinned ?? 99) - (b.pinned ?? 99)) || (a.order - b.order));
  const STATUS_LABEL = { trabalhando: 'trabalhando', ocioso: 'ocioso', atencao: 'precisa de você', encerrado: 'encerrado', parado: 'parado' };

  function applySnapshot(snap) {
    if (!snap) return;
    const before = S.state;
    S.state = snap.state;
    S.runtime = snap.runtime || S.runtime;
    S.ui = snap.ui;
    if (!before || before.active_workspace !== S.state.active_workspace) S.focused = null;
    render();
  }

  function onEvent(ev, data) {
    switch (ev) {
      case 'state': applySnapshot(data); break;
      case 'runtime': S.runtime = data; renderStatuses(); break;
      case 'output': { const v = views.get(data.id); v && v.output(data.b64, data.seq); break; }
      case 'restart': { const v = views.get(data.id); v && v.reattach(); break; }
      case 'exit': renderStatuses(); break;
      case 'attention': {
        const t = findTerm(data.id);
        if (t) {
          // não abre o painel sozinho: a cápsula muda de texto e cor
          S.attnMsg = { id: data.id, text: data.message || `${t.term.name} precisa de você`, at: Date.now() };
          renderIsland();
          setTimeout(() => {
            if (S.attnMsg && Date.now() - S.attnMsg.at > 5000) { S.attnMsg = null; renderIsland(); }
          }, 5200);
        }
        renderStatuses();
        break;
      }
      case 'focus': goToTerm(data.id); break;
      case 'note': window.RegCanvas && window.RegCanvas.reloadNote(data.id); break;
      case 'ui': break;
    }
  }

  function findTerm(id) {
    for (const w of S.state?.workspaces || []) for (const f of w.floors) for (const t of f.terminals) if (t.id === id) return { ws: w, floor: f, term: t };
    return null;
  }

  // ---------- glass look ("fake glass": wallpaper + CSS blur) ----------
  // Defaults: opacity 0.45, blur 28px. Stored per machine in localStorage.
  const Glass = {
    get opacity() { const v = parseFloat(localStorage.getItem('regente.glass.opacity')); return isFinite(v) ? v : 0.45; },
    get blur() { const v = parseFloat(localStorage.getItem('regente.glass.blur')); return isFinite(v) ? v : 28; },
    set(opacity, blur) {
      if (opacity != null) localStorage.setItem('regente.glass.opacity', String(opacity));
      if (blur != null) localStorage.setItem('regente.glass.blur', String(blur));
      Glass.apply();
    },
    apply() {
      const a = Glass.opacity, b = Glass.blur, st = document.documentElement.style;
      st.setProperty('--glass-a', a.toFixed(2));
      st.setProperty('--glass-pane-a', Math.min(0.94, a + 0.3).toFixed(2));
      st.setProperty('--glass-idle-a', Math.min(0.9, a + 0.15).toFixed(2));
      st.setProperty('--glass-blur', `${b}px`);
      st.setProperty('--glass-blur-pane', `${Math.round(b / 2)}px`);
    },
    // Loads the desktop wallpaper served by the app at /wallpaper. If it is missing
    // the page keeps the solid rgb(37,38,43) background.
    loadWallpaper() {
      const img = new Image();
      img.onload = () => {
        document.documentElement.style.setProperty('--wallpaper', 'url(/wallpaper)');
        document.documentElement.dataset.wall = '1';
      };
      img.onerror = () => { delete document.documentElement.dataset.wall; };
      img.src = '/wallpaper?' + Date.now();
    },
  };
  window.RegGlass = Glass;
  // xterm measures cells when it opens: re-measure once the bundled fonts finish loading
  document.fonts && document.fonts.addEventListener('loadingdone', () => {
    for (const v of views.values()) { v.xterm.options.fontFamily = v.xterm.options.fontFamily + ' '; v.xterm.options.fontFamily = v.xterm.options.fontFamily.trim(); v.scheduleFit(); }
  });
  Glass.apply();
  Glass.loadWallpaper();

  // ---------- terminais (xterm.js) ----------
  const views = new Map();
  const b64ToBytes = b64 => { const s = atob(b64); const out = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i); return out; };
  const bytesToB64 = bytes => { let s = ''; for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000)); return btoa(s); };
  const enc = new TextEncoder();

  function xtermTheme() {
    const light = document.documentElement.dataset.theme === 'light';
    return light
      ? { background: '#fbfbfd', foreground: '#1c1c1e', cursor: '#007aff', cursorAccent: '#fff', selectionBackground: 'rgba(0,122,255,.25)',
          black: '#1c1c1e', red: '#d70015', green: '#248a3d', yellow: '#a05a00', blue: '#0040dd', magenta: '#8944ab', cyan: '#0071a4', white: '#8e8e93',
          brightBlack: '#636366', brightRed: '#ff3b30', brightGreen: '#34c759', brightYellow: '#ff9500', brightBlue: '#007aff', brightMagenta: '#af52de', brightCyan: '#32ade6', brightWhite: '#3a3a3c' }
      : { background: 'rgba(30,31,35,0)', foreground: '#D4D5DB', cursor: '#F4F4F6', cursorAccent: '#1E1F23', selectionBackground: 'rgba(79,139,255,.35)',
          black: '#1c1c1e', red: '#ff453a', green: '#30d158', yellow: '#ffd60a', blue: '#0a84ff', magenta: '#bf5af2', cyan: '#64d2ff', white: '#d1d1d6',
          brightBlack: '#636366', brightRed: '#ff6961', brightGreen: '#4cd964', brightYellow: '#ffe066', brightBlue: '#409cff', brightMagenta: '#da8fff', brightCyan: '#70d7ff', brightWhite: '#ffffff' };
  }

  document.addEventListener('keydown', e => {
    if (e.key !== 'Escape') return;
    for (const v of views.values()) if (v.zoomed) { v.setZoom(false); e.preventDefault(); break; }
  }, true);

  // Claude Code footer / status lines that carry no content for the card preview
  const RICH_FOOTER = /auto mode|shift\+tab|bypass permissions|accept edits on|plan mode on|\? for shortcuts|esc to interrupt|tab to cycle|ctrl\+[a-z] to |← \d+ agents?/i;

  class TermView {
    constructor(t) {
      this.id = t.id;
      this.attached = false;
      this.seq = 0;
      this.queue = [];
      this.cols = 0; this.rows = 0;
      this.el = h('article', { class: 'term', dataset: { id: t.id } });
      this.head = h('header', { class: 'term-head' });
      this.body = h('div', { class: 'term-body' });
      this.sum = h('span', { class: 'tsum' });
      this.mini = false; this.zoomed = false;
      this.miniName = h('div', { class: 'mini-name' });
      this.miniStat = h('div', { class: 'mini-stat' });
      this.miniLines = h('div', { class: 'mini-lines' });
      this.miniView = h('div', { class: 'mini-view' }, this.miniName, this.miniStat, this.miniLines,
        h('div', { class: 'mini-hint' }, 'clique para abrir'));
      this.rich = false; this.exitCode = null; this.modelInfo = null;
      this.rvLines = h('div', { class: 'rv-lines' });
      this.rvMeta = h('div', { class: 'rv-meta' });
      this.rvInput = h('input', { class: 'rv-input', type: 'text', placeholder: 'Responder… (Enter envia, Esc cancela)', spellcheck: 'false' });
      this.rvReply = h('div', { class: 'rv-reply' }, this.rvInput);
      this.rvInput.addEventListener('keydown', e => {
        e.stopPropagation();
        if (e.key === 'Enter' && this.rvInput.value.trim()) {
          this.send(enc.encode(this.rvInput.value + '\r'));
          this.rvInput.value = '';
          this.setReplying(false);
        } else if (e.key === 'Escape') this.setReplying(false);
      });
      this.rvInput.addEventListener('blur', () => { if (!this.rvInput.value) this.setReplying(false); });
      const act2 = (title, svg, fn) => h('button', { class: 'rv-act', title, onclick: e => { e.stopPropagation(); fn(); }, html: svg });
      this.rvActions = h('div', { class: 'rv-actions' },
        act2('Responder rápido', '<svg viewBox="0 0 20 20"><path d="M8 5L3 10l5 5M3 10h9a5 5 0 0 1 5 5v1"/></svg>', () => this.setReplying(true)),
        act2('Focar neste card', '<svg viewBox="0 0 20 20"><rect x="3" y="3.5" width="9" height="13" rx="2"/><path d="M15 7v6M18 10h-6" transform="translate(-1 0)"/></svg>', () => { if (!this.promote()) this.setZoom(true); }),
        act2('Ampliar', '<svg viewBox="0 0 20 20"><path d="M4 8V4h4M16 8V4h-4M4 12v4h4M16 12v4h-4"/></svg>', () => this.setZoom(true)),
        h('button', { class: 'rv-act', title: 'Opções', onclick: e => { e.stopPropagation(); termMenu(this.id, e.currentTarget); },
          html: '<svg viewBox="0 0 20 20"><circle cx="5" cy="10" r="1.3" fill="currentColor" stroke="none"/><circle cx="10" cy="10" r="1.3" fill="currentColor" stroke="none"/><circle cx="15" cy="10" r="1.3" fill="currentColor" stroke="none"/></svg>' }));
      this.richView = h('div', { class: 'rich-view' }, this.rvLines, this.rvMeta, this.rvReply);
      this.head.addEventListener('dblclick', e => { if (!e.target.closest('button')) this.setZoom(!this.zoomed); });
      // right-click on the header opens the terminal menu in every state (collapsed cards hide the ••• button)
      this.head.addEventListener('contextmenu', e => { e.preventDefault(); e.stopPropagation(); termMenu(this.id, { x: e.clientX, y: e.clientY }); });
      this.el.append(this.head, this.body, this.miniView, this.richView, this.rvActions, h('div', { class: 'handle', title: 'Conectar (arraste até outro nó)' }, '+'), h('div', { class: 'resize' }));
      this.xterm = new window.Terminal({
        fontFamily: getComputedStyle(document.documentElement).getPropertyValue('--mono').trim() || 'monospace',
        fontSize: 13.5, lineHeight: 1.75, cursorBlink: true, scrollback: 8000, allowProposedApi: true, allowTransparency: true,
        theme: xtermTheme(), macOptionIsMeta: true, rightClickSelectsWord: true,
      });
      this.fit = new window.FitAddon.FitAddon();
      this.xterm.loadAddon(this.fit);
      try { this.xterm.loadAddon(new window.WebLinksAddon.WebLinksAddon((ev, uri) => post({ t: 'open-url', url: uri }))); } catch {}
      this.xterm.open(this.body);
      // shell integration (OSC 133;D;<code>) gives the last exit code for free, when the shell emits it
      try { this.xterm.parser.registerOscHandler(133, d => { const m = /^D;(\d+)/.exec(d); if (m) this.exitCode = +m[1]; return false; }); } catch {}
      // WebGL só no Chromium (ou com localStorage regente.webgl=1): no WebKitGTK
      // alguns terminais ficam em branco com ele
      const webkit = /AppleWebKit/.test(navigator.userAgent) && !/Chrome/.test(navigator.userAgent);
      if (localStorage.getItem('regente.webgl') === '1' || (!webkit && localStorage.getItem('regente.webgl') !== '0')) try {
        const gl = new window.WebglAddon.WebglAddon();
        gl.onContextLoss(() => gl.dispose());
        this.xterm.loadAddon(gl);
      } catch {}
      this.xterm.attachCustomKeyEventHandler(ev => this.keyHandler(ev));
      this.xterm.onData(d => this.send(enc.encode(d)));
      this.xterm.onBinary(d => { const b = new Uint8Array(d.length); for (let i = 0; i < d.length; i++) b[i] = d.charCodeAt(i) & 255; this.send(b); });
      this.xterm.textarea && this.xterm.textarea.addEventListener('focus', () => setFocused(this.id));
      this.el.addEventListener('mousedown', () => setFocused(this.id), true);
      // no mosaico com foco, o último terminal clicado vai para a área de foco 1
      this.el.addEventListener('click', e => {
        if (e.target.closest('button, input, .handle, .resize')) return;
        const f = floor();
        if (this.mini && !(f && f.mode === 'mosaico' && f.area_mosaico !== 'so-mosaico')) { this.setZoom(true); return; }
        this.promote();
      });
      this.ro = new ResizeObserver(() => this.scheduleFit());
      this.ro.observe(this.body);
      this.update(t);
    }
    // In Mosaico with focus areas: move this terminal to Area 1 (earlier ones step down).
    // Returns false when nothing was done (not Mosaico, no focus preset, or already focused).
    promote() {
      const f = floor();
      if (!f || f.mode !== 'mosaico' || f.area_mosaico === 'so-mosaico') return false;
      const t = this.t;
      if (!t) return false;
      // how many focus areas the preset shows; a pin above that is not in focus
      const n = { 'dois-focos': 2, 'dois-focos-topo': 2, 'quatro-focos': 4 }[f.area_mosaico] || 1;
      if (t.pinned && t.pinned <= n) return false;
      (async () => {
        for (let j = n - 1; j >= 1; j--) {
          const x = f.terminals.find(y => y.pinned === j);
          if (x) await act('pin', { target: x.id, area: j + 1 });
        }
        await act('pin', { target: this.id, area: 1 });
      })().catch(() => {});
      return true;
    }
    keyHandler(ev) {
      if (ev.type !== 'keydown') return true;
      const combo = comboOf(ev);
      if (combo === 'Ctrl+Shift+C') { const s = this.xterm.getSelection(); if (s) post({ t: 'clipboard-set', text: s }); return false; }
      if (combo === 'Ctrl+Shift+V') { clipboardRead().then(t => t && this.xterm.paste(t)); return false; }
      if (shortcutAction(combo) || combo === 'Ctrl+Alt+B' || combo === 'Ctrl+Alt+F') return false; // tratado no documento
      return true;
    }
    send(bytes) {
      if (!this.attached) return;
      rpc('term.input', { id: this.id, b64: bytesToB64(bytes) }).catch(e => this.showError(e.message));
    }
    update(t) {
      this.t = t;
      this.el.style.setProperty('--c', hexRgb(t.color));
      const role = roleOf(t);
      const st = status(t.id);
      // roles as quiet uppercase text (replaces the coloured chips)
      const roles = [role && role.name, t.maestro && 'Maestro', t.pinned && `Área ${t.pinned}`].filter(Boolean).join(' · ');
      this.head.replaceChildren(
        h('span', { class: 'tdot' }),
        h('span', { class: 'tname', title: t.name }, t.name),
        roles && h('span', { class: 'trole' }, roles),
        this.sum,
        h('span', { class: `tstat ${st}` }, h('i'), this.statText(st)),
        h('button', { class: 'tbtn', title: 'Ampliar (duplo clique no cabeçalho; Esc volta)', onclick: e => { e.stopPropagation(); this.setZoom(!this.zoomed); } },
          h('svg', { viewBox: '0 0 20 20', html: '<path d="M4 8V4h4M16 8V4h-4M4 12v4h4M16 12v4h-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>' })),
        h('button', { class: 'tbtn', title: 'Opções', onclick: e => { e.stopPropagation(); termMenu(t.id, e.currentTarget); } },
          h('svg', { viewBox: '0 0 20 20', html: '<circle cx="5" cy="10" r="1.3" fill="currentColor"/><circle cx="10" cy="10" r="1.3" fill="currentColor"/><circle cx="15" cy="10" r="1.3" fill="currentColor"/>' })),
      );
      this.el.classList.toggle('pinned', !!t.pinned);
      this.refreshSummary();
      this.el.classList.toggle('attn', st === 'atencao');
      this.markStatus(st);
    }
    // right-hand label: waiting -> "Aguardando você", idle -> "ocioso", else elapsed time
    statText(st) {
      if (this.rich) {
        const x = since.get(this.id), t = x ? fmtShort(Date.now() - x.at) : '';
        if (st === 'atencao') return `aguardando você${t ? ' há ' + t : ''}`;
        if (st === 'ocioso') return `ocioso${t ? ' há ' + t : ''}`;
        if (st === 'trabalhando') return `trabalhando${t ? ' ' + t : ''}`;
      }
      if (st === 'atencao') return 'Aguardando você';
      if (st === 'trabalhando') { const x = since.get(this.id); return x ? fmtElapsed(Date.now() - x.at) : 'trabalhando'; }
      return STATUS_LABEL[st] || st;
    }
    markStatus(st) {
      for (const c of [...this.el.classList]) if (c.startsWith('st-')) this.el.classList.remove(c);
      this.el.classList.add('st-' + st);
    }
    setStatus() {
      const st = status(this.id);
      const s = this.head.querySelector('.tstat');
      if (s) { s.className = `tstat ${st}`; s.lastChild.textContent = this.statText(st); }
      this.el.classList.toggle('attn', st === 'atencao');
      this.markStatus(st);
      this.miniStat.textContent = STATUS_LABEL[st] || st;
      if (this.rich && st !== this.richSt) this.renderRich();
    }
    // últimas linhas com texto (ignora bordas de TUI e linhas vazias)
    lastLines(n) {
      const out = [], b = this.xterm.buffer.active;
      for (let i = b.length - 1; i >= 0 && out.length < n && i > b.length - 400; i--) {
        const raw = b.getLine(i)?.translateToString(true) || '';
        const txt = raw.replace(/[\s─-╿▀-▟]+/g, ' ').trim();
        if (txt.length < 2) continue;
        out.unshift(raw.replace(/^[\s│┃║]+|[\s│┃║]+$/g, ''));
      }
      return out;
    }
    // ---- rich card (idle / waiting panels shown as a preview) ----
    // Reads the terminal buffer and returns {lines, meta}. Lines are logical (wrapped
    // rows joined), without TUI borders, the Claude Code footer or the empty prompt.
    analyze(waiting) {
      const b = this.xterm.buffer.active, total = b.length;
      const rows = [];
      for (let i = Math.max(0, total - 300); i < total; i++) {
        const l = b.getLine(i);
        if (l) rows.push({ wrapped: l.isWrapped, text: l.translateToString(false) });
      }
      const logical = [];
      for (const r of rows) {
        if (r.wrapped && logical.length) logical[logical.length - 1] += r.text;
        else logical.push(r.text);
      }
      const raw = logical.map(x => x.replace(/\s+$/, ''));
      const lines = [];
      for (let l of raw) {
        l = l.replace(/^[\s│┃║|]+|[\s│┃║|]+$/g, '');
        if (!l || /^[\s\u2500-\u257f\u2580-\u259f]*$/.test(l)) continue;
        if (RICH_FOOTER.test(l)) continue;
        if (!waiting && /^[>❯›]/.test(l)) continue;       // empty prompt / echoed input
        if (/[$#%]\s*$/.test(l) && !/\s[$#%]\s+\S/.test(l)) continue; // bare shell prompt
        l = l.replace(/^[●⏺⎿✻✽✢✳∗⏵·]+\s*/, '');
        if (l && lines[lines.length - 1] !== l) lines.push(l);
      }
      const meta = {};
      // model / effort: banner near the top, or a status line near the bottom
      if (!this.modelInfo) {
        const head = [];
        for (let i = 0; i < Math.min(total, 80); i++) head.push(b.getLine(i)?.translateToString(true) || '');
        const text = head.join('\n') + '\n' + raw.slice(-12).join('\n');
        const m = /\b(Opus|Sonnet|Haiku)\s*(\d+(?:\.\d+)?)/i.exec(text);
        const e = /\b(low|medium|high|xhigh|max)\s+effort\b|effort[:\s]+(low|medium|high|xhigh|max)\b/i.exec(text);
        if (m) this.modelInfo = `${m[1]} ${m[2]}${e ? ' · ' + (e[1] || e[2]) : ''}`.toUpperCase();
      }
      if (this.modelInfo) meta.model = this.modelInfo;
      const ag = /(\d+)\s+agents?\b/i.exec(raw.slice(-8).join('\n'));
      if (ag) meta.agents = `${ag[1]} ${+ag[1] === 1 ? 'agent' : 'agents'}`;
      const isAgent = /claude|codex|gemini|aider|opencode|amp\b|cursor-agent/i.test(this.t.command || '');
      if (!isAgent) {
        for (let i = raw.length - 1; i >= 0; i--) {
          const m = /[$#%❯]\s+(\S.*)$/.exec(raw[i]);
          if (m) { meta.cmd = m[1].trim(); break; }
        }
        if (this.exitCode != null) meta.exit = this.exitCode;
      }
      return { lines, meta };
    }
    setRich(on, r) {
      const was = this.rich;
      this.rich = !!on;
      this.el.classList.toggle('rich', this.rich);
      if (this.rich) { this.richW = r.w; this.richH = r.h; this.renderRich(); }
      else if (was) this.setReplying(false);
      if (was !== this.rich) this.setStatus();
    }
    setReplying(on) {
      this.el.classList.toggle('replying', !!on);
      if (on) setTimeout(() => this.rvInput.focus(), 0);
    }
    renderRich() {
      if (!this.rich || !this.t) return;
      const st = status(this.id);
      this.richSt = st;
      const waiting = st === 'atencao';
      const { lines, meta } = this.analyze(waiting);
      // how many preview rows fit: header 40px, meta row 28px, paddings 14px, 18px per row
      const rowsFit = Math.max(1, Math.min(8, Math.floor(((this.richH || 96) - 40 - 28 - 14) / 18)));
      const cpl = Math.max(20, Math.floor(((this.richW || 300) - 44) / 7.2)); // 12px mono ~ 7.2px/char
      const pick = [];
      let used = 0;
      for (let i = lines.length - 1; i >= 0 && used < rowsFit; i--) {
        const need = Math.max(1, Math.ceil(lines[i].length / cpl));
        if (used + need > rowsFit) {
          if (!pick.length) pick.unshift('…' + lines[i].slice(-(rowsFit * cpl - 1))); // one long line: keep its end
          break;
        }
        pick.unshift(lines[i]);
        used += need;
      }
      this.rvLines.className = 'rv-lines' + (waiting ? ' waiting' : '');
      this.rvLines.replaceChildren(...(pick.length ? pick.map(l => h('div', {}, l)) : [h('div', { class: 'rv-empty' }, 'sem saída ainda')]));
      const dirName = ((this.t.dir || '').replace(/\/+$/, '').split('/').pop()) || '';
      const f = floor();
      const chips = [
        dirName && ['dir', dirName], f && f.branch && ['branch', '⎇ ' + f.branch],
        meta.model && ['model', meta.model], meta.agents && ['agents', meta.agents],
        meta.cmd && ['cmd', '$ ' + meta.cmd], meta.exit != null && ['exit' + (meta.exit ? ' bad' : ''), 'exit ' + meta.exit],
      ].filter(Boolean);
      this.rvMeta.replaceChildren(...chips.map(([k, v]) => h('span', { class: 'rv-chip ' + k, title: v }, v)));
    }
    refreshSummary() {
      if (!this.t) return;
      if (this.rich) this.renderRich();
      if (!this.mini) return;
      const lines = this.lastLines(this.mini ? 4 : 1);
      this.sum.textContent = lines.length ? lines[lines.length - 1] : '';
      this.sum.title = this.sum.textContent;
      this.miniName.textContent = this.t.name;
      this.miniStat.textContent = STATUS_LABEL[status(this.id)] || '';
      this.miniLines.replaceChildren(...lines.map(l => h('div', {}, l)));
    }
    setMini(on) {
      on = !!on && !this.zoomed;
      if (on === this.mini) return;
      this.mini = on;
      this.el.classList.toggle('mini', on);
      this.refreshSummary();
      if (!on) this.scheduleFit();
    }
    setZoom(on) {
      if (on === this.zoomed) return;
      if (on) for (const v of views.values()) if (v !== this && v.zoomed) v.setZoom(false);
      this.zoomed = on;
      this.el.classList.toggle('zoomed', on);
      if (on) { this.mini = false; this.el.classList.remove('mini'); this.xterm.focus(); }
      else if (this.lastMini) this.setMini(true);
      this.scheduleFit();
      setTimeout(() => this.doFit(), 250);
    }
    async attach() {
      if (this.attaching) return;
      this.attaching = true;
      this.doFit();
      try {
        const r = await rpc('term.attach', { id: this.id, cols: this.xterm.cols, rows: this.xterm.rows });
        this.xterm.reset();
        if (r.b64) this.xterm.write(b64ToBytes(r.b64));
        this.seq = r.seq || 0;
        this.attached = true;
        for (const [b64, seq] of this.queue) if (seq > this.seq) { this.xterm.write(b64ToBytes(b64)); this.seq = seq; }
        this.queue = [];
        this.overlay(null);
        if (START.debug) setTimeout(() => { const b = this.xterm.buffer.active; let s = ''; for (let i = 0; i < b.length; i++) s += b.getLine(i).translateToString(true); post({ t: 'log', msg: `attach ${this.t.name} bytes=${(r.b64 || '').length} cols=${this.xterm.cols} rows=${this.xterm.rows} texto=${s.trim().slice(0, 60)} dom=${(this.body.querySelector('.xterm-rows')?.textContent || '').trim().slice(0, 40)}` }); }, 1500);
        if (r.error) this.showError(r.error);
        this.cols = 0;
        this.doFit();
        // o WebKitGTK às vezes não repinta as linhas escritas antes do layout final
        setTimeout(() => this.xterm.refresh(0, this.xterm.rows - 1), 650);
      } catch (e) {
        this.showError(e.message);
      }
      this.attaching = false;
    }
    reattach() { this.attached = false; this.queue = []; this.attach(); }
    output(b64, seq) {
      if (!this.attached) { this.queue.push([b64, seq]); return; }
      if (seq && seq <= this.seq) return;
      this.seq = seq || this.seq;
      this.xterm.write(b64ToBytes(b64));
      clearTimeout(this.sumTimer);
      this.sumTimer = setTimeout(() => this.refreshSummary(), 500);
    }
    showError(msg) {
      this.overlay(h('div', {}, h('p', {}, msg), h('button', { class: 'gray-btn', onclick: () => act('term.restart', { id: this.id }).then(() => this.reattach()) }, 'Reiniciar')));
    }
    overlay(node) {
      this.body.querySelector('.term-overlay')?.remove();
      if (node) this.body.append(h('div', { class: 'term-overlay' }, node));
    }
    scheduleFit() {
      clearTimeout(this.fitTimer);
      this.fitTimer = setTimeout(() => this.doFit(), 70);
    }
    doFit() {
      if (!this.body.isConnected || (this.el.classList.contains('collapsed') && !this.zoomed) || this.mini) return;
      try {
        let dims = this.fit.proposeDimensions();
        if (!dims || !isFinite(dims.cols) || dims.cols < 2) return;
        // terminal pequeno: reduz a fonte para manter ~80 colunas e evitar quebra de linhas
        const base = this.baseFs || 13.5, cur = this.xterm.options.fontSize;
        const want = Math.round(Math.max(8, Math.min(base, cur * dims.cols / 80)) * 2) / 2;
        if (want !== cur) {
          this.xterm.options.fontSize = want;
          dims = this.fit.proposeDimensions() || dims;
        }
        const cols = Math.max(10, dims.cols), rows = Math.max(3, dims.rows);
        if (cols !== this.xterm.cols || rows !== this.xterm.rows) this.xterm.resize(cols, rows);
        if (this.attached && (cols !== this.cols || rows !== this.rows)) {
          this.cols = cols; this.rows = rows;
          rpc('term.resize', { id: this.id, cols, rows }).catch(() => {});
        }
      } catch {}
    }
    setTheme() { this.xterm.options.theme = xtermTheme(); }
    focus() { this.xterm.focus(); }
    dispose() { this.ro.disconnect(); this.xterm.dispose(); this.el.remove(); }
  }

  // ---------- portais (navegador embutido) ----------
  // O navegador de verdade é nativo (WebKitGTK) e fica numa camada por cima da
  // página; aqui desenhamos a moldura (barra de endereço) e dizemos onde ele fica.
  const portalViews = new Map();
  class PortalView {
    constructor(pt) {
      this.id = pt.id;
      this.el = h('article', { class: 'term portal', dataset: { id: pt.id, kind: 'portal' } });
      this.url = h('input', { class: 'portal-url', spellcheck: 'false', title: 'Endereço (Enter para ir)' });
      this.name = h('b', {});
      const nav = (action, icon, title) => h('button', { class: 'tbtn', title, onclick: e => { e.stopPropagation(); act('portal', { action, name: this.id }); } }, icon);
      this.bar = h('header', { class: 'portal-bar node-head' },
        h('span', { class: 'pdot' }), this.name,
        nav('back', '‹', 'Voltar'), nav('forward', '›', 'Avançar'), nav('reload', '⟳', 'Recarregar'),
        this.url,
        h('button', { class: 'tbtn', title: 'Fechar portal', onclick: async e => {
          e.stopPropagation();
          if (await confirmBox(`Fechar o portal "${this.pt.name}"?`, 'O navegador fecha e o nó sai do andar.', 'Fechar', true)) act('portal', { action: 'close', name: this.id });
        } }, '✕'));
      this.view = h('div', { class: 'portal-view', dataset: { portal: pt.id } }, h('div', { class: 'pv-hint' }, 'Carregando o navegador…'));
      this.el.append(this.bar, this.view, h('div', { class: 'handle', title: 'Conectar a um terminal' }, '+'), h('div', { class: 'resize' }));
      this.url.addEventListener('keydown', e => {
        if (e.key !== 'Enter') return;
        let u = this.url.value.trim();
        if (!u) return;
        if (!/^[a-z]+:/i.test(u)) u = (/^(localhost|127\.|\d+\.\d+)/.test(u) ? 'http://' : 'https://') + u;
        act('portal', { action: 'navigate', name: this.id, url: u });
        this.url.blur();
      });
      this.update(pt);
    }
    update(pt) {
      this.pt = pt;
      this.name.textContent = pt.name;
      if (document.activeElement !== this.url) this.url.value = pt.url;
      // no navegador comum (ponte de desenvolvimento) mostra um iframe no lugar
      if (!window.ipc) {
        let f = this.view.querySelector('iframe');
        if (!f) { this.view.replaceChildren(); f = h('iframe', { sandbox: 'allow-scripts allow-forms allow-same-origin' }); this.view.append(f); }
        if (f.dataset.src !== pt.url) { f.dataset.src = pt.url; f.src = pt.url; }
      }
    }
    dispose() { this.el.remove(); }
  }
  function ensurePortal(pt) {
    let v = portalViews.get(pt.id);
    if (!v) { v = new PortalView(pt); portalViews.set(pt.id, v); }
    else v.update(pt);
    return v;
  }
  // diz ao app onde cada navegador fica; some quando há menu/folha por cima ou
  // quando o nó não cabe inteiro no palco
  let lastPlacement = '';
  function syncPortals() {
    if (window.ipc && S.state) {
      const items = [];
      const covered = layerStack.length > 0 || !$('#islandPanel').hidden;
      if (!covered) {
        const stage = $('#stage').getBoundingClientRect();
        for (const v of portalViews.values()) {
          if (!v.el.isConnected || v.el.closest('[hidden]')) continue;
          if (v.el.classList.contains('dragging')) continue;
          const r = v.view.getBoundingClientRect();
          const inside = r.width > 40 && r.height > 40 && r.left >= stage.left - 1 && r.top >= stage.top - 1 && r.right <= stage.right + 1 && r.bottom <= stage.bottom + 1;
          if (!inside) continue;
          items.push({ id: v.id, url: v.pt.url, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) });
        }
      }
      const key = JSON.stringify(items);
      if (key !== lastPlacement) { lastPlacement = key; post({ t: 'portals', items }); }
      for (const v of portalViews.values()) {
        const hint = v.view.querySelector('.pv-hint');
        const shown = items.some(i => i.id === v.id);
        if (shown && hint) hint.remove();
        if (!shown && !hint) v.view.append(h('div', { class: 'pv-hint' }, covered ? '' : 'Traga o portal inteiro para dentro da tela para ver a página.'));
      }
    }
    requestAnimationFrame(syncPortals);
  }
  requestAnimationFrame(syncPortals);
  window.__portalResize = (id, w, hh) => {
    const f = floor();
    const pt = f && f.portals.find(x => x.id === id);
    if (!pt) return;
    rpc('node.move', { id, x: pt.canvas.x, y: pt.canvas.y, w, h: hh + 38, broadcast: true }).catch(() => {});
  };
  function newPortal() {
    promptBox('Novo portal', 'Endereço que o navegador do portal vai abrir. Depois, no canvas, arraste o + da borda até um terminal para conectar.', 'http://localhost:3000', 'Criar')
      .then(u => { if (u && u.trim()) act('portal', { action: 'create', url: u.trim() }, r => r.text); });
  }

  function ensureView(t) {
    let v = views.get(t.id);
    if (!v) { v = new TermView(t); views.set(t.id, v); }
    else v.update(t);
    return v;
  }

  function setFocused(id) {
    if (S.focused === id) return;
    S.focused = id;
    for (const v of views.values()) v.el.classList.toggle('focused', v.id === id);
  }

  // ---------- desenho ----------
  const MODE_LABEL = { canvas: 'Canvas', mosaico: 'Mosaico', colmeia: 'Colmeia' };
  const AREA_LABEL = {
    'foco-esquerda': 'Foco à esquerda', 'foco-topo': 'Foco em cima', 'dois-focos': 'Dois focos', 'dois-focos-topo': 'Dois focos em cima', 'quatro-focos': 'Quatro focos', 'so-mosaico': 'Só mosaico',
    'foco-centro': 'Foco no centro', 'so-colmeia': 'Só colmeia',
  };
  const AREAS = { mosaico: ['foco-esquerda', 'foco-topo', 'dois-focos', 'dois-focos-topo', 'quatro-focos', 'so-mosaico'], colmeia: ['foco-centro', 'foco-esquerda', 'so-colmeia'] };

  function applyTheme() {
    let t = S.state?.theme || 'dark';
    if (t === 'auto') t = matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
    if (document.documentElement.dataset.theme !== t) {
      document.documentElement.dataset.theme = t;
      for (const v of views.values()) v.setTheme();
    }
  }

  function render() {
    if (!S.state) return;
    applyTheme();
    const w = ws(), f = floor();
    document.body.dataset.mode = f.mode;
    renderSidebar(w, f);
    renderToolbar(w, f);
    renderStage(f);
    renderIsland();
    if (window.RegSettings && window.RegSettings.isOpen()) window.RegSettings.refresh();
  }

  function renderSidebar(w, f) {
    if (S.kit && S.kit.floor !== f.id) renderKit();
    $('#wsName').textContent = w.name;
    $('#wsDir').textContent = w.dir;
    $('#wsIcon').textContent = (w.name || '?').trim().charAt(0).toUpperCase();
    const list = $('#floors');
    list.replaceChildren(...w.floors.map((fl, i) => {
      const attn = fl.terminals.filter(t => status(t.id) === 'atencao').length;
      const running = fl.terminals.filter(t => ['trabalhando', 'ocioso', 'atencao'].includes(status(t.id))).length;
      const st = fl.status;
      const sub = st ? h('span', { class: `floor-sub st-${st.state}` }, h('i', { class: 'state-dot' }), st.text)
        : h('span', { class: 'floor-sub' }, `${fl.terminals.length} terminais${fl.branch ? ' · ⎇ ' + fl.branch : ''}${fl.terminals.length && !running ? ' · parado' : ''}`);
      return h('button', {
        class: 'floor' + (fl.id === f.id ? ' active' : ''), dataset: { floor: fl.id },
        onclick: () => selectFloor(fl.id),
        oncontextmenu: e => { e.preventDefault(); floorMenu(fl, e); },
      },
      h('span', { class: 'floor-glyph' }, i === 0 ? '⌂' : fl.branch ? '⎇' : '▤'),
      h('span', { class: 'floor-text' }, h('span', { class: 'floor-name' }, fl.name), sub),
      attn ? h('span', { class: 'badge attn' }, attn) : h('span', { class: 'badge' }, fl.terminals.length));
    }));
  }

  function renderFlows() {
    const list = $('#flowList');
    if (!S.flows.length) { list.replaceChildren(h('div', { class: 'flow-empty' }, 'Nenhum fluxo ainda')); return; }
    list.replaceChildren(...S.flows.filter(fl => fl.valid).map(fl => h('button', { class: 'flow-item', title: fl.description || fl.name, onclick: () => runFlowSheet(fl) },
      h('i', {}, '▶'), h('span', {}, fl.name), h('small', { class: 'mono', style: { color: 'var(--label-3)' } }, fl.terminals))));
  }
  async function loadFlows() {
    try { const r = await rpc('flow', { action: 'list' }); S.flows = r.items || []; renderFlows(); } catch {}
  }

  // ---------- uso dos limites do Claude Code (sessão de 5 h e semana) ----------
  S.usage = null;
  const usageColor = p => (p >= 90 ? '255 69 58' : p >= 70 ? '255 159 10' : '242 167 127');
  function setRing(el, r, pct) {
    if (!el) return;
    const c = 2 * Math.PI * r;
    el.style.strokeDasharray = `${(c * Math.min(100, Math.max(0, pct))) / 100} ${c}`;
  }
  function untilText(iso) {
    const t = Date.parse(iso || '');
    if (!isFinite(t)) return '';
    const m = Math.max(0, Math.round((t - Date.now()) / 60000));
    if (m < 60) return `Redefine em ${m} min`;
    const hrs = Math.round(m / 60);
    if (hrs < 48) return `Redefine em ${hrs} hora${hrs === 1 ? '' : 's'}`;
    return `Redefine em ${Math.round(hrs / 24)} dias`;
  }
  function renderUsageBtn() {
    const btn = $('#usageBtn');
    const w = S.usage && S.usage.windows || [];
    const s = w.find(x => x.key === 'five_hour'), wk = w.find(x => x.key === 'seven_day');
    $('#usageRing').style.setProperty('--uc', usageColor(s ? s.used : 0));
    $('#usageRing2').style.setProperty('--uc', usageColor(wk ? wk.used : 0));
    setRing($('#usageRing'), 14, s ? s.used : 0);
    setRing($('#usageRing2'), 9, wk ? wk.used : 0);
    btn.title = S.usage && S.usage.error ? `Uso do Claude Code: ${S.usage.error}`
      : w.length ? w.map(x => `${x.label}: ${Math.round(x.used)}%`).join(' · ') : 'Uso dos limites do Claude Code';
  }
  // no app a consulta é feita pela janela (não depende da versão do daemon);
  // no navegador de desenvolvimento, pelo daemon
  const usageWaiters = new Map();
  window.__usage = (id, v) => { const w = usageWaiters.get(id); usageWaiters.delete(id); w && w(v); };
  const fetchUsage = force => window.ipc
    ? new Promise(res => { const id = nextId++; usageWaiters.set(id, res); post({ t: 'usage', id, force: !!force }); })
    : rpc('usage', { force: !!force });
  async function loadUsage(force) {
    try { S.usage = await fetchUsage(force); }
    catch (e) { S.usage = { error: e.message, windows: [] }; }
    renderUsageBtn();
    if (S.usagePop) fillUsagePop(S.usagePop);
  }
  function fillUsagePop(pop) {
    const u = S.usage;
    const w = u && u.windows || [];
    const s = w.find(x => x.key === 'five_hour'), wk = w.find(x => x.key === 'seven_day');
    // SVG precisa nascer no namespace certo: monta pelo HTML
    const holder = document.createElement('div');
    holder.innerHTML = '<svg viewBox="0 0 72 72"><circle class="ring-bg" cx="36" cy="36" r="30" style="stroke-width:7"/><circle class="ring r1" cx="36" cy="36" r="30" style="stroke-width:7"/><circle class="ring-bg" cx="36" cy="36" r="20" style="stroke-width:5"/><circle class="ring r2" cx="36" cy="36" r="20" style="stroke-width:5"/></svg>';
    const ring = holder.firstChild;
    const r1 = ring.querySelector('.r1'), r2 = ring.querySelector('.r2');
    r1.style.setProperty('--uc', usageColor(s ? s.used : 0));
    r2.style.setProperty('--uc', usageColor(wk ? wk.used : 0));
    setRing(r1, 30, s ? s.used : 0);
    setRing(r2, 20, wk ? wk.used : 0);
    const bar = pct => h('div', { class: 'usage-bar' }, ...Array.from({ length: 36 }, (_, i) => h('i', { class: i < Math.round((pct / 100) * 36) ? 'on' : '' })));
    const plan = u && u.plan ? u.plan.charAt(0).toUpperCase() + u.plan.slice(1) : '';
    pop.replaceChildren(
      h('header', {}, h('span', {}, 'Uso dos agentes'), h('button', { title: 'Atualizar agora', onclick: () => { pop.querySelector('footer').textContent = 'Atualizando…'; loadUsage(true); } }, '↻')),
      h('div', { class: 'usage-who' }, ring, h('div', {}, h('b', {}, 'Claude Code'), h('small', {}, plan))),
      !u ? h('div', { class: 'err' }, 'Carregando…')
        : u.error ? h('div', { class: 'err' }, u.error)
        : w.map(x => {
            const el = h('div', { class: 'usage-win' },
              h('div', { class: 'top' }, h('span', {}, x.label), h('span', {}, `${Math.round(x.used)}%`)),
              bar(x.used), h('small', {}, untilText(x.resets_at)));
            el.style.setProperty('--uc', usageColor(x.used));
            return el;
          }),
      h('footer', {}, u && u.fetched_at ? `Atualizado às ${new Date(u.fetched_at * 1000).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' })} · dados do /usage do Claude Code` : ''),
    );
  }
  $('#usageBtn').addEventListener('click', e => {
    e.stopPropagation();
    if (S.usagePop) { S.usagePop.remove(); S.usagePop = null; return; }
    const pop = h('div', { class: 'usage-pop' });
    const r = $('#usageBtn').getBoundingClientRect();
    pop.style.left = Math.max(8, r.left - 8) + 'px';
    pop.style.bottom = (window.innerHeight - r.top + 8) + 'px';
    document.body.append(pop);
    S.usagePop = pop;
    fillUsagePop(pop);
    loadUsage(false);
  });
  document.addEventListener('click', e => { if (S.usagePop && !e.target.closest('.usage-pop')) { S.usagePop.remove(); S.usagePop = null; } });
  // a cada 5 min (o daemon guarda 1 min em cache)
  setInterval(() => { if (S.subscribed) loadUsage(false); }, 5 * 60 * 1000);

  // ---------- agentes, skills e templates de artefatos (barra lateral) ----------
  // Fluxo de trabalho das skills do Matt Pocock (plugin mattpocock-skills), na ordem.
  const WORKFLOW = [
    ['Alinhar', 'grill-with-docs', 'Entrevista até o plano ficar claro; cria o CONTEXT.md e as ADRs'],
    ['Especificar', 'to-spec', 'Transforma a conversa numa spec no issue tracker'],
    ['Fatiar', 'to-tickets', 'Quebra a spec em tickets pequenos, com dependências'],
    ['Trabalho grande', 'wayfinder', 'Mais que uma sessão: mapa de tickets de decisão'],
    ['Implementar', 'implement', 'Implementa a partir da spec ou dos tickets'],
    ['Testar antes', 'tdd', 'Red-green-refactor: teste falhando, depois o código'],
    ['Revisar', 'code-review', 'Revisa o diff contra os padrões do repo e a spec'],
    ['Depurar', 'diagnosing-bugs', 'Loop de diagnóstico para bugs difíceis e lentidão'],
    ['Arquitetura', 'improve-codebase-architecture', 'A cada poucos dias: acha módulos para aprofundar'],
    ['Passar a vez', 'handoff', 'Resume a conversa para outro agente continuar'],
    ['1ª vez no repo', 'setup-matt-pocock-skills', 'Configura issue tracker, labels e pasta de docs'],
  ];
  S.kit = { skills: [], subagents: [], templates: [], floor: null };
  async function loadKit() {
    const get = async kind => { try { return (await rpc('cfg', { action: 'list', kind })).items || []; } catch { return []; } };
    const [skills, subagents, templates] = await Promise.all([get('skills'), get('subagents'), get('templates')]);
    Object.assign(S.kit, { skills, subagents, templates });
    renderKit();
  }
  // pasta do projeto de um item (o rótulo do escopo é "workspace · ~/pasta")
  const kitDir = it => (it.scope || '').split(' · ').slice(1).join(' · ');
  const kitScopeOk = (it, f) => {
    if (it.plugin || /^global/.test(it.scope || '') || it.scope === 'Regente') return true;
    const d = kitDir(it);
    return [f.term_dir, f.dir, ws()?.dir].filter(Boolean).includes(d);
  };
  function insertInFocused(text) {
    const v = S.focused && views.get(S.focused);
    if (!v) { toast('Clique num terminal primeiro: o texto vai para o terminal em foco'); return; }
    v.send(enc.encode(text));
    v.focus();
    toast(`Digitado em ${v.t.name} (sem Enter)`);
  }
  const skillCall = it => it.plugin ? `/${it.plugin}:${it.name} ` : `/${it.name} `;
  function kitItem({ icon, color, label, tag, dup, off, title, onclick, open }) {
    const el = h('button', { class: 'kit-item' + (off ? ' off' : ''), title, onclick },
      h('i', {}, icon), h('span', {}, label), tag && h('em', { class: dup ? 'dup' : '' }, tag),
      open && h('span', { class: 'kit-open', title: 'Abrir o arquivo', onclick: e => { e.stopPropagation(); open(); } }, '↗'));
    if (color) el.style.setProperty('--kc', hexRgb(color));
    return el;
  }
  function kitGroup(id, label, items) {
    const key = 'regente.kit.' + id;
    const d = h('details', { class: 'kit-group' }, h('summary', {}, label, h('small', {}, items.length)), ...items);
    d.open = localStorage.getItem(key) !== '0';
    d.addEventListener('toggle', () => localStorage.setItem(key, d.open ? '1' : '0'));
    return d;
  }
  function renderKit() {
    const f = floor();
    if (!f) return;
    S.kit.floor = f.id;
    const skills = S.kit.skills.filter(it => kitScopeOk(it, f));
    const agents = S.kit.subagents.filter(it => kitScopeOk(it, f));
    const pluginNames = new Set(skills.filter(it => it.plugin).map(it => it.name));
    const openIn = (sec, it) => () => window.RegSettings.open(sec, it.path);
    const flow = WORKFLOW.map(([step, name, desc]) => {
      const it = skills.find(s => s.name === name && s.plugin) || skills.find(s => s.name === name);
      return kitItem({
        icon: '✦', color: '#BF5AF2', label: step, tag: name, off: !it,
        title: it ? `${desc}\nClique para digitar ${skillCall(it).trim()} no terminal em foco` : `${desc}\nNão instalada: rode \`claude plugins install mattpocock-skills\``,
        onclick: () => it ? insertInFocused(skillCall(it)) : toast('Skill não instalada. No terminal: claude plugins install mattpocock-skills'),
        open: it && openIn('skills', it),
      });
    });
    const agentItems = agents.map(it => kitItem({
      icon: (it.name[0] || '?').toUpperCase(), color: '#40C8E0', label: it.name, tag: it.plugin ? 'plugin' : kitDir(it) ? 'projeto' : 'global',
      title: `${it.description || it.name}\nClique para pedir ao agente em foco que use este subagente`,
      onclick: () => insertInFocused(`Use o subagente ${it.name} para `), open: openIn('subagents', it),
    }));
    const bySource = it => (it.plugin ? 0 : kitDir(it) ? 1 : 2);
    const skillItems = skills.slice().sort((a, b) => bySource(a) - bySource(b) || a.name.localeCompare(b.name)).map(it => {
      const dup = !it.plugin && pluginNames.has(it.name);
      return kitItem({
        icon: '✦', color: it.plugin ? '#BF5AF2' : '#FF9F0A', label: it.name,
        tag: dup ? 'duplicada' : it.plugin ? it.plugin.replace(/-skills$/, '') : kitDir(it) ? 'projeto' : 'global', dup,
        title: `${it.description || it.name}${dup ? `\nTambém vem do plugin ${[...new Set(skills.filter(s => s.plugin && s.name === it.name).map(s => s.plugin))].join(', ')}: a mesma skill aparece duas vezes no Claude` : ''}\nClique para digitar ${skillCall(it).trim()} no terminal em foco`,
        onclick: () => insertInFocused(skillCall(it)), open: openIn('skills', it),
      });
    });
    $('#kitList').replaceChildren(
      kitGroup('flow', 'Fluxo de trabalho', flow),
      kitGroup('agents', 'Agentes', agentItems.length ? agentItems : [h('div', { class: 'flow-empty' }, 'Nenhum subagente neste andar')]),
      kitGroup('skills', 'Skills', skillItems),
    );
    const tpls = S.kit.templates.map(it => kitItem({
      icon: '▣', color: /^#[0-9a-f]{6}$/i.test(it.meta?.cor || '') ? it.meta.cor : '#FFD60A', label: it.name,
      title: `${it.description || it.name}\nClique para pedir ao agente em foco um artefato com este template`,
      onclick: () => insertInFocused(`Crie um artefato seguindo o template "${it.name}" descrito em ${it.path}, sobre: `),
      open: openIn('templates', it),
    }));
    $('#tplList').replaceChildren(...(tpls.length ? tpls : [h('div', { class: 'flow-empty' }, 'Nenhum template ainda')]));
  }

  function renderToolbar(w, f) {
    $('#floorTitle').textContent = w.floors.length > 1 ? `${w.name} · ${f.name}` : w.name;
    $('#floorSub').textContent = `${w.name} · ${f.term_dir ? '📌 ' + f.term_dir : f.dir}${f.branch ? ' · ⎇ ' + f.branch : ''}`;
    $('#floorPick').title = $('#floorSub').textContent;
    $('#floorPick').title = `${w.name} › ${f.name} · ${f.terminals.length} terminais · clique para trocar`;
    const seg = $('#modeSeg');
    for (const b of seg.querySelectorAll('button')) b.classList.toggle('on', b.dataset.mode === f.mode);
    moveThumb(seg);
    const areaBtn = $('#areaBtn');
    areaBtn.disabled = f.mode === 'canvas';
    areaBtn.title = f.mode === 'canvas' ? 'Áreas (só no mosaico e na colmeia)' : 'Áreas: ' + (AREA_LABEL[f.mode === 'colmeia' ? f.area_colmeia : f.area_mosaico] || '');
  }
  function moveThumb(seg) {
    const on = seg.querySelector('button.on');
    const thumb = seg.querySelector('.seg-thumb');
    if (!on || !thumb) return;
    thumb.style.width = on.offsetWidth + 'px';
    thumb.style.transform = `translateX(${on.offsetLeft - 2}px)`;
  }

  let lastMode = null;
  function renderStage(f) {
    const tiles = $('#tiles'), canvas = $('#canvas'), empty = $('#empty');
    // terminais deste andar ficam vivos; os de outros andares saem
    const keep = new Set(f.terminals.map(t => t.id));
    for (const [id, v] of views) if (!keep.has(id)) { v.dispose(); views.delete(id); }
    for (const t of f.terminals) {
      const v = ensureView(t);
      if (!v.attached && !v.attaching) v.attach();
    }
    const keepP = new Set(f.portals.map(p => p.id));
    for (const [id, v] of portalViews) if (!keepP.has(id)) { v.dispose(); portalViews.delete(id); }
    for (const pt of f.portals) ensurePortal(pt);
    const modeChanged = lastMode !== f.mode;
    lastMode = f.mode;
    const nodes = f.terminals.length + f.notes.length + f.portals.length + f.filetrees.length;
    if (f.mode === 'canvas') {
      tiles.hidden = true;
      canvas.hidden = false;
      empty.hidden = nodes > 0;
      window.RegCanvas.render(f, views, modeChanged);
    } else {
      canvas.hidden = true;
      tiles.hidden = false;
      empty.hidden = f.terminals.length + f.portals.length > 0;
      window.RegCanvas.leave(views);
      layoutTiles(f, modeChanged);
    }
    for (const v of views.values()) v.el.classList.toggle('focused', v.id === S.focused);
  }

  // Idle terminals, and ones waiting for the user that are not focused, become preview cards.
  const cardState = t => {
    const st = status(t.id);
    return st === 'ocioso' || (st === 'atencao' && !t.pinned && S.focused !== t.id);
  };

  function layoutTiles(f, modeChanged) {
    const tiles = $('#tiles');
    let inner = tiles.querySelector('.tiles-inner');
    if (!inner) { inner = h('div', { class: 'tiles-inner' }); tiles.append(inner); }
    const W = tiles.clientWidth, H = tiles.clientHeight;
    if (!W || !H) return;
    const list = [...ordered(f).map(t => ({ ...t, idle: f.mode === 'mosaico' && cardState(t), attn: status(t.id) === 'atencao' })), ...f.portals.map((pt, i) => ({ id: pt.id, size_mosaico: '2x1', size_colmeia: 'normal', pinned: null, order: 1e6 + i, portal: true }))];
    const engine = f.mode === 'colmeia' ? window.RegLayout.colmeia : window.RegLayout.mosaico;
    const preset = f.mode === 'colmeia' ? f.area_colmeia : f.area_mosaico;
    const res = engine(W, H, list, preset);
    inner.style.height = res.height + 'px';
    for (const t of list) {
      const v = views.get(t.id) || portalViews.get(t.id);
      if (!v) continue;
      if (v.el.parentElement !== inner) {
        v.el.style.transition = 'none';
        inner.append(v.el);
      }
      let r = res.rects[t.id];
      if (!r) continue;
      if (S.peek === t.id && r.collapsed) {
        const c = Object.values(res.rects).find(x => x.center) || { x: W * 0.2, y: H * 0.15, w: W * 0.6, h: H * 0.7 };
        r = { x: c.x + 20, y: c.y + 20, w: c.w - 40, h: c.h - 40, peek: true };
      }
      v.el.classList.toggle('collapsed', !!r.collapsed && S.peek !== t.id);
      v.setRich(!!r.rich, r);
      v.el.classList.toggle('center', !!r.center);
      v.el.classList.toggle('hex', !!r.hex);
      v.el.style.zIndex = r.peek ? 25 : r.center ? 2 : '';
      v.el.style.left = v.el.style.top = '0px';
      v.el.style.transform = `translate(${Math.round(r.x)}px, ${Math.round(r.y)}px)`;
      v.el.style.width = Math.round(r.w) + 'px';
      v.el.style.height = Math.round(r.h) + 'px';
      if (v.el.style.transition === 'none') requestAnimationFrame(() => requestAnimationFrame(() => { v.el.style.transition = ''; }));
      if (t.portal) continue;
      const fs = r.fs || 13.5;
      v.baseFs = fs;
      v.lastMini = !r.collapsed && !r.hex && (r.w < 340 || r.h < 130);
      v.setMini(v.lastMini);
      v.scheduleFit();
      setTimeout(() => { v.doFit(); v.xterm.refresh(0, v.xterm.rows - 1); }, modeChanged ? 560 : 520);
    }
  }

  function renderStatuses() {
    if (!S.state) return;
    trackSince();
    const fl = floor();
    if (fl && fl.mode === 'mosaico') {
      const sig = fl.terminals.filter(cardState).map(t => t.id + status(t.id)).join();
      if (sig !== S.idleSig) { S.idleSig = sig; layoutTiles(fl); }
    }
    for (const v of views.values()) v.setStatus();
    renderSidebar(ws(), floor());
    renderIsland();
  }

  setInterval(() => { if (S.state) for (const v of views.values()) v.setStatus(); }, 5000);

  // ---------- a ilha ----------
  function islandSummary() {
    const w = ws();
    const all = w ? w.floors.flatMap(f => f.terminals.map(t => ({ t, f }))) : [];
    const working = all.filter(x => status(x.t.id) === 'trabalhando');
    const attn = all.filter(x => status(x.t.id) === 'atencao');
    return { all, working, attn };
  }
  function renderIsland(open) {
    const isl = $('#island');
    const { all, working, attn } = islandSummary();
    const wEl = (cls, n, label) => h('span', { class: `isum ${cls}` }, h('i'), `${n} ${label}`);
    const parts = [];
    if (working.length) parts.push(wEl('w', working.length, 'trabalhando'));
    if (attn.length) parts.push(wEl('a', attn.length, 'aguardando você'));
    if (!parts.length) parts.push(h('span', { class: 'isum' }, all.length ? 'tudo calmo' : 'sem terminais'));
    $('#islandText').replaceChildren(...parts);
    $('#islandDots').replaceChildren();
    isl.classList.toggle('attn', attn.length > 0);
    const panel = $('#islandPanel');
    if (open) panel.hidden = false;
    if (!panel.hidden) fillIslandPanel(panel, all);
  }
  function fillIslandPanel(panel, all) {
    const rows = all.slice().sort((a, b) => rank(status(a.t.id)) - rank(status(b.t.id)));
    const live = rows.filter(({ t }) => !['parado', 'encerrado'].includes(status(t.id)));
    const stopped = rows.length - live.length;
    panel.replaceChildren(
      h('div', { class: 'ip-head' }, h('span', {}, ws()?.name || ''), h('span', {}, `${live.length} ativos${stopped ? ` · ${stopped} parados` : ''}`)),
      ...live.map(({ t, f }) => h('button', { class: 'ip-row', title: `${f.name}${roleOf(t) ? ' · ' + roleOf(t).name : ''}`, onclick: () => { panel.hidden = true; goToTerm(t.id, true); } },
        h('i', { class: `dot ${status(t.id)}` }),
        h('b', {}, t.name),
        h('small', {}, f.name),
        h('em', {}, STATUS_LABEL[status(t.id)]))),
      !live.length && h('div', { class: 'ip-head' }, rows.length ? 'Nenhum terminal ativo' : 'Nenhum terminal neste workspace'),
    );
  }
  const rank = s => ({ atencao: 0, trabalhando: 1, ocioso: 2, parado: 3, encerrado: 4 }[s] ?? 5);
  $('#island').addEventListener('click', e => {
    e.stopPropagation();
    const p = $('#islandPanel');
    p.hidden = !p.hidden;
    if (!p.hidden) fillIslandPanel(p, islandSummary().all);
  });
  document.addEventListener('click', e => { if (!e.target.closest('.island-wrap')) $('#islandPanel').hidden = true; });
  (function blink() {
    setTimeout(() => {
      document.body.classList.add('blink');
      setTimeout(() => document.body.classList.remove('blink'), 170);
      blink();
    }, 3200 + Math.random() * 4200);
  })();

  // ---------- navegação ----------
  async function selectFloor(id, wsId) {
    const w = wsId ? S.state.workspaces.find(x => x.id === wsId) : ws();
    if (!w) return;
    await act('floor.select', { floor: id, workspace: w.id });
  }
  async function goToTerm(id, explicit) {
    const found = findTerm(id);
    if (!found) return;
    if (found.ws.id !== S.state.active_workspace || found.ws.active_floor !== found.floor.id) {
      await selectFloor(found.floor.id, found.ws.id);
    }
    setTimeout(() => {
      const v = views.get(id);
      if (!v) return;
      setFocused(id);
      v.focus();
      v.el.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      if (explicit && v.t && status(id) === 'atencao') rpc('term.ack', { id }).catch(() => {});
      if (window.RegCanvas && floor().mode === 'canvas') window.RegCanvas.reveal(id);
    }, 60);
  }

  // ---------- camadas ----------
  const layer = $('#layer');
  let layerStack = [];
  function pushLayer(nodes, onClose, opts = {}) {
    const scrim = h('div', { class: 'scrim' + (opts.clear ? ' clear' : '') });
    const entry = { nodes: [scrim, ...nodes], onClose };
    scrim.addEventListener('mousedown', () => closeLayer(entry));
    layer.append(scrim, ...nodes);
    layerStack.push(entry);
    return entry;
  }
  function closeLayer(entry) {
    entry = entry || layerStack[layerStack.length - 1];
    if (!entry) return;
    layerStack = layerStack.filter(e => e !== entry);
    entry.nodes.forEach(n => n.remove());
    entry.onClose && entry.onClose();
  }
  function closeAll() { while (layerStack.length) closeLayer(); }

  // menus (com submenus)
  function menu(items, anchor, opts = {}) {
    const m = h('div', { class: 'menu', role: 'menu' });
    let entry;
    const build = (list, el) => {
      for (const it of list) {
        if (!it) continue;
        if (it.sep) { el.append(h('div', { class: 'menu-sep' })); continue; }
        if (it.title) { el.append(h('div', { class: 'menu-title' }, it.title)); continue; }
        const row = h('button', { class: 'menu-item' + (it.danger ? ' danger' : '') + (it.checked ? ' checked' : ''), disabled: it.disabled },
          h('span', { class: 'mi-icon' }, it.checked ? '' : (it.icon || '')),
          h('span', {}, it.label),
          (it.right || it.sub) && h('span', { class: 'mi-right' }, it.sub ? '›' : it.right));
        if (it.sub) {
          row.addEventListener('click', e => {
            e.stopPropagation();
            const r = row.getBoundingClientRect();
            menu(it.sub, { x: r.right + 4, y: r.top - 6 }, { parent: entry });
          });
        } else {
          row.addEventListener('click', () => { closeAll(); it.action && it.action(); });
        }
        el.append(row);
      }
    };
    build(items, m);
    entry = pushLayer([m], null, { clear: true });
    let x, y;
    if (anchor && anchor.getBoundingClientRect) { const r = anchor.getBoundingClientRect(); x = r.left; y = r.bottom + 6; }
    else if (anchor) { x = anchor.x; y = anchor.y; }
    m.style.left = x + 'px'; m.style.top = y + 'px';
    requestAnimationFrame(() => {
      const r = m.getBoundingClientRect();
      if (r.right > innerWidth - 8) m.style.left = Math.max(8, innerWidth - r.width - 8) + 'px';
      if (r.bottom > innerHeight - 8) m.style.top = Math.max(8, innerHeight - r.height - 8) + 'px';
    });
    return entry;
  }

  // alertas
  function alertBox({ title, message, input, inputValue, placeholder, options, actions, vertical }) {
    return new Promise(resolve => {
      let entry;
      const field = input ? h('input', { class: 'input-plain', value: inputValue || '', placeholder: placeholder || '' }) : null;
      const opts = (options || []).map(o => {
        const box = h('input', { type: o.type || 'checkbox', checked: o.checked, value: o.value || '' });
        const el = o.type === 'text' ? h('label', {}, o.label, h('input', { class: 'input-plain', value: o.value || '', placeholder: o.placeholder || '', 'data-key': o.key }))
          : h('label', {}, box, ' ', o.label);
        el.dataset.key = o.key;
        return el;
      });
      const collect = () => {
        const out = {};
        for (const el of opts) {
          const inp = el.querySelector('input.input-plain') || el.querySelector('input');
          out[el.dataset.key] = inp.type === 'checkbox' ? inp.checked : inp.value;
        }
        return out;
      };
      // responde antes de fechar: fechar a camada também responde (com null)
      let settled = false;
      const finish = v => { if (!settled) { settled = true; resolve(v); } };
      const done = v => { finish(v); closeLayer(entry); };
      const box = h('div', { class: 'alert', role: 'alertdialog' },
        h('div', { class: 'alert-body' }, h('h3', {}, title), message && h('p', {}, message), field, opts.length ? h('div', { class: 'alert-opts' }, opts) : null),
        h('div', { class: 'alert-actions' + (vertical ? ' vertical' : '') }, ...actions.map(a => h('button', {
          class: (a.bold ? 'bold ' : '') + (a.danger ? 'danger' : ''),
          onclick: () => done(a.value === undefined ? true : a.value === 'input' ? (field ? field.value : collect()) : a.value === 'opts' ? collect() : a.value === 'all' ? { input: field ? field.value : '', ...collect() } : a.value),
        }, a.label))));
      entry = pushLayer([box], () => finish(null));
      if (field) {
        setTimeout(() => { field.focus(); field.select(); }, 30);
        field.addEventListener('keydown', e => { if (e.key === 'Enter') done(field.value); });
      }
    });
  }
  const confirmBox = (title, message, label = 'Confirmar', danger = false) =>
    alertBox({ title, message, actions: [{ label: 'Cancelar', value: false }, { label, value: true, bold: !danger, danger }] });
  const promptBox = (title, message, value, label = 'OK', placeholder) =>
    alertBox({ title, message, input: true, inputValue: value, placeholder, actions: [{ label: 'Cancelar', value: null }, { label, value: 'input', bold: true }] });

  // folhas
  function sheet({ title, body, wide, onClose, left, right, foot }) {
    const el = h('section', { class: 'sheet' + (wide ? ' wide' : ''), role: 'dialog' },
      h('header', { class: 'sheet-head' }, h('div', { class: 'left' }, left || ''), h('h2', {}, title), h('div', { class: 'right' }, right || '')),
      h('div', { class: 'sheet-body' }, body),
      foot && h('footer', { class: 'sheet-foot' }, foot));
    const entry = pushLayer([el], onClose);
    entry.el = el;
    return entry;
  }

  function toast(text, err) {
    const t = h('div', { class: 'toast' + (err ? ' err' : '') }, text);
    $('#toasts').append(t);
    setTimeout(() => { t.classList.add('out'); setTimeout(() => t.remove(), 300); }, err ? 5200 : 2800);
  }

  // formulário agrupado
  const row = (label, control, cls = '') => h('div', { class: 'row ' + cls }, h('label', {}, label), h('div', { class: 'rv' }, control));
  const group = (title, rows, foot) => [title && h('div', { class: 'group-title' }, title), h('div', { class: 'group' }, rows), foot && h('div', { class: 'group-foot' }, foot)];
  function switchEl(on, onChange) {
    const s = h('button', { class: 'switch' + (on ? ' on' : ''), role: 'switch', 'aria-checked': on ? 'true' : 'false' });
    s.addEventListener('click', () => { const v = !s.classList.contains('on'); s.classList.toggle('on', v); s.setAttribute('aria-checked', v); onChange && onChange(v); });
    s.getValue = () => s.classList.contains('on');
    return s;
  }
  function segmented(options, value, onChange, small = true) {
    const seg = h('div', { class: 'segmented' + (small ? ' small' : '') }, h('span', { class: 'seg-thumb' }));
    let cur = value;
    for (const [v, label] of options) {
      const b = h('button', { type: 'button', class: v === value ? 'on' : '' }, label);
      b.addEventListener('click', () => { cur = v; seg.querySelectorAll('button').forEach(x => x.classList.toggle('on', x === b)); moveThumb(seg); onChange && onChange(v); });
      seg.append(b);
    }
    seg.getValue = () => cur;
    requestAnimationFrame(() => requestAnimationFrame(() => moveThumb(seg)));
    return seg;
  }
  function select(options, value) {
    const s = h('select', {}, ...options.map(([v, label]) => h('option', { value: v, selected: v === value }, label)));
    return s;
  }
  function sizePicker(kind, value, onChange) {
    const wrap = h('div', { class: 'size-grid' });
    const opts = kind === 'mosaico'
      ? [['1x1', '1×1'], ['2x1', '2×1'], ['1x2', '1×2'], ['2x2', '2×2'], ['3x2', '3×2'], ['cheio', 'Cheio']]
      : [['compacto', 'Compacto'], ['normal', 'Normal'], ['foco', 'Foco']];
    let cur = value;
    for (const [v, label] of opts) {
      let mini = null;
      if (kind === 'mosaico') {
        const [cw, ch] = v === 'cheio' ? [3, 2] : v.split('x').map(Number);
        mini = h('span', { class: 'mini' }, ...Array.from({ length: 6 }, (_, i) => h('i', { class: (i % 3) < cw && Math.floor(i / 3) < ch ? 'f' : '' })));
      }
      const b = h('button', { type: 'button', class: 'size-opt' + (v === value ? ' on' : '') }, mini, label);
      b.addEventListener('click', () => { cur = v; wrap.querySelectorAll('.size-opt').forEach(x => x.classList.toggle('on', x === b)); onChange && onChange(v); });
      wrap.append(b);
    }
    wrap.getValue = () => cur;
    return wrap;
  }


  // ---------- seletor de pasta ----------
  const RECENT_KEY = 'regente.recentDirs';
  const recentDirs = () => { try { return JSON.parse(localStorage.getItem(RECENT_KEY) || '[]'); } catch { return []; } };
  function rememberDir(dir) {
    if (!dir) return;
    const list = [dir, ...recentDirs().filter(d => d !== dir)].slice(0, 8);
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  }
  // `pin`: { floor, workspace } mostra a opção de fixar a pasta para os próximos terminais
  function pickFolder({ title = 'Escolher pasta', start, pin } = {}) {
    return new Promise(resolve => {
      const w = ws();
      const fl = pin ? w.floors.find(x => x.id === pin.floor) : null;
      const roots = [];
      const addRoot = (label, dir, icon, sub) => { if (dir && !roots.some(r => r.dir === dir)) roots.push({ label, dir, icon, sub }); };
      if (fl && fl.term_dir) addRoot('Fixada do andar', fl.term_dir, '📌', fl.name);
      if (fl) addRoot('Pasta do andar', fl.dir, '▤', fl.name);
      addRoot('Workspace', w.dir, '◉', w.name);
      addRoot('Início', '~', '⌂', 'sua pasta pessoal');
      for (const d of recentDirs()) addRoot(d.split('/').filter(Boolean).pop() || d, d, '🕘', 'recente');
      for (const other of S.state.workspaces) {
        addRoot(other.name, other.dir, '◉', 'workspace');
        for (const f of other.floors) addRoot(`${other.name} › ${f.name}`, f.dir, '▤', 'andar');
      }
      addRoot('Raiz do sistema', '/', '⛁', '/');

      let cur = null, hidden = false, settled = false;
      const pathInput = h('input', { class: 'input-plain mono', spellcheck: 'false' });
      const crumbs = h('div', { class: 'pk-crumbs' });
      const list = h('div', { class: 'pk-list' });
      const pinSwitch = pin ? switchEl(false) : null;
      const finish = v => { if (!settled) { settled = true; resolve(v); } };
      const choose = () => {
        let dir = pathInput.value.trim();
        if (!dir || dir === 'undefined') dir = cur ? (cur.pretty || cur.dir) : '';
        if (!dir) return;
        finish({ dir, pin: pinSwitch ? pinSwitch.getValue() : false });
        closeLayer(entry);
      };
      async function go(dir) {
        try {
          const r = await rpc('fs.list', { dir });
          // daemons antigos não mandam `pretty` nem `parent`
          r.dir = r.dir.replace(/\/+$/, '') || '/';
          if (!r.pretty) r.pretty = r.dir;
          if (r.parent === undefined) r.parent = r.dir === '/' ? null : (r.dir.replace(/\/[^/]*$/, '') || '/');
          cur = r;
          pathInput.value = r.pretty;
          const parts = r.dir.split('/').filter(Boolean);
          crumbs.replaceChildren(
            h('button', { onclick: () => go('/') }, '/'),
            ...parts.map((part, i) => [i ? h('span', {}, '›') : null, h('button', { onclick: () => go('/' + parts.slice(0, i + 1).join('/')) }, part)]),
          );
          const dirs = r.entries.filter(e => e.dir && (hidden || !e.name.startsWith('.')));
          list.replaceChildren(
            r.parent ? h('button', { class: 'pk-item up', onclick: () => go(r.parent) }, h('span', {}, '↑'), h('span', {}, 'Pasta acima')) : null,
            ...dirs.map(e => h('button', { class: 'pk-item', ondblclick: () => { go(r.dir.replace(/\/$/, '') + '/' + e.name).then(() => {}); }, onclick: () => go(r.dir.replace(/\/$/, '') + '/' + e.name) },
              h('span', { class: 'pk-folder' }, '📁'), h('span', {}, e.name))),
            !dirs.length ? h('div', { class: 'flow-empty' }, 'Nenhuma subpasta') : null,
            r.truncated ? h('div', { class: 'flow-empty' }, 'Mostrando as 400 primeiras') : null,
          );
          side.querySelectorAll('.pk-root').forEach(b => b.classList.toggle('on', b.dataset.dir === r.pretty || b.dataset.dir === r.dir));
        } catch (e) { toast(e.message, true); }
      }
      pathInput.addEventListener('keydown', e => { if (e.key === 'Enter') go(pathInput.value.trim()); });
      const side = h('div', { class: 'pk-side' }, ...roots.map(r => h('button', { class: 'pk-root', dataset: { dir: r.dir }, title: r.dir, onclick: () => go(r.dir) },
        h('span', { class: 'pk-ico' }, r.icon), h('span', { class: 'li-text' }, h('b', {}, r.label), h('small', {}, r.dir)))));
      const hiddenBtn = h('button', { class: 'plain-btn', onclick: () => { hidden = !hidden; hiddenBtn.textContent = hidden ? 'Esconder ocultas' : 'Mostrar ocultas'; cur && go(cur.dir); } }, 'Mostrar ocultas');
      const entry = sheet({
        title,
        left: h('button', { class: 'plain-btn', onclick: () => closeLayer(entry) }, 'Cancelar'),
        right: h('button', { class: 'plain-btn', style: { fontWeight: 650 }, onclick: choose }, 'Escolher'),
        body: h('div', { class: 'picker' }, side, h('div', { class: 'pk-main' },
          h('div', { class: 'pk-top' }, pathInput, hiddenBtn), crumbs, list,
          pinSwitch ? h('div', { class: 'group', style: { marginTop: '10px' } }, row(`Fixar para os próximos terminais de "${fl.name}"`, pinSwitch)) : null)),
        onClose: () => finish(null),
      });
      entry.el.classList.add('picker-sheet');
      go(start || (fl && (fl.term_dir || fl.dir)) || w.dir || '~');
    });
  }
  // campo de pasta: texto editável + botão que abre o seletor
  function folderField(value, opts = {}) {
    const input = h('input', { class: 'mono', value: value || '', placeholder: opts.placeholder || '' });
    const badge = h('span', { class: 'chip area', hidden: true }, '📌 fixada');
    const refreshBadge = () => { badge.hidden = !(opts.pinned && opts.pinned() && opts.pinned() === input.value.trim()); };
    input.addEventListener('input', refreshBadge);
    const btn = h('button', { type: 'button', class: 'gray-btn', onclick: async () => {
      const r = await pickFolder({ title: opts.title || 'Escolher pasta', start: input.value.trim() || undefined, pin: opts.pin && opts.pin() });
      if (!r) return;
      input.value = r.dir;
      if (r.pin && opts.onPin) {
        try { await opts.onPin(r.dir); }
        catch (e) { if (/desconhecido/.test(e.message)) toast('Para fixar a pasta, reinicie o daemon: regente daemon stop && regente open', true); }
      }
      refreshBadge();
    } }, 'Escolher…');
    const wrap = h('div', { class: 'folder-field' }, input, badge, btn);
    wrap.input = input;
    wrap.set = v => { input.value = v || ''; refreshBadge(); };
    wrap.getValue = () => input.value.trim();
    refreshBadge();
    return wrap;
  }

  // ---------- menus de terminal e de andar ----------
  const COLORS = [['#FF9F0A', 'Laranja'], ['#F2A77F', 'Claude'], ['#FF453A', 'Vermelho'], ['#FF375F', 'Rosa'], ['#BF5AF2', 'Roxo'], ['#5E5CE6', 'Índigo'], ['#0A84FF', 'Azul'], ['#40C8E0', 'Ciano'], ['#30D158', 'Verde'], ['#FFD60A', 'Amarelo'], ['#8E8E93', 'Cinza']];
  function termMenu(id, anchor) {
    const found = findTerm(id);
    if (!found) return;
    const t = found.term, f = found.floor;
    const roles = S.state.roles.filter(r => !r.workspace || r.workspace === found.ws.id);
    menu([
      { title: t.name },
      t.pinned !== 1 && { icon: '◧', label: 'Fixar na Área 1', right: 'Ctrl+Alt+P', action: () => act('pin', { target: id, area: 1 }) },
      t.pinned !== 2 && f.mode !== 'colmeia' && { icon: '◨', label: 'Fixar na Área 2', action: () => act('pin', { target: id, area: 2 }) },
      t.pinned && { icon: '▦', label: 'Voltar para a grade', action: () => act('unpin', { target: id }) },
      { icon: '⤢', label: 'Tamanho no mosaico', sub: ['1x1', '2x1', '1x2', '2x2', '3x2', 'cheio'].map(s => ({ label: s === 'cheio' ? 'Cheio' : s.replace('x', ' × '), checked: t.size_mosaico === s, action: () => act('term.update', { id, size_mosaico: s }) })) },
      { icon: '⬡', label: 'Tamanho na colmeia', sub: [['compacto', 'Compacto'], ['normal', 'Normal'], ['foco', 'Foco']].map(([s, l]) => ({ label: l, checked: t.size_colmeia === s, action: () => act('term.update', { id, size_colmeia: s }) })) },
      { sep: true },
      { icon: '✎', label: 'Renomear…', action: async () => { const n = await promptBox('Renomear terminal', null, t.name, 'Renomear'); if (n && n.trim()) act('term.update', { id, name: n.trim() }); } },
      { icon: '●', label: 'Cor', sub: COLORS.map(([c, l]) => ({ label: l, checked: (t.color || '').toUpperCase() === c, action: () => act('term.update', { id, color: c }) })) },
      { icon: '◇', label: 'Role', sub: [{ label: 'Nenhum', checked: !t.role, action: () => assignRole(t, null) }, ...roles.map(r => ({ label: r.name, checked: t.role === r.id, action: () => assignRole(t, r.name) }))] },
      { icon: '♛', label: t.maestro ? 'Desligar Maestro' : 'Ligar Maestro', action: () => act('term.update', { id, maestro: !t.maestro }, t.maestro ? 'Maestro desligado' : 'Agora é o Maestro: pode recrutar e montar andares') },
      { sep: true },
      { icon: '⟳', label: 'Reiniciar processo', action: async () => { if (await confirmBox('Reiniciar o terminal?', `O processo de "${t.name}" vai recomeçar. O histórico da conversa do agente não volta.`, 'Reiniciar')) act('term.restart', { id }); } },
      { icon: '⧉', label: 'Copiar comando do terminal', action: () => { post({ t: 'clipboard-set', text: t.command || '(shell)' }); toast('Copiado'); } },
      { icon: '✕', label: 'Fechar terminal…', danger: true, action: async () => { if (await confirmBox(`Fechar "${t.name}"?`, 'O processo é encerrado e o terminal sai do andar. Notas e portais ligados só a ele ficam sem dono.', 'Fechar', true)) act('term.close', { id }); } },
    ], anchor);
  }
  async function assignRole(t, name) {
    if (!(await confirmBox('Trocar o role?', `"${t.name}" vai reiniciar com ${name ? `o role ${name}` : 'nenhum role'}. A conversa atual do agente se perde.`, 'Trocar'))) return;
    act('role', name ? { action: 'assign', target: t.id, name } : { action: 'assign', target: t.id, none: true }, 'Role trocado');
  }

  function floorMenu(fl, e) {
    const w = ws();
    const ground = w.floors[0].id === fl.id;
    menu([
      { title: fl.name },
      { icon: '✎', label: 'Renomear…', action: async () => { const n = await promptBox('Renomear andar', null, fl.name, 'Renomear'); if (n && n.trim()) act('floor', { action: 'rename', name: fl.name, new: n.trim(), workspace: w.id }); } },
      { icon: '✍', label: 'Status do andar…', action: async () => {
        const r = await alertBox({ title: 'Status do andar', message: 'A linha que aparece embaixo do nome do andar.', input: true, inputValue: fl.status?.text || '',
          options: [{ key: 'state', type: 'text', label: 'Estado (working, blocked, review, done)', value: fl.status?.state || 'working' }],
          actions: [{ label: 'Salvar', value: 'all', bold: true }, { label: 'Limpar status', value: 'clear' }, { label: 'Cancelar', value: null }], vertical: true });
        if (r === 'clear') act('floor', { action: 'status', floor: fl.name, clear: true, workspace: w.id });
        else if (r && r.input && r.input.trim()) act('floor', { action: 'status', floor: fl.name, text: r.input.trim(), state: (r.state || 'working').trim(), workspace: w.id });
      } },
      { icon: '📌', label: fl.term_dir ? `Pasta fixada: ${fl.term_dir}` : 'Fixar pasta dos novos terminais…', action: async () => {
        const r = await pickFolder({ title: `Pasta dos novos terminais · ${fl.name}`, start: fl.term_dir || fl.dir });
        if (r) act('floor.term_dir', { floor: fl.id, workspace: w.id, dir: r.dir }, x => x.text);
      } },
      fl.term_dir && { icon: '✕', label: 'Desafixar a pasta', action: () => act('floor.term_dir', { floor: fl.id, workspace: w.id }, x => x.text) },
      { icon: '⏸', label: 'Descarregar (parar terminais)', disabled: !fl.terminals.length, action: () => act('floor', { action: 'unload', name: fl.name, workspace: w.id }, r => r.text) },
      !ground && fl.worktree_of && { icon: '⤓', label: 'Pousar no projeto…', action: () => landFloor(fl) },
      !ground && { sep: true },
      !ground && { icon: '✕', label: 'Apagar andar…', danger: true, action: () => deleteFloor(fl) },
    ], { x: e.clientX, y: e.clientY });
  }

  async function landFloor(fl) {
    const r = await alertBox({
      title: `Pousar "${fl.name}"?`,
      message: `Traz o branch ${fl.branch} para o projeto e remove a worktree do andar. É recusado se houver trabalho não commitado.`,
      options: [{ key: 'into', type: 'text', label: 'Fazer merge em (opcional, ex.: main)', value: '' }, { key: 'delete_branch', label: 'Apagar o branch depois do merge' }, { key: 'keep_floor', label: 'Manter o andar' }],
      actions: [{ label: 'Cancelar', value: null }, { label: 'Pousar', value: 'opts', bold: true }],
    });
    if (!r) return;
    act('floor', { action: 'land', name: fl.name, into: r.into || undefined, delete_branch: r.delete_branch, keep_floor: r.keep_floor, workspace: ws().id }, x => x.text);
  }
  async function deleteFloor(fl) {
    const r = await alertBox({
      title: `Apagar "${fl.name}"?`,
      message: fl.worktree_of ? `Os terminais fecham, a worktree em ${fl.dir} é removida e o branch ${fl.branch} é apagado (só se já foi integrado).` : 'Os terminais deste andar fecham. A pasta no disco fica.',
      options: fl.worktree_of ? [{ key: 'keep_branch', label: 'Manter o branch' }, { key: 'keep_folder', label: 'Manter a pasta' }, { key: 'force', label: 'Forçar (mesmo com trabalho não commitado)' }] : [],
      actions: [{ label: 'Cancelar', value: null }, { label: 'Apagar', value: 'opts', danger: true }],
    });
    if (!r) return;
    act('floor', { action: 'delete', name: fl.name, workspace: ws().id, ...r }, x => x.text);
  }

  function wsMenu() {
    const cur = ws();
    menu([
      { title: 'Workspaces' },
      ...S.state.workspaces.map(w => ({ label: w.name, right: w.floors.reduce((n, f) => n + f.terminals.length, 0) + ' term.', checked: w.id === cur.id, action: () => act('workspace.select', { workspace: w.id }) })),
      { sep: true },
      { icon: '＋', label: 'Novo workspace…', action: newWorkspaceSheet },
      { icon: '✎', label: 'Renomear este workspace…', action: async () => { const n = await promptBox('Renomear workspace', null, cur.name, 'Renomear'); if (n && n.trim()) act('workspace', { action: 'rename', name: cur.id, new: n.trim() }); } },
      S.state.workspaces.length > 1 && { icon: '✕', label: 'Apagar este workspace…', danger: true, action: async () => { if (await confirmBox(`Apagar "${cur.name}"?`, 'Os terminais fecham e o workspace sai do Regente. As pastas no disco não são tocadas.', 'Apagar', true)) act('workspace', { action: 'delete', name: cur.id }); } },
    ], $('#wsSwitch'));
  }

  // ---------- folhas: terminal, andar, workspace, fluxo ----------
  function newTerminalSheet(defaults = {}) {
    const w = ws(), f = floor();
    const presets = S.state.presets;
    const roles = S.state.roles.filter(r => !r.workspace || r.workspace === w.id);
    const name = h('input', { value: defaults.name || '', placeholder: 'ex.: Executor · TM-800' });
    const preset = select(presets.map(p => [p.name, p.name + (p.command ? '' : ' (shell)')]), defaults.preset || presets[0]?.name);
    const role = select([['', 'Nenhum'], ...roles.map(r => [r.name, r.name])], defaults.role || '');
    const fl = select(w.floors.map(x => [x.name, x.name]), f.name);
    const floorOf = () => ws().floors.find(x => x.name === fl.value) || f;
    const dir = folderField(defaults.dir || f.term_dir || f.dir, {
      title: 'Pasta do terminal',
      pin: () => ({ floor: floorOf().id, workspace: w.id }),
      pinned: () => floorOf().term_dir,
      onPin: d => act('floor.term_dir', { floor: floorOf().id, workspace: w.id, dir: d }, r => r.text),
    });
    fl.addEventListener('change', () => { const x = floorOf(); dir.set(x.term_dir || x.dir); });
    // tamanho fixo: o layout encaixa sozinho (1x1 no mosaico, normal na colmeia)
    const sm = '1x1', sc = 'normal';
    const pin = segmented([['0', 'Não'], ['1', 'Área 1'], ['2', 'Área 2']], '0');
    const maestro = switchEl(false);
    const create = async () => {
      try {
      const params = { name: name.value.trim() || undefined, preset: preset.value, role: role.value || undefined, dir: dir.getValue() || undefined, floor: fl.value, size_mosaico: sm, size_colmeia: sc, maestro: maestro.getValue(), workspace: w.id };
      if (pin.getValue() !== '0') params.pin = Number(pin.getValue());
        const r = await rpc('term.create', params);
        rememberDir(params.dir);
        closeLayer(entry);
        if (fl.value !== f.name) await selectFloor(w.floors.find(x => x.name === fl.value).id);
        setTimeout(() => goToTerm(r.id), 150);
      } catch (e) { toast(e.message, true); }
    };
    const entry = sheet({
      title: 'Novo terminal',
      left: h('button', { class: 'plain-btn', onclick: () => closeLayer(entry) }, 'Cancelar'),
      right: h('button', { class: 'plain-btn', style: { fontWeight: 650 }, onclick: create }, 'Criar'),
      body: [
        ...group('Terminal', [row('Nome', name), row('Agente', preset), row('Role', role)]),
        ...group('Onde', [row('Andar', fl), row('Pasta', dir)]),
        ...group('Foco', [row('Fixar', pin), row('Maestro', maestro)], 'O Maestro pode recrutar agentes, criar andares e rodar fluxos pela CLI.'),
      ],
    });
    setTimeout(() => name.focus(), 50);
    name.addEventListener('keydown', e => { if (e.key === 'Enter') create(); });
  }

  function newFloorSheet() {
    const w = ws();
    const name = h('input', { placeholder: 'ex.: Refactor Auth' });
    let kind = 'worktree';
    const branch = h('input', { class: 'mono', placeholder: 'padrão: nome do andar' });
    const from = h('input', { class: 'mono', placeholder: 'padrão: pasta do workspace' });
    const dir = folderField('', { title: 'Pasta do andar', placeholder: '~/pixforce/platapix/worktrees/<tarefa>' });
    const existing = switchEl(false);
    const copyGround = switchEl(false);
    const rowsWt = [row('Branch', branch), row('Branch existente', existing), row('Repositório base', from)];
    const rowDir = row('Pasta', dir);
    const box = h('div', { class: 'group' });
    const refresh = () => box.replaceChildren(...(kind === 'worktree' ? rowsWt : kind === 'dir' ? [rowDir] : [h('div', { class: 'row' }, h('span', { class: 'rl', style: { color: 'var(--label-2)' } }, 'Compartilha a pasta do térreo'))]));
    const seg = segmented([['worktree', 'Worktree git'], ['dir', 'Pasta existente'], ['none', 'Sem isolamento']], kind, v => { kind = v; refresh(); }, false);
    refresh();
    const create = async () => {
      if (!name.value.trim()) { toast('Dê um nome ao andar', true); return; }
      const p = { action: 'create', name: name.value.trim(), workspace: w.id, copy_ground: copyGround.getValue() };
      if (kind === 'worktree') { if (branch.value.trim()) p.branch = branch.value.trim(); if (from.value.trim()) p.from = from.value.trim(); p.existing_branch = existing.getValue(); }
      else if (kind === 'dir') { if (!dir.getValue()) { toast('Informe a pasta', true); return; } p.dir = dir.getValue(); }
      else p.no_git = true;
      try {
        const r = await rpc('floor', p);
        closeLayer(entry);
        toast(r.text);
        const nw = S.state.workspaces.find(x => x.id === w.id);
        const nf = nw && nw.floors.find(x => x.name === p.name);
        if (nf) selectFloor(nf.id);
      } catch (e) { toast(e.message, true); }
    };
    const entry = sheet({
      title: 'Novo andar',
      left: h('button', { class: 'plain-btn', onclick: () => closeLayer(entry) }, 'Cancelar'),
      right: h('button', { class: 'plain-btn', style: { fontWeight: 650 }, onclick: create }, 'Criar'),
      body: [
        ...group('Andar', [row('Nome', name)]),
        h('div', { class: 'group-title' }, 'Isolamento'), h('div', { style: { display: 'flex', justifyContent: 'center', margin: '0 0 10px' } }, seg), box,
        h('div', { class: 'group-foot' }, 'Worktree git: o andar ganha a própria cópia do repositório num branch novo, sem mexer no térreo.'),
        ...group('Layout', [row('Copiar o layout do térreo', copyGround)]),
      ],
    });
    setTimeout(() => name.focus(), 50);
  }

  function newWorkspaceSheet() {
    const name = h('input', { placeholder: 'ex.: Platapix' });
    const dir = folderField('', { title: 'Pasta do workspace', placeholder: '~/pixforce/platapix' });
    const from = select([['', 'Vazio'], ...S.state.workspaces.map(w => [w.name, `Copiar "${w.name}"`])], '');
    const create = async () => {
      try {
        await rpc('workspace', { action: 'create', name: name.value.trim(), dir: dir.getValue(), from: from.value || undefined });
        closeLayer(entry);
        const nw = S.state.workspaces.find(w => w.name === name.value.trim());
        if (nw) act('workspace.select', { workspace: nw.id });
      } catch (e) { toast(e.message, true); }
    };
    const entry = sheet({
      title: 'Novo workspace',
      left: h('button', { class: 'plain-btn', onclick: () => closeLayer(entry) }, 'Cancelar'),
      right: h('button', { class: 'plain-btn', style: { fontWeight: 650 }, onclick: create }, 'Criar'),
      body: [...group('Workspace', [row('Nome', name), row('Pasta', dir), row('Começar com', from)], 'A pasta precisa existir. Copiar traz andares, terminais e notas, sem nada rodando.')],
    });
    setTimeout(() => name.focus(), 50);
  }

  function runFlowSheet(fl) {
    if (!fl) {
      if (!S.flows.length) { toast('Nenhum fluxo. Crie um em Ajustes › Fluxos.'); return; }
      menu([{ title: 'Rodar fluxo' }, ...S.flows.filter(x => x.valid).map(x => ({ icon: '▶', label: x.name, right: `${x.terminals} term.`, action: () => runFlowSheet(x) }))], $('#newTermBtn'));
      return;
    }
    const inputs = (fl.params || []).map(p => [p, h('input', { class: 'mono', value: (fl.defaults || {})[p] || '', placeholder: p === 'task_dir' ? '~/pixforce/platapix/worktrees/<tarefa>/backend' : '' })]);
    const run = async () => {
      const params = {};
      for (const [k, el] of inputs) { if (!el.value.trim()) { toast(`Preencha ${k}`, true); return; } params[k] = el.value.trim(); }
      runBtn.disabled = true;
      try {
        const r = await rpc('flow', { action: 'run', name: fl.name, params });
        closeLayer(entry);
        toast(r.text);
      } catch (e) { toast(e.message, true); runBtn.disabled = false; }
    };
    const runBtn = h('button', { class: 'plain-btn', style: { fontWeight: 650 }, onclick: run }, 'Rodar');
    const entry = sheet({
      title: `Fluxo · ${fl.name}`,
      left: h('button', { class: 'plain-btn', onclick: () => closeLayer(entry) }, 'Cancelar'),
      right: runBtn,
      body: [
        fl.description && h('p', { style: { margin: '0 4px 14px', color: 'var(--label-2)' } }, fl.description),
        ...(inputs.length ? group('Parâmetros', inputs.map(([k, el]) => row(k, el)), '{{task}} sai do nome da pasta acima de task_dir.') : [h('p', { style: { color: 'var(--label-2)' } }, 'Este fluxo não tem parâmetros.')]),
      ],
    });
    inputs[0] && setTimeout(() => inputs[0][1].focus(), 50);
  }

  // ---------- paleta ----------
  function palette() {
    const w = ws(), f = floor();
    const cmds = [];
    const add = (group, icon, label, sub, run, key) => cmds.push({ group, icon, label, sub, run, key });
    add('Ações', '＋', 'Novo terminal', 'Abre a folha de criação', () => newTerminalSheet(), S.state.shortcuts['new-terminal']);
    add('Ações', '▤', 'Novo andar', 'Com worktree git ou pasta própria', newFloorSheet);
    add('Ações', '◎', 'Novo portal', 'Navegador dentro do app, conectável aos terminais', newPortal);
    add('Ações', '⚙', 'Ajustes', 'Agentes, roles, skills, fluxos e atalhos', () => window.RegSettings.open(), S.state.shortcuts.settings);
    for (const m of ['canvas', 'mosaico', 'colmeia']) add('Modo', m === 'canvas' ? '◫' : m === 'mosaico' ? '▦' : '⬡', `Modo ${MODE_LABEL[m]}`, f.mode === m ? 'atual' : '', () => setMode(m), S.state.shortcuts['mode-' + m]);
    if (f.mode !== 'canvas') for (const a of AREAS[f.mode]) add('Áreas', '◧', AREA_LABEL[a], '', () => act('area', { preset: a }));
    for (const t of ordered(f)) {
      add('Terminais', '›', `Focar ${t.name}`, STATUS_LABEL[status(t.id)], () => goToTerm(t.id, true));
      if (t.pinned !== 1) add('Terminais', '◧', `Fixar ${t.name} na Área 1`, '', () => act('pin', { target: t.id, area: 1 }));
    }
    for (const fl of w.floors) if (fl.id !== f.id) add('Andares', '▤', `Ir para ${fl.name}`, `${fl.terminals.length} terminais`, () => selectFloor(fl.id));
    for (const other of S.state.workspaces) if (other.id !== w.id) add('Workspaces', '◉', `Abrir ${other.name}`, other.dir, () => act('workspace.select', { workspace: other.id }));
    for (const fl of S.flows.filter(x => x.valid)) add('Fluxos', '▶', `Rodar ${fl.name}`, fl.description, () => runFlowSheet(fl));
    for (const [sec, label] of [['agents', 'Agentes'], ['roles', 'Roles'], ['skills', 'Skills'], ['subagents', 'Subagentes'], ['flows', 'Fluxos'], ['shortcuts', 'Atalhos'], ['appearance', 'Aparência']]) add('Ajustes', '⚙', `Ajustes › ${label}`, '', () => window.RegSettings.open(sec));
    add('Janela', '◐', 'Alternar tema claro/escuro', '', () => act('settings.set', { theme: document.documentElement.dataset.theme === 'light' ? 'dark' : 'light' }));
    add('Janela', '⇤', 'Mostrar/esconder a barra lateral', '', toggleSidebar, 'Ctrl+Alt+B');
    add('Janela', '⤢', 'Modo foco (esconde as barras)', '', toggleZen, 'Ctrl+Alt+F');
    add('Janela', '⤢', 'Tela cheia', '', () => post({ t: 'fullscreen' }));
    add('Janela', '∑', 'Estatísticas do andar', 'colunas × linhas de cada terminal', showStats);

    const input = h('input', { placeholder: 'Buscar comandos, terminais, andares, fluxos…', spellcheck: 'false' });
    const list = h('div', { class: 'palette-list' });
    let hl = 0, shown = [];
    const score = (c, q) => {
      if (!q) return 1;
      const text = (c.label + ' ' + (c.sub || '') + ' ' + c.group).toLowerCase();
      let i = 0, s = 0, last = -1;
      for (const ch of q) { const j = text.indexOf(ch, i); if (j < 0) return 0; s += j === last + 1 ? 3 : 1; last = j; i = j + 1; }
      return s + (c.label.toLowerCase().startsWith(q) ? 10 : 0);
    };
    const draw = () => {
      const q = input.value.trim().toLowerCase();
      shown = cmds.map(c => [c, score(c, q)]).filter(([, s]) => s > 0).sort((a, b) => (q ? b[1] - a[1] : 0)).map(([c]) => c).slice(0, 60);
      hl = Math.min(hl, Math.max(0, shown.length - 1));
      const out = [];
      let g = null;
      shown.forEach((c, i) => {
        if (!q && c.group !== g) { g = c.group; out.push(h('div', { class: 'p-group' }, g)); }
        out.push(h('div', { class: 'p-item' + (i === hl ? ' hl' : ''), onmousemove: () => { if (hl !== i) { hl = i; draw(); } }, onclick: () => runCmd(c) },
          h('span', { class: 'p-icon' }, c.icon), h('span', { class: 'p-text' }, h('b', {}, c.label), c.sub && h('small', {}, c.sub)), c.key && h('span', { class: 'p-key' }, c.key)));
      });
      list.replaceChildren(...(out.length ? out : [h('div', { class: 'p-empty' }, 'Nada encontrado')]));
      list.querySelector('.hl')?.scrollIntoView({ block: 'nearest' });
    };
    const runCmd = c => { closeLayer(entry); setTimeout(c.run, 10); };
    input.addEventListener('input', () => { hl = 0; draw(); });
    input.addEventListener('keydown', e => {
      if (e.key === 'ArrowDown') { hl = Math.min(shown.length - 1, hl + 1); draw(); e.preventDefault(); }
      else if (e.key === 'ArrowUp') { hl = Math.max(0, hl - 1); draw(); e.preventDefault(); }
      else if (e.key === 'Enter' && shown[hl]) runCmd(shown[hl]);
    });
    const box = h('div', { class: 'palette' }, h('div', { class: 'palette-search' }, h('svg', { viewBox: '0 0 20 20', html: '<circle cx="8.5" cy="8.5" r="5.5"/><path d="M13 13l4.5 4.5"/>' }), input), list);
    const entry = pushLayer([box]);
    draw();
    setTimeout(() => input.focus(), 20);
  }

  async function showStats() {
    try {
      const r = await rpc('stats', {});
      const entry = sheet({ title: 'Estatísticas do andar', right: h('button', { class: 'plain-btn', onclick: () => closeLayer(entry) }, 'OK'), body: [h('pre', { class: 'stats' }, r.text)] });
    } catch (e) { toast(e.message, true); }
  }

  // ---------- atalhos ----------
  function comboOf(e) {
    const parts = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    if (e.metaKey) parts.push('Meta');
    let k = e.key;
    if (/^Key[A-Z]$/.test(e.code)) k = e.code.slice(3);
    else if (/^Digit\d$/.test(e.code)) k = e.code.slice(5);
    else if (k === ' ') k = 'Space';
    else if (k.length === 1) k = k.toUpperCase();
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(k)) return parts.join('+');
    parts.push(k);
    return parts.join('+');
  }
  function shortcutAction(combo) {
    if (!S.state) return null;
    for (const [action, keys] of Object.entries(S.state.shortcuts)) if (keys && keys === combo) return action;
    // Ctrl+Alt+1..9 seguem o atalho focus-1
    const f1 = S.state.shortcuts['focus-1'];
    if (f1 && /\d$/.test(f1)) {
      const prefix = f1.slice(0, -1);
      if (combo.startsWith(prefix) && /^\d$/.test(combo.slice(prefix.length))) return 'focus-' + combo.slice(prefix.length);
    }
    return null;
  }
  function runAction(action) {
    const f = floor();
    if (!f) return;
    const list = ordered(f);
    if (action.startsWith('focus-')) { const t = list[Number(action.slice(6)) - 1]; if (t) { goToTerm(t.id); rpc('focus', { target: t.id }).catch(() => {}); } return; }
    switch (action) {
      case 'palette': palette(); break;
      case 'new-terminal': newTerminalSheet(); break;
      case 'cycle-mode': setMode({ canvas: 'mosaico', mosaico: 'colmeia', colmeia: 'canvas' }[f.mode]); break;
      case 'mode-canvas': setMode('canvas'); break;
      case 'mode-mosaico': setMode('mosaico'); break;
      case 'mode-colmeia': setMode('colmeia'); break;
      case 'pin-focused': if (S.focused) act('pin', { target: S.focused, area: 1 }); else toast('Clique num terminal primeiro'); break;
      case 'unpin-focused': if (S.focused) act('unpin', { target: S.focused }); break;
      case 'next-floor': case 'prev-floor': {
        const w = ws(); const i = w.floors.findIndex(x => x.id === f.id);
        const n = w.floors[(i + (action === 'next-floor' ? 1 : -1) + w.floors.length) % w.floors.length];
        selectFloor(n.id); break;
      }
      case 'settings': window.RegSettings.open(); break;
    }
  }
  document.addEventListener('keydown', e => {
    if (window.RegSettings && window.RegSettings.capturing()) return;
    if (e.key === 'Escape') {
      if (S.peek) { S.peek = null; layoutTiles(floor()); return; }
      if (layerStack.length) { closeLayer(); e.preventDefault(); }
      return;
    }
    const combo = comboOf(e);
    if (combo === (S.state?.shortcuts['toggle-sidebar'] || 'Ctrl+Alt+B')) { e.preventDefault(); e.stopPropagation(); toggleSidebar(); return; }
    if (combo === (S.state?.shortcuts['zen'] || 'Ctrl+Alt+F')) { e.preventDefault(); e.stopPropagation(); toggleZen(); return; }
    const a = shortcutAction(combo);
    if (a) {
      e.preventDefault();
      e.stopPropagation();
      if (layerStack.length && a !== 'palette') return;
      runAction(a);
    }
  }, true);

  async function setMode(mode) {
    const f = floor();
    if (!f || f.mode === mode) return;
    S.peek = null;
    act('view', { mode, floor: f.id, workspace: ws().id });
  }
  function relayoutSoon() { for (const ms of [40, 340]) setTimeout(() => { if (S.state && floor().mode !== 'canvas') layoutTiles(floor()); moveThumb($('#modeSeg')); }, ms); }
  function toggleSidebar() {
    const app = $('#app');
    if (app.classList.contains('zen')) { toggleZen(); return; }
    app.classList.toggle('side-hidden');
    localStorage.setItem('regente.sidebar', app.classList.contains('side-hidden') ? 'hidden' : 'shown');
    $('#sideBtn').classList.toggle('on', !app.classList.contains('side-hidden'));
    relayoutSoon();
  }
  function toggleZen() {
    const app = $('#app');
    app.classList.toggle('zen');
    app.classList.remove('peek');
    localStorage.setItem('regente.zen', app.classList.contains('zen') ? '1' : '0');
    $('#zenBtn').classList.toggle('on', app.classList.contains('zen'));
    if (app.classList.contains('zen')) toast('Modo foco: passe o mouse no topo para ver a barra · Ctrl+Alt+F sai');
    relayoutSoon();
  }
  if (localStorage.getItem('regente.sidebar') === 'hidden') $('#app').classList.add('side-hidden');
  if (localStorage.getItem('regente.zen') === '1') { $('#app').classList.add('zen'); $('#zenBtn').classList.add('on'); }
  $('#sideBtn').classList.toggle('on', !$('#app').classList.contains('side-hidden'));
  $('#zenHot').addEventListener('mouseenter', () => $('#app').classList.add('peek'));
  $('#toolbar').addEventListener('mouseleave', e => { if (!layerStack.length && e.clientY > 50) $('#app').classList.remove('peek'); });

  // ---------- janela sem decoração (só no app GTK) ----------
  if (START.frameless && window.ipc) {
    const root = document.documentElement;
    root.classList.add('frameless');
    window.__win = st => root.classList.toggle('win-max', !!(st.maximized || st.fullscreen));
    // áreas vazias da barra de cima (e da lateral) arrastam a janela; duplo clique maximiza
    const noDrag = 'button, input, select, textarea, a, [contenteditable], .island-panel, .floors, .flows';
    const dragZone = el => el.addEventListener('mousedown', e => {
      if (e.button !== 0 || e.target.closest(noDrag)) return;
      e.preventDefault();
      post({ t: e.detail === 2 ? 'win-maximize' : 'win-drag' });
    });
    dragZone($('#toolbar'));
    dragZone($('#sidebar'));
    $('#winCtl').addEventListener('click', e => {
      const b = e.target.closest('[data-win]');
      if (b) post({ t: 'win-' + b.dataset.win });
    });
    $('#resizeEdges').addEventListener('mousedown', e => {
      const edge = e.target.dataset.edge;
      if (e.button !== 0 || !edge) return;
      e.preventDefault();
      post({ t: 'win-resize', edge });
    });
  }

  // ---------- arrastar para trocar (mosaico e colmeia) ----------
  $('#tiles').addEventListener('mousedown', e => {
    const head = e.target.closest('.term-head');
    if (!head || e.button !== 0 || e.target.closest('button')) return;
    const el = head.closest('.term');
    const sx = e.clientX, sy = e.clientY;
    const base = el.style.transform;
    let dragging = false, target = null;
    const move = ev => {
      const dx = ev.clientX - sx, dy = ev.clientY - sy;
      if (!dragging && Math.hypot(dx, dy) < 6) return;
      if (!dragging) { dragging = true; el.classList.add('dragging'); }
      el.style.transform = `${base} translate(${dx}px, ${dy}px)`;
      el.style.pointerEvents = 'none';
      const under = document.elementFromPoint(ev.clientX, ev.clientY)?.closest('.term');
      if (target && target !== under) target.classList.remove('drop-target');
      target = under && under !== el ? under : null;
      target && target.classList.add('drop-target');
    };
    const up = () => {
      removeEventListener('mousemove', move);
      removeEventListener('mouseup', up);
      el.style.pointerEvents = '';
      if (!dragging) return;
      el.classList.remove('dragging');
      el.style.transform = base;
      if (target) {
        target.classList.remove('drop-target');
        act('swap', { a: el.dataset.id, b: target.dataset.id });
      }
    };
    addEventListener('mousemove', move);
    addEventListener('mouseup', up);
  });
  $('#tiles').addEventListener('click', e => {
    const el = e.target.closest('.term.collapsed');
    if (el && !e.target.closest('button, input')) { S.peek = el.dataset.id; layoutTiles(floor()); setTimeout(() => views.get(el.dataset.id)?.focus(), 400); }
    else if (S.peek && !e.target.closest(`.term[data-id="${S.peek}"]`)) { S.peek = null; layoutTiles(floor()); }
  });

  // ---------- ligações da página ----------
  $('#wsSwitch').addEventListener('click', wsMenu);
  $('#newFloor').addEventListener('click', newFloorSheet);
  $('#manageFlows').addEventListener('click', () => window.RegSettings.open('flows'));
  $('#manageTemplates').addEventListener('click', () => window.RegSettings.open('templates'));
  $('#reloadKit').addEventListener('click', () => loadKit().then(() => toast('Agentes, skills e templates recarregados')));
  $('#openSettings').addEventListener('click', () => window.RegSettings.open());
  $('#paletteBtn').addEventListener('click', palette);
  $('#sideBtn').addEventListener('click', toggleSidebar);
  $('#zenBtn').addEventListener('click', toggleZen);
  $('#floorPick').addEventListener('click', () => {
    const w = ws(), f = floor();
    menu([
      { title: w.name },
      ...w.floors.map(x => ({ label: x.name, right: `${x.terminals.length}`, checked: x.id === f.id, action: () => selectFloor(x.id) })),
      { icon: '＋', label: 'Novo andar…', action: newFloorSheet },
      { sep: true },
      { title: 'Pasta dos novos terminais' },
      { icon: '📁', label: f.term_dir || `${f.dir} (pasta do andar)`, action: async () => {
        const r = await pickFolder({ title: `Pasta dos novos terminais · ${f.name}`, start: f.term_dir || f.dir });
        if (r) act('floor.term_dir', { floor: f.id, workspace: w.id, dir: r.dir }, x => x.text);
      } },
      f.term_dir && { icon: '✕', label: 'Voltar para a pasta do andar', action: () => act('floor.term_dir', { floor: f.id, workspace: w.id }, x => x.text) },
      { sep: true },
      { title: 'Workspaces' },
      ...S.state.workspaces.map(x => ({ label: x.name, checked: x.id === w.id, action: () => act('workspace.select', { workspace: x.id }) })),
      { icon: '＋', label: 'Novo workspace…', action: newWorkspaceSheet },
    ], $('#floorPick'));
  });
  $('#newTermBtn').addEventListener('click', () => newTerminalSheet());
  $('#modeSeg').addEventListener('click', e => { const b = e.target.closest('button[data-mode]'); if (b) setMode(b.dataset.mode); });
  $('#areaBtn').addEventListener('click', () => {
    const f = floor();
    if (f.mode === 'canvas') return;
    const cur = f.mode === 'colmeia' ? f.area_colmeia : f.area_mosaico;
    menu([{ title: `Áreas · ${MODE_LABEL[f.mode]}` }, ...AREAS[f.mode].map(a => ({ label: AREA_LABEL[a], checked: a === cur, action: () => act('area', { preset: a }) }))], $('#areaBtn'));
  });
  $('#empty').addEventListener('click', e => {
    const b = e.target.closest('[data-act]');
    if (!b) return;
    if (b.dataset.act === 'new-terminal') newTerminalSheet();
    else runFlowSheet();
  });
  new ResizeObserver(() => { if (S.state && floor().mode !== 'canvas') layoutTiles(floor()); moveThumb($('#modeSeg')); }).observe($('#stage'));
  matchMedia('(prefers-color-scheme: light)').addEventListener('change', applyTheme);
  if (window.ipc) post({ t: 'hello' });

  // `regente app --open=settings:skills` etc. (usado também nos screenshots)
  function handleStart() {
    if (S.started) return;
    S.started = true;
    const open = START.open || new URLSearchParams(location.search).get('open');
    if (!open) return;
    const [what, arg] = open.split(':');
    setTimeout(() => {
      if (what === 'settings') window.RegSettings.open(arg || 'agents');
      else if (what === 'palette') palette();
      else if (what === 'new') newTerminalSheet();
      else if (what === 'floor') newFloorSheet();
      else if (what === 'flow') runFlowSheet(S.flows.find(f => f.name === arg));
      else if (what === 'island') $('#island').click();
    }, 400);
  }

  // API para canvas.js e settings.js
  window.Reg = {
    S, rpc, act, h, esc, $, ws, floor, status, roleOf, hexRgb, toast, menu, alertBox, confirmBox, promptBox,
    sheet, closeLayer, pushLayer, row, group, switchEl, segmented, select, sizePicker, views, ensureView,
    termMenu, setFocused, goToTerm, post, loadFlows, loadKit, runFlowSheet, comboOf, newTerminalSheet, COLORS, STATUS_LABEL,
    get flows() { return S.flows; },
    pickFolder, folderField, portalViews, newPortal,
    AREA_LABEL, AREAS,
  };
})();
