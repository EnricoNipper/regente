---
name: Tracker
description: Use para acompanhar muitos itens agrupados (revisão, sub-issues, checklist de entrega) com veredito por item, filtros, prints hoje × planejado e marcação compartilhada de quem validou e quando.
referencia: revisão com itens agrupados por sub-issue
cor: "#2d5bd7"
---

## Quando usar

- Revisão com dezenas de itens agrupados em sub-issues, onde cada item tem veredito (presente, parcial, a decidir, validar, resolvido).
- Quando vários colegas vão abrir a mesma página e marcar itens como validados (capacidades `db` + `user`).
- Quando cada item precisa de comparação visual (print de hoje × planejado) com lightbox.
- Não use para passo a passo sequencial de operação (use **runbook**) nem para grafo de dependências (use **mapa**).

## Estrutura

1. **Cabeçalho** `top`: `h1`, `lede` longa explicando de onde vêm os itens e como marcar, chips `ver` com a base da varredura (ambiente, commits, datas) e `tally` com a contagem por veredito.
2. **Como ler** (`rules`, fundo âmbar suave): a legenda dos vereditos e os avisos sobre os prints.
3. **Ordem** (`order`): duas colunas, com as travas fora do time e a sequência numerada.
4. **Toolbar**: filtros em pílula (Tudo, Pendentes, um por veredito) e o status da conexão com o registro compartilhado.
5. **Layout de duas colunas**: `nav.rail` fixa de 250px com barra de progresso geral e um link por grupo (n/total); `main` com um `section.group` por grupo.
6. **Grupo**: título, `dep` (depende de…), `desc`, `disc` (ganho e o que muda, quando já passou pela descoberta de produto), `extra` opcional (tabela) e os cards `item`.
7. **Item**: checkbox, id em mono, título, chips de veredito e severidade, "quem marcou e quando", três colunas (revisão × issue × hoje), nota de código e grade de prints `shots`.
8. **Lightbox** `dialog` para ampliar os prints.
9. Os dados ficam em arrays JS (`GROUPS`, `ISSUE`) e o render é feito por JS. O estado das marcações fica no `db` compartilhado.

## Visual

- Fontes: **Space Grotesk** 500/600 em `h1`/`h2` e nos números do tally; **IBM Plex Sans** 400/500/600 no texto (base de 15px / 1.5); **IBM Plex Mono** nos ids, versões e código. Os `h3` são rótulos em maiúsculas de 0.78rem com letter-spacing de 0.08em.
- Largura: `.wrap { max-width: 1180px }`, `padding-block: 28px 64px`; layout `grid-template-columns: 250px minmax(0, 1fr); gap: 28px`, que vira uma coluna abaixo de 820px (o rail passa a ser uma grade de links).
- Cards de item com raio 10px e padding 14px 16px; grupos com `gap: 12px`; `main` com `gap: 34px`.

```css
:root {
  --bg: #f6f7f9; --surface: #ffffff; --fg: #1a1f2b; --muted: #5c6577; --line: #dde1e8;
  --accent: #2d5bd7; --accent-soft: #e6ecfb;
  --ok: #0f7a5c; --ok-soft: #e1f4ec;
  --warn: #a55a00; --warn-soft: #fdf0dc;
  --crit: #b4232f; --crit-soft: #fbe7e9;
  --code-bg: #f0f2f6; --shade: rgba(10, 14, 22, 0.82);
  --font-display: "Space Grotesk", "Segoe UI", system-ui, sans-serif;
  --font-body: "IBM Plex Sans", "Segoe UI", system-ui, sans-serif;
  --font-mono: "IBM Plex Mono", ui-monospace, "SFMono-Regular", Menlo, monospace;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #12151c; --surface: #1a1e27; --fg: #e6e9ef; --muted: #9aa3b5; --line: #2c3240;
    --accent: #7c9cf5; --accent-soft: #232c45; --ok: #4fcfa2; --ok-soft: #17332a;
    --warn: #f0b060; --warn-soft: #3a2b16; --crit: #f2848c; --crit-soft: #3d1c21; --code-bg: #11141a;
    --shade: rgba(0, 0, 0, 0.86);
    color-scheme: dark;
  }
}
:root[data-theme="dark"] { /* mesmos valores do bloco escuro acima */ }
```

## Componentes

**Base da varredura e contagem por veredito**
```html
<div class="versions"><div class="ver"><span>Ambiente</span><b>staging · loja demo</b></div><div class="ver"><span>backend main</span><b>716410f2</b></div></div>
<div class="tally" id="tally"></div>
```
```css
.ver { background: var(--surface); border: 1px solid var(--line); border-radius: 8px; padding: 6px 10px; display: grid; gap: 1px; min-width: 0; }
.ver span { font-size: 0.72rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
.ver b { font-family: var(--font-mono); font-weight: 500; font-variant-numeric: tabular-nums; }
.tally .t { display: flex; gap: 8px; align-items: baseline; background: var(--surface); border: 1px solid var(--line); border-radius: 8px; padding: 6px 12px; }
.tally .t b { font-family: var(--font-display); font-size: 1.3rem; font-variant-numeric: tabular-nums; }
.tally .t.presente b { color: var(--crit); }
.tally .t.resolvido b { color: var(--ok); }
```

**Filtros em pílula**
```html
<div class="filters" role="group" aria-label="Filtro"><button type="button" data-f="all" aria-pressed="true">Tudo</button><button type="button" data-f="open" aria-pressed="false">Pendentes</button></div>
```
```css
.filters button { font: inherit; font-size: 0.86rem; border: 1px solid var(--line); background: var(--surface); color: var(--fg); border-radius: 999px; padding: 5px 12px; cursor: pointer; }
.filters button[aria-pressed="true"] { background: var(--accent); border-color: var(--accent); color: var(--surface); }
```

**Rail fixo com progresso**
```html
<nav class="rail" id="rail" aria-label="Sub-issues"><div class="overall"><span class="who" id="overall-label">0 de 0</span><div class="bar"><i id="overall-bar"></i></div></div></nav>
```
```css
nav.rail { position: sticky; top: calc(env(safe-area-inset-top, 0px) + 16px); display: grid; gap: 4px; }
nav.rail a { display: grid; grid-template-columns: 1fr auto; gap: 6px; align-items: center; text-decoration: none; color: var(--fg); padding: 7px 10px; border-radius: 8px; font-size: 0.9rem; }
nav.rail a.complete .n { color: var(--ok); }
.bar { height: 6px; background: var(--line); border-radius: 999px; overflow: hidden; }
.bar i { display: block; height: 100%; background: var(--ok); width: 0; transition: width .3s; }
```

**Card de item com checkbox e chips de veredito**
```css
.item { background: var(--surface); border: 1px solid var(--line); border-radius: 10px; padding: 14px 16px; display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 6px 12px; min-width: 0; }
.item.done { background: var(--bg); }
.item input[type=checkbox] { width: 20px; height: 20px; margin: 3px 0 0; accent-color: var(--ok); cursor: pointer; }
.chip { font-size: 0.72rem; font-weight: 600; text-transform: uppercase; letter-spacing: 0.06em; padding: 2px 8px; border-radius: 999px; }
.chip.presente { background: var(--crit-soft); color: var(--crit); }
.chip.parcial { background: var(--warn-soft); color: var(--warn); }
.chip.decidir { background: var(--accent-soft); color: var(--accent); }
.chip.resolvido { background: var(--ok-soft); color: var(--ok); }
.chip.validar { background: var(--code-bg); color: var(--fg); border: 1px dashed var(--muted); }
```

**Três colunas: revisão × issue × hoje**
```css
.cols.three { grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); align-items: stretch; }
.cols.three .col { border-radius: 8px; padding: 10px 12px; gap: 6px; }
.col.rev { background: var(--crit-soft); } .col.rev h3 { color: var(--crit); }
.col.iss { background: var(--accent-soft); } .col.iss h3 { color: var(--accent); }
.col.now { border: 1px solid var(--line); }
```

**Bloco de dependência e ganho da descoberta de produto**
```html
<div class="dep"><b>Depende de:</b> backend <a href="…">#124</a> (endereços salvos por cliente).</div>
```
```css
.dep { font-size: 0.86rem; background: var(--accent-soft); border-radius: 8px; padding: 8px 12px; }
.disc { display: grid; gap: 10px; background: var(--ok-soft); border-radius: 10px; padding: 12px 16px; min-width: 0; }
.disc.pending { background: var(--code-bg); }
```

**Prints com lightbox**
```html
<dialog id="lightbox" aria-label="Print ampliado"><div class="lb"><div class="lb-bar"><span id="lb-cap"></span><button type="button" id="lb-close">Fechar</button></div><img id="lb-img" alt=""></div></dialog>
```
```css
.shots { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 10px; }
figure button { padding: 0; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: var(--code-bg); cursor: zoom-in; display: block; width: 100%; }
figure img { display: block; width: 100%; height: 132px; object-fit: cover; object-position: top left; }
figcaption b.hoje { color: var(--crit); } figcaption b.plan { color: var(--ok); }
dialog::backdrop { background: var(--shade); }
```

## Prompt

Crie um artefato HTML seguindo o template "Tracker" (referência: revisão com itens agrupados por sub-issue) sobre <assunto>. Carregue o skill `artifact-capabilities` e declare `db` e `user`, para que a marcação de cada item fique compartilhada com nome e data, com localStorage como alternativa quando o `db` não estiver disponível. Use Space Grotesk nos títulos e números, IBM Plex Sans no texto e IBM Plex Mono em ids e versões. O destaque é azul #2d5bd7 sobre #f6f7f9, com vereditos crit/warn/accent/ok/validar e dark mode pelas variáveis do bloco Visual. Largura de 1180px, com rail fixo de 250px (progresso geral e n/total por grupo) e a coluna principal. O cabeçalho traz lede, chips com a base da varredura e a contagem por veredito. Depois vêm a caixa "Como ler", a ordem das entregas, os filtros em pílula e um grupo por sub-issue: depende de, descrição e cards de item com checkbox, chips, três colunas (problema relatado × o que a issue pede × hoje) e prints hoje × planejado com lightbox. Os dados ficam em arrays JS e o render é feito por JS.
