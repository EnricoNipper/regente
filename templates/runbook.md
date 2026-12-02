---
name: Runbook
description: Use para um passo a passo operacional em fases, com cada passo marcável, comandos para copiar, o que fazer se der errado e gates explícitos antes de escrever em produção.
referencia: runbook de virada em produção
cor: "#0f6b4f"
---

## Quando usar

- Ligar, migrar ou recuperar algo em produção seguindo passos já validados localmente.
- Quando cada passo precisa dizer se foi verificado, se é gate de decisão ou se ainda não foi verificado em prod.
- Quando quem executa precisa marcar o progresso e outros colegas precisam ver (capacidade `db`, com localStorage como alternativa).
- Não use para explicar a causa de um incidente (use **análise**) nem para planejar uma implementação (use **plano**).

## Estrutura

1. **Cabeçalho fixo** (`header.top`): `h1`, barra de progresso "n de N passos" e navegação por fase em pílulas.
2. **Introdução** `sub`: de onde vem o runbook e o que já foi ou não aplicado em produção.
3. **Callout crítico**: regra de escrita em produção ("só com aprovação explícita") e o gate inicial.
4. **Fases** (`section.phase`): eyebrow "Fase A" em mono na cor de destaque + `h2`. Ordem típica: antes de tocar em prod → infraestrutura → backend → dados/config → validar antes de ligar → ligar e acompanhar (com rollback) → ainda a analisar.
5. **Passo** (`step`): checkbox, título, tag (`ok` verificado local / `gate` decisão / `warn` não verificado em prod), `why` (por quê), `opts` (opções e detalhes), bloco `code` com Copiar, `fail` ("Se der errado:") em âmbar e `obs` opcional.
6. **Referência**: tabela de valores que funcionaram (Item | Valor | Observação) + `details` com o JSON/corpo usado, com Copiar.
7. Os passos ficam num array JS `PH` e são renderizados por JS. O estado vai para `db.collection('steps')`, com espelho em localStorage.

## Visual

- Fontes: só **IBM Plex Sans** 400/500/600 (base de 15px / 1.55; `h1 1.45rem`, `h2 1.15rem`, `h3 1rem`, todos peso 600) e **IBM Plex Mono** 400/500 em código, eyebrow de fase e comandos.
- Largura: `.wrap { max-width: 62rem }` com `padding-block: 20px 64px`; fases com `margin-top: 32px; gap: 12px`.
- Raio 6px em passos, callout e details; 4px em blocos de código e no aviso "Se der errado"; pílulas de 999px.
- Cabeçalho fixo com fundo `--bg` e borda inferior; `body::before` cobre a safe-area.

```css
:root{
  --bg:#f6f7f5; --panel:#ffffff; --fg:#1b2420; --muted:#5d6a63; --line:#dbe0db;
  --accent:#0f6b4f; --accent-soft:#e1f1ea; --warn:#9a5b00; --warn-soft:#fbf0dc; --bad:#a3302a; --bad-soft:#f9e4e2; --code:#eef1ee;
  --sans:"IBM Plex Sans",system-ui,-apple-system,"Segoe UI",sans-serif; --mono:"IBM Plex Mono",ui-monospace,Menlo,monospace;
}
@media (prefers-color-scheme:dark){:root:not([data-theme="light"]){
  --bg:#121815; --panel:#1a221e; --fg:#e6ebe7; --muted:#9aa89f; --line:#2c3832;
  --accent:#58c49c; --accent-soft:#17352a; --warn:#e3b05a; --warn-soft:#3a2d12; --bad:#ef8a83; --bad-soft:#3d1c1a; --code:#101613; color-scheme:dark}}
:root[data-theme="dark"]{ /* mesmos valores do bloco escuro acima */ }
```

## Componentes

**Cabeçalho fixo com progresso e fases**
```html
<header class="top"><div class="in">
  <h1>Runbook migração do banco de pedidos</h1>
  <div class="prog"><span id="pt">0 de 0 passos</span><div class="bar"><i id="pb"></i></div></div>
  <nav class="ph" id="nav" aria-label="Fases"></nav>
</div></header>
```
```css
header.top{position:sticky;top:env(safe-area-inset-top,0px);z-index:9;background:var(--bg);border-bottom:1px solid var(--line);padding-block:12px}
.bar{flex:1;height:6px;border-radius:3px;background:var(--line);overflow:hidden}
.bar i{display:block;height:100%;width:0;background:var(--accent);transition:width .3s}
nav.ph a{font-size:.8rem;color:var(--muted);text-decoration:none;border:1px solid var(--line);border-radius:999px;padding:2px 10px}
```

**Callout de produção**
```html
<div class="callout"><b>Escrita em produção só com aprovação explícita.</b> Cada passo que altera produção precisa de aprovação explícita antes.</div>
```
```css
.callout{border-radius:6px;padding:12px 14px;background:var(--bad-soft);border:1px solid var(--bad);font-size:.92rem;max-width:72ch}
```

**Eyebrow de fase**
```html
<div class="phead"><span class="k">Fase C</span><h2>Backend</h2></div>
```
```css
.phead .k{font-family:var(--mono);font-size:.75rem;color:var(--accent);text-transform:uppercase;letter-spacing:.08em}
```

**Passo marcável**
```html
<div class="step" id="st-c3"><input type="checkbox" id="cb-c3" data-id="c3" aria-label="Aumentar o timeout do job de exportação"><div class="body">
  <div class="t"><b>Aumentar o timeout do job de exportação</b><span class="tag ok">Verificado local</span></div>
  <p class="why">O backend marca como ERROR todo job em PROCESSING há mais de 30 minutos…</p>
  <div class="code"><pre id="c-c3">APP_EXPORT_JOB_TIMEOUT_MINUTES=300</pre><button type="button" data-copy="c-c3">Copiar</button></div>
  <p class="fail"><b>Se der errado:</b> Com o padrão de 30, as exportações grandes param no meio e o progresso se perde.</p>
</div></div>
```
```css
.step{background:var(--panel);border:1px solid var(--line);border-radius:6px;padding:14px 16px;display:grid;grid-template-columns:auto 1fr;gap:4px 12px}
.step.done{opacity:.62}
.step input[type=checkbox]{width:18px;height:18px;margin-top:3px;accent-color:var(--accent)}
.tag{font-size:.72rem;border-radius:999px;padding:1px 8px;border:1px solid var(--line);color:var(--muted);white-space:nowrap}
.tag.ok{color:var(--accent);border-color:var(--accent)}
.tag.gate{color:var(--bad);border-color:var(--bad)}
.tag.warn{color:var(--warn);border-color:var(--warn)}
.fail{background:var(--warn-soft);border-radius:4px;padding:6px 10px;color:var(--fg)}
```

**Bloco de código com Copiar**
```css
.code{position:relative;background:var(--code);border:1px solid var(--line);border-radius:4px}
.code pre{margin:0;padding:10px 64px 10px 12px;overflow-x:auto;font-family:var(--mono);font-size:.8rem;line-height:1.5}
.code button{position:absolute;top:6px;right:6px;font:inherit;font-size:.72rem;background:var(--panel);color:var(--muted);border:1px solid var(--line);border-radius:4px;padding:2px 8px;cursor:pointer}
```

**Tabela de referência e detalhes**
```html
<details><summary>Configuração usada (corpo do POST)</summary><div class="code"><pre id="v3json"></pre><button type="button" data-copy="v3json">Copiar</button></div></details>
```
```css
th{font-size:.75rem;color:var(--muted);font-weight:500;text-transform:uppercase;letter-spacing:.06em}
details{background:var(--panel);border:1px solid var(--line);border-radius:6px;padding:10px 14px}
```

**Estado compartilhado (padrão da referência)**
```js
if (window.claude && window.claude.use) {
  window.claude.use('db').then(function(d){
    if (!d) return; db = d;
    d.collection('steps').onSnapshot(function(snap){
      var next = {};
      snap.docs.forEach(function(doc){ var v = doc.data(); if (v && v.done) next[doc.id] = true; });
      state = next; render();
    });
  }).catch(function(){});
}
```

## Prompt

Crie um artefato HTML seguindo o template "Runbook" (referência: runbook de virada em produção) sobre <assunto>. Carregue o skill `artifact-capabilities` e declare `db`, para que os passos marcados fiquem compartilhados, com localStorage como alternativa. Use só IBM Plex Sans e IBM Plex Mono. O destaque é verde #0f6b4f sobre #f6f7f5, com âmbar para "Se der errado" e vermelho para gates, e dark mode pelas variáveis do bloco Visual. Largura de 62rem. Monte o cabeçalho fixo com h1, barra de progresso "n de N passos" e pílulas por fase. Em seguida venham o callout vermelho com a regra "escrita em produção só com aprovação explícita" e as fases A, B, C… Cada passo tem checkbox, tag (Verificado local / Decisão / Não verificado em prod), por quê, comando com botão Copiar e "Se der errado". Termine com a tabela de valores de referência e um `details` com o corpo ou JSON usado. Os passos ficam num array JS e o render é feito por JS. Nunca marque como verificado o que não foi testado.
