---
name: Mapa de dependências
description: Use para mostrar dezenas de itens de um tracker como grafo interativo em raias, com estado de cada item, o que trava e o que destrava, caminhos críticos e releases.
referencia: mapa de dependências de um tracker grande
cor: "#0b7a6c"
---

## Quando usar

- Tracker grande (30–60 itens) com relações "blocked by" entre itens, vários planos e repositórios.
- Quando a pergunta é "o que falta, o que trava o quê e por onde começo".
- Ordem de desenvolvimento em ondas, com decisões que bloqueiam etapas.
- Não use para lista de itens sem dependência (use **tracker**) nem para um plano de uma fase (use **plano**).

## Estrutura

1. **Cabeçalho**: eyebrow em mono (org · tracker · data do estado), `h1` em Archivo estreita, `dek` dizendo quantos itens há, o que o clique faz e como as inferências são marcadas.
2. **Tiles**: 4 botões de resumo (Feitos n/total, PR aberto, Livres para começar, Bloqueados) que, clicados, destacam o conjunto no grafo.
3. **Callout**: a frase mais importante do momento (o que está pronto e o mais urgente).
4. **Releases e próximos passos**: faixa numerada em 4 colunas; cada etapa é clicável, as já no ar levam "✓ no ar" e as sem volta (`door`) ficam em âmbar.
5. **Toolbar**: botões de caminho crítico em pílula, "Limpar seleção" e o toggle "Esconder concluídos" (guardado em localStorage).
6. **Legenda** dos estados.
7. **Layout**: grafo SVG em raias (uma raia por plano, colunas pela quantidade de etapas de dependência anteriores) + painel fixo de 360px com o detalhe do item: número, estado, issue, tipo, PRs, chips "Trava ele" e "Ele destrava", notas marcadas pela fonte.
8. **De onde vem cada informação**: cards com etiqueta de fonte (tracker, github, runbook, handoff, claude = inferência).
9. Dados em arrays JS (`RAW`, `NOTES`, `PATHS`, `RELEASE`); o estado de cada item é calculado (feito, descartado, PR aberto, bloqueado, esperando prazo, livre).

## Visual

- Fontes: **Archivo** com eixo de largura (`wdth 75..100`, peso 500..800), usada estreita (`font-stretch: 82%` no h1, `85%` nos h2, tiles e raias); **IBM Plex Sans** 400/500/600 no texto (base de 14px / 1.5); **IBM Plex Mono** 500/600 no eyebrow, nos números dos nós, nos cabeçalhos de coluna e nas etiquetas de fonte.
- Largura: `.wrap { max-width: 1440px }`, `gap: 22px`; layout `grid-template-columns: minmax(0, 1fr) 360px; gap: 18px`, que vira uma coluna abaixo de 960px (o painel deixa de ser fixo).
- Raio 8px nos tiles e no callout, 10px no grafo e no painel, 6px nos nós e nas etapas de release.
- Estados: feito (cinza), PR aberto (âmbar), livre (azul), esperando prazo (roxo tracejado), bloqueado (borda cinza sobre branco).

```css
:root {
  --bg: #f3f5f3; --surface: #ffffff; --ink: #18211e; --muted: #5a6762; --line: #d3dad6; --band: #e9edea;
  --edge: #b3bdb8; --accent: #0b7a6c; --accent-bg: #dff1ed;
  --done: #7d8a84; --done-bg: #eef1ef;
  --review: #a35f00; --review-bg: #fff1d9;
  --ready: #1c64a6; --ready-bg: #e3eefa;
  --gated: #6d4fa0; --gated-bg: #efe9f8;
  --blocked: #7a8580; --blocked-bg: #ffffff;
  --f-display: "Archivo", "Arial Narrow", system-ui, sans-serif;
  --f-body: "IBM Plex Sans", system-ui, -apple-system, "Segoe UI", sans-serif;
  --f-mono: "IBM Plex Mono", ui-monospace, "SFMono-Regular", Menlo, monospace;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #111614; --surface: #19201d; --ink: #e4ebe7; --muted: #98a59f; --line: #2c3632; --band: #161c1a;
    --edge: #4a5651; --accent: #3fc6b2; --accent-bg: #143a34;
    --done: #6c7973; --done-bg: #1c2320;
    --review: #f2a948; --review-bg: #3a2b12;
    --ready: #74b5ee; --ready-bg: #142a3e;
    --gated: #b99ee6; --gated-bg: #2a2238;
    --blocked: #8b9893; --blocked-bg: #19201d;
    color-scheme: dark;
  }
}
:root[data-theme="dark"] { /* mesmos valores do bloco escuro acima */ }
```

## Componentes

**Título estreito e eyebrow**
```html
<header><div class="eyebrow">acme · tracker #123 · estado em 03/11/2026</div><h1>Mapa do Checkout v2</h1><p class="dek">Os <b>53 itens</b> do tracker…</p></header>
```
```css
.eyebrow { font-family: var(--f-mono); font-size: 11.5px; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
h1 { font-family: var(--f-display); font-stretch: 82%; font-weight: 750; font-size: clamp(28px, 4vw, 40px); line-height: 1.05; margin: 0; text-wrap: balance; }
```

**Tile de resumo clicável**
```css
.tiles { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; }
.tile { all: unset; box-sizing: border-box; cursor: pointer; background: var(--surface); border: 1px solid var(--line); border-radius: 8px; padding: 12px 14px; display: grid; gap: 2px; min-width: 0; }
.tile.on { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); }
.tile .v { font-family: var(--f-display); font-stretch: 85%; font-weight: 700; font-size: 28px; line-height: 1.1; font-variant-numeric: tabular-nums; }
.tile .s { font-size: 12px; color: var(--muted); font-family: var(--f-mono); }
```

**Ponto de estado**
```css
.dot { width: 9px; height: 9px; border-radius: 50%; display: inline-block; flex: none; border: 1.5px solid; }
.dot.review { background: var(--review-bg); border-color: var(--review); }
.dot.ready { background: var(--ready-bg); border-color: var(--ready); }
.dot.gated { background: var(--gated-bg); border-color: var(--gated); border-style: dashed; }
```

**Faixa de releases numerada**
```css
.release ol { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 6px; counter-reset: r; }
.release li { counter-increment: r; }
.release .rt::before { content: counter(r); font-family: var(--f-mono); font-size: 11px; color: var(--muted); }
.release .door .rt { color: var(--review); }
.release .ok .rt::after { content: "✓ no ar"; margin-left: auto; font-family: var(--f-mono); font-size: 10.5px; font-weight: 500; }
```

**Botões de caminho crítico**
```html
<div class="toolbar"><span class="lbl">Caminhos críticos:</span><button class="btn" data-path="pagamento" id="path-pagamento">Pagamento</button><button class="btn" id="clear">Limpar seleção</button><label class="toggle"><input type="checkbox" id="hide-done"> Esconder concluídos</label></div>
```
```css
.btn { all: unset; box-sizing: border-box; cursor: pointer; font-size: 13px; font-weight: 500; padding: 6px 12px; border-radius: 999px; border: 1px solid var(--line); background: var(--surface); }
.btn.on { background: var(--accent); border-color: var(--accent); color: var(--surface); }
```

**Nós e arestas do grafo (SVG gerado por JS)**
```css
.lane-band { fill: var(--band); }
.lane-name { font-family: var(--f-display); font-stretch: 85%; font-weight: 700; font-size: 14px; }
.edge { fill: none; stroke: var(--edge); stroke-width: 1.3; transition: opacity .15s; }
.edge.hl-up { stroke: var(--accent); stroke-width: 2.2; stroke-dasharray: none; opacity: 1; }
.edge.hl-down { stroke: var(--accent); stroke-width: 2.2; stroke-dasharray: 6 4; opacity: 1; }
.node .num { font-family: var(--f-mono); font-weight: 600; font-size: 14px; }
.st-review rect.box { fill: var(--review-bg); stroke: var(--review); stroke-width: 1.8; }
.st-gated rect.box { fill: var(--gated-bg); stroke: var(--gated); stroke-dasharray: 4 3; stroke-width: 1.6; }
.st-dropped .lab { text-decoration: line-through; }
.focus .node:not(.hl) { opacity: .25; }
```

**Painel de detalhe fixo e etiquetas de fonte**
```css
.panel { position: sticky; top: calc(env(safe-area-inset-top, 0px) + 12px); background: var(--surface); border: 1px solid var(--line); border-radius: 10px; padding: 16px; display: grid; gap: 12px; min-width: 0; }
.pill { font-size: 11.5px; font-weight: 600; padding: 2px 9px; border-radius: 999px; border: 1.5px solid; }
.chip { all: unset; box-sizing: border-box; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; padding: 3px 9px; border-radius: 6px; border: 1px solid var(--line); background: var(--bg); }
.src { justify-self: start; font-family: var(--f-mono); font-size: 10px; letter-spacing: .04em; text-transform: uppercase; padding: 1px 6px; border-radius: 4px; border: 1px solid var(--line); color: var(--muted); }
.src.claude { border-color: var(--gated); color: var(--gated); }
.src.github { border-color: var(--ready); color: var(--ready); }
```

## Prompt

Crie um artefato HTML seguindo o template "Mapa de dependências" (referência: mapa de dependências de um tracker grande) sobre <assunto>. Use Archivo estreita (font-stretch de 82–85%) nos títulos e números, IBM Plex Sans no texto e IBM Plex Mono no eyebrow, nos números dos nós e nas etiquetas. O destaque é verde-azulado #0b7a6c sobre #f3f5f3. Os estados são: feito (cinza), PR aberto (âmbar), livre (azul), esperando prazo (roxo tracejado) e bloqueado. Inclua dark mode pelas variáveis do bloco Visual. Largura de 1440px. A página traz: cabeçalho, 4 tiles clicáveis, callout com o mais urgente, faixa de releases numerada, botões de caminho crítico com o toggle "Esconder concluídos" e a legenda. No centro fica o grafo SVG em raias por plano, com colunas pela profundidade da dependência, gerado por JS a partir de um array de itens com `blockedBy`. Ao lado fica o painel fixo de 360px com o detalhe do item selecionado (trava ele / ele destrava). Ao selecionar, destaque as arestas para cima (linha contínua) e para baixo (tracejada). No fim, a seção "De onde vem cada informação". Marque toda dedução sua como "inferência do Claude".
