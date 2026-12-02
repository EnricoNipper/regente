(() => {
  const stage = document.querySelector('#stage');
  const title = document.querySelector('#modeTitle');
  const info = document.querySelector('#layoutInfo');
  const viewButtons = [...document.querySelectorAll('[data-mode]')];
  const terminalDialog = document.querySelector('#terminalDialog');
  const settingsDialog = document.querySelector('#settingsDialog');
  const toast = document.querySelector('#toast');
  const names = { canvas: 'Canvas espacial', mosaico: 'Mosaico', colmeia: 'Colmeia' };
  const metrics = {
    canvas: '6 terminais · posições livres · 3 conexões',
    mosaico: '6 terminais · área útil 438 × 102',
    colmeia: '6 terminais · todos legíveis · composição celular arredondada'
  };
  let mode = 'mosaico';

  function setMode(next) {
    if (!names[next]) return;
    mode = next;
    stage.className = `stage mode-${mode}`;
    title.textContent = names[mode];
    info.textContent = metrics[mode];
    viewButtons.forEach(button => button.classList.toggle('active', button.dataset.mode === mode));
    const focusLabel = document.querySelector('[data-preset="focus"]');
    focusLabel.textContent = mode === 'colmeia' ? 'Foco central' : mode === 'canvas' ? 'Conexões' : 'Foco 60/40';
    document.body.dataset.mode = mode;
  }

  viewButtons.forEach(button => button.addEventListener('click', () => setMode(button.dataset.mode)));
  document.addEventListener('keydown', event => {
    if (event.key === '1') setMode('canvas');
    if (event.key === '2') setMode('mosaico');
    if (event.key === '3') setMode('colmeia');
    if (event.ctrlKey && event.altKey && event.key.toLowerCase() === 'm') {
      event.preventDefault();
      const modes = ['canvas', 'mosaico', 'colmeia'];
      setMode(modes[(modes.indexOf(mode) + 1) % modes.length]);
    }
    if (event.ctrlKey && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      terminalDialog.showModal();
    }
  });

  document.querySelector('#newTerminal').addEventListener('click', () => terminalDialog.showModal());
  document.querySelector('#commandButton').addEventListener('click', () => terminalDialog.showModal());
  document.querySelector('#settingsButton').addEventListener('click', () => settingsDialog.showModal());
  document.querySelector('#settingsClose').addEventListener('click', () => settingsDialog.close());

  document.querySelectorAll('.size-list').forEach(list => list.addEventListener('click', event => {
    const button = event.target.closest('.size');
    if (!button) return;
    list.querySelectorAll('.size').forEach(item => item.classList.toggle('active', item === button));
  }));

  document.querySelector('#createConfirm').addEventListener('click', () => {
    setTimeout(() => {
      toast.classList.add('show');
      setTimeout(() => toast.classList.remove('show'), 1800);
    }, 80);
  });

  document.querySelectorAll('.terminal').forEach(terminal => terminal.addEventListener('dblclick', () => {
    document.querySelectorAll('.terminal').forEach(item => {
      item.classList.remove('pinned');
      item.querySelector('.pin')?.remove();
    });
    terminal.classList.add('pinned');
    const badge = document.createElement('button');
    badge.className = 'pin active';
    badge.textContent = '⌖ Área 1';
    terminal.querySelector('footer').append(badge);
    toast.textContent = `${terminal.querySelector('strong').textContent} fixado na Área 1`;
    toast.classList.add('show');
    setTimeout(() => { toast.classList.remove('show'); toast.textContent = 'Terminal criado e encaixado'; }, 1600);
  }));

  const settingsBody = document.querySelector('.settings-body');
  const settingsViews = {
    agents: settingsBody.innerHTML,
    roles: `<div class="item-list"><button class="agent-item active"><span class="agent-logo kiro">◇</span><span><b>Executor</b><small>workspace · 5 terminais</small></span><i class="live-dot"></i></button><button class="agent-item"><span class="agent-logo shell">◇</span><span><b>Revisor</b><small>global · 2 terminais</small></span></button><button class="agent-item"><span class="agent-logo shell">◇</span><span><b>Arquiteto</b><small>global · 1 terminal</small></span></button><button class="add-item">＋ Nova role</button></div><div class="editor-panel"><div class="editor-title"><span class="agent-logo kiro">◇</span><div><b>Executor</b><small>Usada por 5 terminais</small></div><button class="danger">Excluir</button></div><label>Nome<input value="Executor"></label><label>Escopo<select><option>Workspace · Pixforce</option><option>Global</option></select></label><label>Prompt da role<textarea>Implemente um passo por vez. Leia o plano e o código relevante antes de editar. Execute os testes direcionados e avise o Maestro quando terminar.</textarea></label><div class="file-note">Ao salvar, você poderá reiniciar os 5 agentes que usam esta role para aplicar o prompt novo.</div><footer><span class="saved">✓ Arquivo local</span><button class="primary">Salvar role</button></footer></div>`,
    skills: `<div class="item-list"><button class="agent-item active"><span class="agent-logo claude">✦</span><span><b>maestri-manager</b><small>~/.claude/skills</small></span></button><button class="agent-item"><span class="agent-logo kiro">✦</span><span><b>discovery</b><small>platapix/.claude/skills</small></span></button><button class="agent-item"><span class="agent-logo shell">✦</span><span><b>pixforce-issue</b><small>platapix/.claude/skills</small></span></button><button class="add-item">＋ Importar skill</button></div><div class="editor-panel"><div class="editor-title"><span class="agent-logo claude">✦</span><div><b>maestri-manager</b><small>SKILL.md · 3 arquivos</small></div><button class="danger">Excluir</button></div><div class="file-tabs"><button class="active">SKILL.md</button><button>manager.sh</button><button>README.md</button></div><label>Conteúdo<textarea class="code-editor"># Maestri Manager\n\nUse esta skill para recrutar, orientar e dispensar agentes no workspace.\n\n## Comandos\n- maestri recruit\n- maestri ask\n- maestri dismiss</textarea></label><div class="file-note">Origem: <code>~/.claude/skills/maestri-manager/SKILL.md</code>. A versão anterior será guardada antes de salvar.</div><footer><span class="saved">✓ Sem alterações</span><button class="primary">Salvar arquivo</button></footer></div>`
  };
  document.querySelectorAll('.settings-nav button').forEach(button => button.addEventListener('click', () => {
    document.querySelectorAll('.settings-nav button').forEach(item => item.classList.toggle('active', item === button));
    const key = button.dataset.setting;
    const label = button.textContent.replace(/\d+/g, '').trim();
    document.querySelector('.settings-content .eyebrow').textContent = `CONFIGURAÇÕES / ${label.toUpperCase()}`;
    document.querySelector('.settings-content h2').textContent = label;
    if (settingsViews[key]) settingsBody.innerHTML = settingsViews[key];
  }));

  const params = new URLSearchParams(location.search);
  if (params.get('anim') === '0') document.documentElement.dataset.anim = '0';
  setMode(params.get('modo') || 'mosaico');
  if (params.get('modal') === 'terminal') terminalDialog.showModal();
  if (params.get('modal') === 'config') settingsDialog.showModal();
  document.documentElement.dataset.ready = 'true';
})();
