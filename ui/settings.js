// Ajustes (fase 8): ver e editar agentes (presets), roles, skills, subagentes,
// fluxos, atalhos e aparência. Arquivos são gravados pelo daemon com backup e
// checagem de conflito (o arquivo no disco continua sendo a fonte da verdade).
(function () {
  'use strict';
  const R = () => window.Reg;

  const SECTIONS = [
    ['agents', 'Agentes', '#FF9F0A', '◉'],
    ['roles', 'Roles', '#5E5CE6', '◇'],
    ['skills', 'Skills', '#BF5AF2', '✦'],
    ['subagents', 'Subagentes', '#40C8E0', '⌁'],
    ['flows', 'Fluxos', '#30D158', '▶'],
    ['templates', 'Templates', '#FFD60A', '▣'],
    ['layout', 'Layout', '#FF375F', '▦'],
    ['shortcuts', 'Atalhos', '#8E8E93', '⌘'],
    ['appearance', 'Aparência', '#0A84FF', '◐'],
    ['about', 'Sobre', '#636366', 'i'],
  ];
  const SHORTCUT_LABELS = {
    palette: 'Paleta de comandos', 'new-terminal': 'Novo terminal', 'cycle-mode': 'Alternar modo (canvas → mosaico → colmeia)',
    'mode-canvas': 'Modo Canvas', 'mode-mosaico': 'Modo Mosaico', 'mode-colmeia': 'Modo Colmeia',
    'pin-focused': 'Fixar terminal focado na Área 1', 'unpin-focused': 'Desafixar terminal focado',
    'focus-1': 'Focar terminal 1 (e 2…9 com o mesmo prefixo)', 'next-floor': 'Próximo andar', 'prev-floor': 'Andar anterior', settings: 'Ajustes',
  };

  let entry = null, section = 'agents', selected = null, dirty = false, capturing = null;
  let cache = { skills: null, subagents: null, flows: null, templates: null };
  let nav, main;

  function isOpen() { return !!entry; }

  async function guard() {
    if (!dirty) return true;
    const ok = await R().confirmBox('Descartar alterações?', 'Você tem mudanças que ainda não foram salvas.', 'Descartar', true);
    if (ok) dirty = false;
    return ok;
  }

  function open(sec, path) {
    const { h, sheet, closeLayer } = R();
    if (entry) { go(sec || section, path); return; }
    section = sec || section;
    selected = path ? { path, file: section === 'templates' ? null : path } : null;
    dirty = false;
    nav = h('nav', { class: 'set-nav' });
    main = h('div', { class: 'set-main' });
    entry = sheet({
      title: 'Ajustes', wide: true,
      right: h('button', { class: 'plain-btn', style: { fontWeight: 650 }, onclick: async () => { if (await guard()) closeLayer(entry); } }, 'OK'),
      body: h('div', { class: 'settings' }, nav, main),
      onClose: () => { entry = null; capturing = null; },
    });
    entry.el.querySelector('.sheet-body').style.padding = '0';
    drawNav();
    drawSection();
  }

  async function go(sec, path) {
    if (sec === section && !path) return;
    if (!(await guard())) return;
    section = sec;
    selected = path ? { path, file: section === 'templates' ? null : path } : null;
    drawNav();
    drawSection();
  }

  function drawNav() {
    const { h, S } = R();
    const counts = { agents: S.state.presets.length, roles: S.state.roles.length, skills: cache.skills?.length, subagents: cache.subagents?.length, flows: cache.flows?.length, templates: cache.templates?.length };
    nav.replaceChildren(...SECTIONS.map(([id, label, color, icon]) => h('button', { class: 'nav-item' + (id === section ? ' on' : ''), onclick: () => go(id) },
      h('span', { class: 'nav-icon', style: { background: color } }, icon), h('span', {}, label), counts[id] != null && h('span', { class: 'count' }, counts[id]))));
  }

  function refresh() {
    if (!entry) return;
    drawNav();
    if (['agents', 'roles'].includes(section) && !dirty) drawSection();
  }

  function drawSection() {
    main.className = 'set-main';
    ({ agents, roles, layout, skills: () => files('skills'), subagents: () => files('subagents'), flows: () => files('flows'), templates: () => files('templates'), shortcuts, appearance, about })[section]();
  }

  const listPane = () => R().h('div', { class: 'set-list' });
  const detailPane = (fill) => R().h('div', { class: 'set-detail' + (fill ? ' fill' : '') });
  const markDirty = () => { dirty = true; };
  const li = (on, color, icon, title, sub, onclick) => {
    const { h } = R();
    return h('button', { class: 'li' + (on ? ' on' : ''), onclick }, h('span', { class: 'li-icon', style: { background: color } }, icon), h('span', { class: 'li-text' }, h('b', {}, title), sub && h('small', {}, sub)));
  };
  const swatches = (value, onPick) => {
    const { h, COLORS } = R();
    const wrap = h('div', { class: 'swatches' });
    let cur = (value || '').toUpperCase();
    for (const [c, label] of COLORS) {
      const b = h('button', { class: 'swatch' + (c === cur ? ' on' : ''), title: label, style: { background: c, color: c } });
      b.addEventListener('click', () => { cur = c; wrap.querySelectorAll('.swatch').forEach(x => x.classList.toggle('on', x === b)); onPick(c); });
      wrap.append(b);
    }
    wrap.getValue = () => cur;
    return wrap;
  };
  const empty = (text) => R().h('div', { style: { margin: 'auto', color: 'var(--label-2)', textAlign: 'center', padding: '40px' } }, text);

  // ---------- agentes (presets) ----------
  function agents() {
    const { h, S, act, confirmBox, promptBox, row, group, switchEl } = R();
    const list = listPane(), detail = detailPane();
    const presets = S.state.presets;
    if (!selected || !presets.find(p => p.name === selected)) selected = presets[0]?.name;
    const usage = name => S.state.workspaces.flatMap(w => w.floors.flatMap(f => f.terminals)).filter(t => t.preset === name);
    list.append(...presets.map(p => li(p.name === selected, p.color, (p.name[0] || '?').toUpperCase(), p.name, p.command || 'shell', async () => { if (await guard()) { selected = p.name; drawSection(); } })),
      h('button', { class: 'add', onclick: async () => {
        const n = await promptBox('Novo agente', 'Nome do preset (aparece ao criar terminais e para o Maestro recrutar).', '', 'Criar');
        if (n && n.trim()) { await act('preset', { action: 'create', name: n.trim(), command: '' }); selected = n.trim(); dirty = false; drawSection(); }
      } }, '＋ Novo agente'));
    const p = presets.find(x => x.name === selected);
    if (p) {
      const name = h('input', { value: p.name, oninput: markDirty });
      const cmd = h('input', { class: 'mono', value: p.command, placeholder: 'vazio = shell do usuário', oninput: markDirty });
      let color = p.color;
      const sw = swatches(p.color, c => { color = c; markDirty(); });
      const maestro = switchEl(p.maestro, markDirty), quick = switchEl(p.quick_start, markDirty), recruit = switchEl(p.recruitable, markDirty);
      const users = usage(p.name);
      const status = h('span', {});
      const save = async () => {
        try {
          await R().rpc('preset', { action: 'set', name: p.name, rename: name.value.trim() !== p.name ? name.value.trim() : undefined, command: cmd.value, color, maestro: maestro.getValue(), quick_start: quick.getValue(), recruitable: recruit.getValue() });
          dirty = false;
          selected = name.value.trim() || p.name;
          R().toast('Agente salvo');
        } catch (e) { R().toast(e.message, true); }
      };
      detail.append(
        h('div', { class: 'detail-head' }, h('span', { class: 'li-icon', style: { background: p.color } }, (p.name[0] || '?').toUpperCase()), h('div', {}, h('h3', {}, p.name), h('p', {}, users.length ? `Usado por ${users.length} terminal(is): ${users.map(t => t.name).join(', ')}` : 'Nenhum terminal usa este preset agora'))),
        ...group('Preset', [row('Nome', name), row('Comando', cmd), row('Cor do vidro', sw)], 'O comando roda pelo shell interativo; quando o agente sai, o terminal fica no shell na mesma pasta.'),
        ...group('Comportamento', [row('Nasce como Maestro', maestro), row('Na criação rápida', quick), row('O Maestro pode recrutar', recruit)]),
        h('div', { class: 'detail-actions' }, h('button', { class: 'danger-btn', onclick: async () => {
          if (await confirmBox(`Apagar "${p.name}"?`, 'Terminais já criados com ele continuam iguais.', 'Apagar', true)) { await act('preset', { action: 'delete', name: p.name }); dirty = false; selected = null; drawSection(); }
        } }, 'Apagar'), h('span', { class: 'spacer' }), status, h('button', { class: 'tint-btn', style: { paddingLeft: '14px' }, onclick: save }, 'Salvar')),
      );
    }
    main.replaceChildren(list, detail);
  }

  // ---------- roles ----------
  const lastSaved = new Map();
  function roles() {
    const { h, S, ws, act, confirmBox, promptBox, row, group, segmented } = R();
    const list = listPane(), detail = detailPane();
    const w = ws();
    const all = S.state.roles;
    if (!selected || !all.find(r => r.id === selected)) selected = all[0]?.id;
    const local = all.filter(r => r.workspace === w.id), global = all.filter(r => !r.workspace), other = all.filter(r => r.workspace && r.workspace !== w.id);
    const users = r => S.state.workspaces.flatMap(x => x.floors.flatMap(f => f.terminals)).filter(t => t.role === r.id);
    const item = r => li(r.id === selected, r.color || '#5E5CE6', '◇', r.name, (r.prompt || '').slice(0, 60), async () => { if (await guard()) { selected = r.id; drawSection(); } });
    if (local.length) list.append(h('div', { class: 'group-title' }, `Workspace · ${w.name}`), ...local.map(item));
    list.append(h('div', { class: 'group-title' }, 'Globais'), ...(global.length ? global.map(item) : [h('div', { class: 'flow-empty' }, 'Nenhum')]));
    if (other.length) list.append(h('div', { class: 'group-title' }, 'Outros workspaces'), ...other.map(item));
    list.append(h('button', { class: 'add', onclick: async () => {
      const n = await promptBox('Novo role', 'O nome que você passa em --role ao recrutar.', '', 'Criar');
      if (!n || !n.trim()) return;
      try {
        await R().rpc('role', { action: 'create', name: n.trim(), prompt: 'Descreva aqui a responsabilidade do agente. Rode `maestri list` antes de pedir algo a alguém.', scope: 'global' });
        dirty = false;
        setTimeout(() => { const r = R().S.state.roles.find(x => x.name === n.trim()); selected = r && r.id; drawSection(); }, 120);
      } catch (e) { R().toast(e.message, true); }
    } }, '＋ Novo role'));

    const r = all.find(x => x.id === selected);
    if (!r) { detail.append(empty('Crie um role para dar uma responsabilidade fixa aos agentes.')); main.replaceChildren(list, detail); return; }
    if (!lastSaved.has(r.id)) lastSaved.set(r.id, r.prompt);
    const name = h('input', { value: r.name, oninput: markDirty });
    let scope = r.workspace ? 'current' : 'global';
    const scopeSeg = segmented([['global', 'Global'], ['current', `Só ${w.name}`]], scope, v => { scope = v; markDirty(); });
    let color = r.color;
    const sw = swatches(r.color, c => { color = c; markDirty(); });
    const prompt = h('textarea', { class: 'editor', spellcheck: 'false', style: { minHeight: '300px' }, oninput: markDirty });
    prompt.value = r.prompt;
    const used = users(r);
    const save = async restart => {
      try {
        const base = r.name;
        await R().rpc('role', { action: 'write', name: base, prompt: prompt.value });
        const extra = {};
        if (name.value.trim() && name.value.trim() !== base) extra.rename = name.value.trim();
        if (scope !== (r.workspace ? 'current' : 'global')) extra.scope = scope;
        if ((color || '') !== (r.color || '')) extra.color = color;
        if (Object.keys(extra).length || restart) await R().rpc('role', { action: 'edit', name: base, ...extra, restart: !!restart });
        lastSaved.set(r.id, r.prompt);
        dirty = false;
        R().toast(restart && used.length ? `Role salvo; ${used.length} agente(s) reiniciado(s)` : 'Role salvo');
      } catch (e) { R().toast(e.message, true); }
    };
    detail.append(
      h('div', { class: 'detail-head' }, h('span', { class: 'li-icon', style: { background: r.color || '#5E5CE6' } }, '◇'), h('div', {}, h('h3', {}, r.name), h('p', {}, used.length ? `Usado por: ${used.map(t => t.name).join(', ')}` : 'Nenhum terminal usa este role agora'))),
      ...group('Role', [row('Nome', name), row('Escopo', scopeSeg), row('Cor', sw)]),
      h('div', { class: 'group-title' }, 'Prompt (o agente recebe como <your_assigned_role>)'), prompt,
      h('div', { class: 'group-foot' }, 'Os arquivos CLAUDE.md e AGENTS.md do role são regravados quando o agente reinicia. O estado anterior fica em ~/.config/regente/backup/.'),
      h('div', { class: 'detail-actions' },
        h('button', { class: 'danger-btn', onclick: async () => { if (await confirmBox(`Apagar o role "${r.name}"?`, used.length ? `${used.length} terminal(is) ficam sem role (continuam rodando).` : null, 'Apagar', true)) { await act('role', { action: 'delete', name: r.name }); dirty = false; selected = null; drawSection(); } } }, 'Apagar'),
        h('button', { class: 'gray-btn', title: 'Volta o prompt salvo quando você abriu este role', onclick: () => { prompt.value = lastSaved.get(r.id) || r.prompt; markDirty(); } }, 'Desfazer'),
        h('span', { class: 'spacer' }),
        used.length && h('button', { class: 'gray-btn', onclick: () => save(true) }, 'Salvar e reiniciar agentes'),
        h('button', { class: 'tint-btn', style: { paddingLeft: '14px' }, onclick: () => save(false) }, 'Salvar')),
    );
    main.replaceChildren(list, detail);
  }

  // ---------- skills, subagentes, fluxos (arquivos) ----------
  const TEMPLATES = {
    skills: name => `---\nname: ${name}\ndescription: Quando usar esta skill, em uma frase.\n---\n\n# ${name}\n\nPassos e regras da skill.\n`,
    subagents: name => `---\nname: ${name}\ndescription: Quando delegar para este subagente.\n---\n\nVocê é ${name}. Descreva aqui o papel, as ferramentas e as regras.\n`,
    templates: name => `---\nname: ${name}\ndescription: Quando usar este template, em uma frase.\ncor: "#0B7285"\n---\n\n## Quando usar\n\n## Estrutura\n\n## Visual\n\n## Componentes\n\n## Prompt\n\nCrie um artefato seguindo este template sobre <assunto>.\n`,
    flows: name => `# Fluxo fixo: monta um andar de uma vez.\nnome: ${name}\ndescricao: O que este fluxo monta\nparametros: [task_dir]\nandar: ${name}\nmodo: mosaico\nareas: foco-esquerda\nreaproveitar: true\nterminais:\n  - nome: "Agente · {{task}}"\n    preset: Claude Code\n    dir: "{{task_dir}}"\n    fixar: 1\n    tamanho: { mosaico: 2x2, colmeia: foco }\n  - nome: "Shell · {{task}}"\n    preset: Shell\n    dir: "{{task_dir}}"\n    tamanho: { mosaico: 1x1, colmeia: compacto }\n`,
  };
  const slug = s => s.trim().toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');

  async function files(kind) {
    const { h } = R();
    const list = listPane(), detail = detailPane(true);
    main.replaceChildren(list, detail);
    list.append(h('div', { class: 'flow-empty' }, 'Carregando…'));
    let data;
    try { data = await R().rpc('cfg', { action: 'list', kind }); } catch (e) { list.replaceChildren(h('div', { class: 'flow-empty' }, e.message)); return; }
    cache[kind] = data.items;
    drawNav();
    if (section !== kind) return;
    const items = data.items;
    if (!selected || !items.find(i => i.path === selected.path)) selected = items[0] ? { path: items[0].path, file: kind === 'templates' ? null : items[0].path } : null;
    const color = { skills: '#BF5AF2', subagents: '#40C8E0', templates: '#FFD60A' }[kind] || '#30D158';
    const scopes = [...new Set(items.map(i => i.scope))];
    list.replaceChildren();
    for (const sc of scopes) {
      list.append(h('div', { class: 'group-title' }, sc));
      for (const it of items.filter(i => i.scope === sc)) {
        list.append(li(selected && it.path === selected.path, color, kind === 'flows' ? '▶' : (it.name[0] || '?').toUpperCase(), it.name, it.description || it.path.split('/').slice(-2).join('/'),
          async () => { if (await guard()) { selected = { path: it.path, file: kind === 'templates' ? null : it.path }; files(kind); } }));
      }
    }
    if (!items.length) list.append(h('div', { class: 'flow-empty' }, { skills: 'Nenhuma skill encontrada', subagents: 'Nenhum subagente encontrado', templates: 'Nenhum template' }[kind] || 'Nenhum fluxo'));
    list.append(h('button', { class: 'add', onclick: () => createFile(kind, data.roots) }, { skills: '＋ Nova skill', subagents: '＋ Novo subagente', templates: '＋ Novo template' }[kind] || '＋ Novo fluxo'));
    const it = selected && items.find(i => i.path === selected.path);
    requestAnimationFrame(() => list.querySelector('.li.on')?.scrollIntoView({ block: 'nearest' }));
    if (!it) { detail.append(empty('Nada selecionado.')); return; }
    fileEditor(kind, it, detail, color);
  }

  async function createFile(kind, roots) {
    const { menu, promptBox, toast } = R();
    const ask = async root => {
      const n = await promptBox({ flows: 'Novo fluxo', skills: 'Nova skill', templates: 'Novo template' }[kind] || 'Novo subagente', root ? `Em ${root.path}` : null, '', 'Criar');
      if (!n || !slug(n)) return;
      try {
        if (kind === 'flows') {
          await R().rpc('flow', { action: 'save', content: TEMPLATES.flows(slug(n)) });
          R().loadFlows();
        } else {
          const path = kind === 'skills' ? `${root.path}/${slug(n)}/SKILL.md` : `${root.path}/${slug(n)}.md`;
          await R().rpc('cfg', { action: 'write', path, content: TEMPLATES[kind](slug(n)), mtime: 0 });
          selected = { path, file: path };
        }
        dirty = false;
        files(kind);
      } catch (e) { toast(e.message, true); }
    };
    if (kind === 'flows') return ask(null);
    if (kind === 'templates') return ask(roots[0]);
    menu([{ title: 'Onde criar' }, ...roots.map(r => ({ icon: r.exists ? '▤' : '＋', label: r.scope, right: r.exists ? '' : 'nova pasta', action: () => ask(r) }))], document.querySelector('.set-list .add'));
  }

  // prévia do exemplo de um template: o .html numa moldura isolada (sem acesso ao app)
  async function templatePreview(it, detail, color, tabs) {
    const { h } = R();
    const html = (it.files || []).find(f => f.endsWith('.html'));
    const frame = h('iframe', { class: 'tpl-preview', sandbox: 'allow-scripts', referrerpolicy: 'no-referrer' });
    detail.replaceChildren(
      h('div', { class: 'detail-head' }, h('span', { class: 'li-icon', style: { background: color } }, (it.name[0] || '?').toUpperCase()), h('div', {}, h('h3', {}, it.name), h('p', {}, it.description || ''))),
      tabs,
      html ? h('div', { class: 'tpl-frame' }, frame)
        : h('div', { class: 'flow-empty', style: { padding: '24px 4px' } }, `Sem exemplo ainda. Crie ${it.path.replace(/\.md$/, '.html')} com uma página de exemplo deste template (ou peça a um agente) e clique em ↻ na barra lateral.`),
    );
    if (!html) return;
    try { frame.srcdoc = (await R().rpc('cfg', { action: 'read', path: html })).content; }
    catch (e) { frame.replaceWith(h('div', { class: 'warn-note' }, e.message)); }
  }

  async function fileEditor(kind, it, detail, color) {
    const { h, confirmBox, alertBox, toast } = R();
    // daemon antigo não lista o .html: procura o exemplo com o mesmo nome
    if (kind === 'templates' && !(it.files || []).some(f => f.endsWith('.html'))) {
      const guess = it.path.replace(/\.md$/, '.html');
      try { await R().rpc('cfg', { action: 'read', path: guess }); it.files = [...(it.files || [it.path]), guess]; } catch {}
    }
    if (kind === 'templates' && !selected.file) selected.file = (it.files || []).some(f => f.endsWith('.html')) ? 'preview' : it.path;
    if (kind === 'templates') {
      const cur = selected.file;
      const tabList = [['preview', 'Prévia'], ...(it.files || [it.path]).map(f => [f, f.split('/').pop()])];
      const tabsEl = h('div', { class: 'file-tabs' }, ...tabList.map(([f, label]) => h('button', { class: f === cur ? 'on' : '', onclick: async () => { if (f !== cur && await guard()) { selected.file = f; fileEditor(kind, it, detail, color); } } }, label)));
      if (cur === 'preview') return templatePreview(it, detail, color, tabsEl);
      it = { ...it, _tabs: tabsEl };
    }
    const file = selected.file || it.path;
    const tabs = h('div', { class: 'file-tabs' }, ...(it.files || [it.path]).map(f => h('button', { class: f === file ? 'on' : '', onclick: async () => { if (f !== file && await guard()) { selected.file = f; fileEditor(kind, it, detail, color); } } }, f.split('/').pop())));
    const ta = h('textarea', { class: 'editor tall', spellcheck: 'false', oninput: () => { markDirty(); note.textContent = 'não salvo'; note.className = 'warn-note'; } });
    const note = h('span', {});
    detail.replaceChildren(
      h('div', { class: 'detail-head' }, h('span', { class: 'li-icon', style: { background: color } }, kind === 'flows' ? '▶' : (it.name[0] || '?').toUpperCase()), h('div', {}, h('h3', {}, it.name), h('p', {}, it.description ? it.description + ' · ' : '', file))),
      it._tabs || (kind === 'skills' && (it.files || []).length > 1 ? tabs : null),
      h('div', { class: 'editor-wrap' }, ta),
    );
    let info;
    try { info = await R().rpc('cfg', { action: 'read', path: file }); } catch (e) { ta.value = ''; note.textContent = e.message; note.className = 'warn-note'; }
    if (info) { ta.value = info.content; }
    if (it.readonly) {
      ta.readOnly = true;
      detail.append(h('div', { class: 'detail-actions' }, h('span', { class: 'spacer' }), h('span', { class: 'saved-note' }, `Só leitura: vem do plugin ${it.plugin} do Claude Code e é atualizado por ele.`)));
      return;
    }
    let mtime = info ? info.mtime : 0;
    const save = async (force) => {
      try {
        const r = await R().rpc('cfg', { action: 'write', path: file, content: ta.value, mtime: force ? 0 : mtime });
        mtime = r.mtime;
        dirty = false;
        note.textContent = '✓ salvo · cópia anterior nos backups';
        note.className = 'saved-note';
        if (kind === 'flows') R().loadFlows();
      } catch (e) {
        if (/conflito/.test(e.message)) {
          const r = await alertBox({ title: 'O arquivo mudou no disco', message: 'Alguém (ou um agente) editou este arquivo depois que você abriu.', actions: [{ label: 'Recarregar do disco', value: 'reload' }, { label: 'Sobrescrever', value: 'force', danger: true }, { label: 'Cancelar', value: null }], vertical: true });
          if (r === 'reload') { dirty = false; fileEditor(kind, it, detail, color); }
          else if (r === 'force') save(true);
        } else toast(e.message, true);
      }
    };
    const actions = h('div', { class: 'detail-actions' },
      h('button', { class: 'danger-btn', onclick: async () => {
        if (await confirmBox(`Apagar ${file.split('/').pop()}?`, 'Uma cópia fica em ~/.config/regente/backup/.', 'Apagar', true)) {
          try { await R().rpc(kind === 'flows' ? 'flow' : 'cfg', kind === 'flows' ? { action: 'delete', name: it.name } : { action: 'delete', path: file }); dirty = false; selected = null; files(kind); if (kind === 'flows') R().loadFlows(); } catch (e) { toast(e.message, true); }
        }
      } }, 'Apagar'),
      h('button', { class: 'gray-btn', title: 'Volta a última cópia salva antes desta', onclick: async () => {
        try { const r = await R().rpc('cfg', { action: 'undo', path: file }); ta.value = r.content; mtime = r.mtime; dirty = false; note.textContent = '↶ versão anterior restaurada'; note.className = 'saved-note'; } catch (e) { toast(e.message, true); }
      } }, 'Desfazer'),
      kind === 'flows' && h('button', { class: 'gray-btn', onclick: async () => { try { const r = await R().rpc('flow', { action: 'validate', content: ta.value }); toast(r.text); } catch (e) { toast(e.message, true); } } }, 'Validar'),
      kind === 'flows' && h('button', { class: 'gray-btn', onclick: () => { const fl = R().flows.find(x => x.name === it.name); if (fl) { R().closeLayer(entry); R().runFlowSheet(fl); } } }, 'Rodar…'),
      h('span', { class: 'spacer' }), note,
      h('button', { class: 'tint-btn', style: { paddingLeft: '14px' }, onclick: () => save(false) }, 'Salvar'));
    detail.append(actions);
    ta.addEventListener('keydown', e => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); save(false); }
      if (e.key === 'Tab') { e.preventDefault(); const s = ta.selectionStart; ta.setRangeText('  ', s, ta.selectionEnd, 'end'); markDirty(); }
    });
  }

  // ---------- layout: tamanhos padrão e áreas de cada andar ----------
  function layout() {
    const { h, S, ws, act, row, group, sizePicker, select, AREA_LABEL, AREAS } = R();
    main.className = 'set-main single';
    const detail = detailPane();
    const w = ws();
    const floorRows = w.floors.map(f => {
      const m = select(AREAS.mosaico.map(a => [a, AREA_LABEL[a]]), f.area_mosaico);
      const c = select(AREAS.colmeia.map(a => [a, AREA_LABEL[a]]), f.area_colmeia);
      m.addEventListener('change', () => act('area', { preset: m.value, floor: f.id, workspace: w.id, mode: 'mosaico' }, `${f.name}: ${AREA_LABEL[m.value]} no mosaico`));
      c.addEventListener('change', () => act('area', { preset: c.value, floor: f.id, workspace: w.id, mode: 'colmeia' }, `${f.name}: ${AREA_LABEL[c.value]} na colmeia`));
      return h('div', { class: 'row' }, h('span', { class: 'rl', style: { flex: 1 } }, f.name), h('span', { class: 'rv', style: { flex: 'none', gap: '14px' } }, h('small', {}, 'Mosaico'), m, h('small', {}, 'Colmeia'), c));
    });
    detail.append(
      ...group('Tamanho de um terminal novo', [
        row('Mosaico', sizePicker('mosaico', S.state.default_size_mosaico || '1x1', v => act('settings.set', { default_size_mosaico: v }, 'Tamanho padrão salvo'))),
        row('Colmeia', sizePicker('colmeia', S.state.default_size_colmeia || 'normal', v => act('settings.set', { default_size_colmeia: v }, 'Tamanho padrão salvo'))),
      ], 'Vale quando o tamanho não é escolhido (folha de novo terminal, recruit e new sem --size). O tamanho de cada terminal muda no menu dele.'),
      ...group(`Áreas por andar · ${w.name}`, floorRows, 'Foco à esquerda e Foco no centro usam o terminal fixado na Área 1; Dois focos usa as Áreas 1 e 2.'),
    );
    main.replaceChildren(detail);
  }

  // ---------- atalhos ----------
  function shortcuts() {
    const { h, S, act, group } = R();
    main.className = 'set-main single';
    const detail = detailPane();
    const rows = Object.keys(SHORTCUT_LABELS).map(k => {
      const kbd = h('button', { class: 'kbd' }, S.state.shortcuts[k] || '—');
      kbd.addEventListener('click', () => {
        if (capturing) return;
        capturing = k;
        kbd.classList.add('capturing');
        kbd.textContent = 'Pressione as teclas…';
        const onKey = e => {
          e.preventDefault();
          e.stopPropagation();
          if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return;
          document.removeEventListener('keydown', onKey, true);
          capturing = null;
          if (e.key === 'Escape') { kbd.classList.remove('capturing'); kbd.textContent = S.state.shortcuts[k] || '—'; return; }
          const combo = e.key === 'Backspace' ? '' : R().comboOf(e);
          if (combo && !/^(Ctrl|Alt|Meta)/.test(combo) && !/^F\d+$/.test(combo)) { R().toast('Use Ctrl, Alt ou uma tecla F (senão o terminal perde a tecla)', true); kbd.classList.remove('capturing'); kbd.textContent = S.state.shortcuts[k] || '—'; return; }
          const clash = Object.entries(S.state.shortcuts).find(([a, v]) => a !== k && v && v === combo);
          act('settings.set', { shortcuts: { [k]: combo } }, clash ? `Atalho salvo (também usado por "${SHORTCUT_LABELS[clash[0]]}")` : 'Atalho salvo');
        };
        document.addEventListener('keydown', onKey, true);
      });
      return h('div', { class: 'row' }, h('span', { class: 'rl', style: { flex: 1 } }, SHORTCUT_LABELS[k]), kbd);
    });
    detail.append(
      ...group('Atalhos de teclado', rows, 'Clique num atalho e pressione a combinação nova. Backspace limpa, Esc cancela. Ctrl+Shift+C/V copiam e colam dentro dos terminais.'),
      h('div', { class: 'detail-actions' }, h('span', { class: 'spacer' }), h('button', { class: 'gray-btn', onclick: () => act('settings.set', { shortcuts: {}, reset_shortcuts: true }, 'Atalhos restaurados').then(() => setTimeout(shortcuts, 150)) }, 'Restaurar padrões')),
    );
    main.replaceChildren(detail);
  }

  // ---------- aparência e estatísticas ----------
  function appearance() {
    const { h, S, act, row, group, segmented, switchEl } = R();
    main.className = 'set-main single';
    const detail = detailPane();
    const theme = segmented([['dark', 'Escuro'], ['light', 'Claro'], ['auto', 'Automático']], S.state.theme, v => act('settings.set', { theme: v }));
    const stats = switchEl(S.state.stats_log, v => act('settings.set', { stats_log: v }, v ? 'Registrando trocas de modo e focos' : 'Registro desligado'));
    // glass look: opacity and blur are stored on this machine (localStorage)
    const G = window.RegGlass;
    const slider = (min, max, step, val, fmt, onInput) => {
      const out = h('span', { class: 'mono', style: { minWidth: '48px', textAlign: 'right' } }, fmt(val));
      const inp = h('input', { type: 'range', min, max, step, value: val, class: 'glass-range' });
      inp.addEventListener('input', () => { const v = parseFloat(inp.value); out.textContent = fmt(v); onInput(v); });
      return h('div', { style: { display: 'flex', alignItems: 'center', gap: '10px' } }, inp, out);
    };
    const glass = G ? [
      row('Opacidade', slider(0.2, 0.95, 0.05, G.opacity, v => v.toFixed(2), v => G.set(v, null))),
      row('Desfoque', slider(0, 60, 2, G.blur, v => `${v}px`, v => G.set(null, v))),
    ] : [];
    const pre = h('pre', { class: 'stats' }, 'Carregando…');
    const load = () => R().rpc('stats', {}).then(r => { pre.textContent = r.text; }).catch(e => { pre.textContent = e.message; });
    load();
    detail.append(
      ...group('Aparência', [row('Tema', theme)]),
      ...group('Vidro', glass, 'Só no tema escuro. Usa o papel de parede do sistema como fundo da janela; sem ele, o fundo fica sólido.'),
      ...group('Comparar mosaico e colmeia', [row('Registrar uso em stats.jsonl', stats)], 'Grava só horários de troca de modo, focos e fixações. Nunca grava o conteúdo dos terminais.'),
      h('div', { class: 'group-title' }, 'Andar atual'), pre,
      h('div', { class: 'detail-actions' }, h('span', { class: 'spacer' }), h('button', { class: 'gray-btn', onclick: load }, 'Atualizar')),
    );
    main.replaceChildren(detail);
  }

  async function about() {
    const { h, row, group } = R();
    main.className = 'set-main single';
    const detail = detailPane();
    const start = window.__REGENTE_START__ || {};
    let dbg = '';
    try { dbg = (await R().rpc('debug', {})).text; } catch (e) { dbg = e.message; }
    detail.append(
      h('div', { class: 'about-big' }, h('img', { src: 'icon.svg', alt: '' }), h('div', {}, h('h3', {}, 'Regente'), h('p', { style: { margin: 0, color: 'var(--label-2)' } }, `versão ${start.version || 'dev'} · seus agentes em canvas, mosaico ou colmeia`))),
      ...group('Daemon', [h('pre', { class: 'stats', style: { borderRadius: 0 } }, dbg)]),
      ...group('Dentro dos terminais', [row('CLI', h('span', { class: 'mono' }, 'maestri … ou regente …'))], 'Os terminais do Regente recebem um `maestri` no PATH que fala com o Regente; fora deles, o Maestri de verdade continua valendo.'),
    );
    main.replaceChildren(detail);
  }

  window.RegSettings = { open, isOpen, refresh, capturing: () => !!capturing };
})();
