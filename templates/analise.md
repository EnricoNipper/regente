---
name: Análise
description: Use para explicar um incidente, defeito ou levantamento técnico com números-chave, linha do tempo, causa raiz com diagrama e a correção proposta, terminando no que precisa ser decidido.
referencia: análise de incidente em produção
cor: "#1f6feb"
---

## Quando usar

- Investigação de incidente em produção (o que aconteceu, por quê, quanto custou).
- Diagnóstico de defeito antes da aprovação técnica: dois ou três defeitos, cada um com sua correção.
- Levantamento técnico curto (query lenta, comportamento inesperado) que precisa terminar em perguntas para decidir.
- Não use para roteiro de execução (use **runbook**) nem para plano em fases (use **plano**).

## Estrutura

1. **Cabeçalho**: eyebrow em mono (área · tipo · ambiente), `h1` com o problema em linguagem direta, parágrafo com o resumo e `meta` com pílula de status ("aguardando aprovação"), versão e data do levantamento.
2. **Números-chave**: `stats` com 3 cards; os ruins em vermelho.
3. **Resumo**: um card `bug` por defeito, com número, título, o que acontece, efeito (vermelho) e correção (verde).
4. **O que aconteceu**: tabela de linha do tempo (Hora | Evento).
5. **Defeito N**: um bloco por defeito, com a classe e o método no código, por que acontece, um diagrama SVG quando ajuda e uma tabela de custo.
6. **A correção**: tabela # | Mudança | Onde | Teste, com tag `pequena`/`gate`, e complementos em lista.
7. **Achados no caminho**: o que está fora do escopo mas é da mesma família.
8. **Para decidir**: caixa `questions` com perguntas numeradas.
9. **Rodapé**: como foi levantado (só leitura?) e quais contornos foram aplicados com aprovação.

## Visual

- Fontes: **Space Grotesk** 500/600 em títulos e números; **IBM Plex Sans** 400/500/600 no texto; **IBM Plex Mono** 400/500 no eyebrow, nos cabeçalhos de tabela, nos horários e no código.
- Largura: `main { max-width: 780px }`, `gap: 40px` entre seções; body com `padding-block: 40px 64px` e 16px nas laterais.
- Corpo 16px / 1.6; `h1 2rem`, `h2 1.35rem`, `h3 1rem`; parágrafos com `max-width: 65ch`.
- Cards com borda 1px e raio 10px, padding 14px 16px; grades de 3 colunas (stats) e 2 colunas (bugs), que viram 1 coluna no celular.

```css
:root {
  --bg: #f6f7f9; --surface: #ffffff; --fg: #17202b; --muted: #5b6676; --line: #dde2ea;
  --accent: #1f6feb; --accent-soft: #e5efff;
  --ok: #1a7f4b; --ok-soft: #e3f4ea;
  --bad: #b3261e; --bad-soft: #fbe7e5;
  --warn: #8a5a00; --warn-soft: #fbf0d9;
  --display: "Space Grotesk", "Segoe UI", system-ui, sans-serif;
  --body: "IBM Plex Sans", "Segoe UI", system-ui, sans-serif;
  --mono: "IBM Plex Mono", ui-monospace, "SFMono-Regular", Menlo, monospace;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #0f141b; --surface: #161d27; --fg: #e6ebf2; --muted: #98a3b3; --line: #2a3442;
    --accent: #6ea8ff; --accent-soft: #1a2a44; --ok: #5fd197; --ok-soft: #14301f;
    --bad: #ff8a80; --bad-soft: #3a1a18; --warn: #f2c063; --warn-soft: #33270f; color-scheme: dark;
  }
}
:root[data-theme="dark"] { /* mesmos valores do bloco escuro acima */ }
```

## Componentes

**Eyebrow e meta com pílula de gate**
```html
<span class="eyebrow">Backend · checkout · produção</span>
<div class="meta"><span class="pill gate">aguardando aprovação</span><span>api <code>v2.4.1</code></span><span>levantado em 16/11/2026</span></div>
```
```css
.eyebrow { font-family: var(--mono); font-size: 0.75rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--muted); }
.pill { display: inline-flex; align-items: center; gap: 6px; font-family: var(--mono); font-size: 0.78rem; padding: 2px 10px; border-radius: 999px; border: 1px solid var(--line); background: var(--surface); }
.pill.gate::before { content: ""; width: 8px; height: 8px; border-radius: 50%; background: var(--warn); }
```

**Números-chave**
```html
<div class="stats"><div class="stat bad"><b>0 de 156</b><span>pedidos reprocessados pelo job de retry do lote 155</span></div><div class="stat"><b>216</b><span>workers antigos ainda ativos</span></div></div>
```
```css
.stats { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
.stat { background: var(--surface); border: 1px solid var(--line); border-radius: 10px; padding: 14px 16px; display: flex; flex-direction: column; gap: 4px; min-width: 0; }
.stat b { font-family: var(--display); font-size: 1.6rem; font-variant-numeric: tabular-nums; }
.stat.bad b { color: var(--bad); }
```

**Card de defeito**
```html
<div class="bug"><span class="n">1 · RETRY</span><h3>Fila duplicada</h3><p>O retry cola o prefixo num nome de fila que já vem completo.</p><p class="ef">O worker não acha a mensagem.</p><p class="fx">Usar o nome gravado. PR pequeno.</p></div>
```
```css
.bug { background: var(--surface); border: 1px solid var(--line); border-radius: 10px; padding: 14px 16px; display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.bug .n { font-family: var(--mono); font-size: 0.75rem; color: var(--muted); letter-spacing: 0.06em; }
.bug .fx { color: var(--ok); }
.bug .ef { color: var(--bad); }
```

**Tabela de linha do tempo**
```html
<div class="tbl"><table><thead><tr><th>Hora</th><th>Evento</th></tr></thead><tbody><tr><td class="t">14:40:44</td><td>Retry do lote 155: 156 mensagens publicadas…</td></tr></tbody></table></div>
```
```css
.tbl { overflow-x: auto; border: 1px solid var(--line); border-radius: 10px; background: var(--surface); }
th { font-family: var(--mono); font-weight: 500; font-size: 0.75rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--muted); }
td { font-variant-numeric: tabular-nums; }
td.t { font-family: var(--mono); font-size: 0.85rem; white-space: nowrap; color: var(--muted); }
.tag.ok { background: var(--ok-soft); color: var(--ok); }
.tag.wait { background: var(--warn-soft); color: var(--warn); }
```

**Diagrama SVG em mono**
```html
<div class="diagram" role="img" aria-label="Um pedido preso segura o worker de todos os lotes">
  <svg viewBox="0 0 720 220" xmlns="http://www.w3.org/2000/svg">
    <rect x="10" y="80" width="170" height="60" rx="8" style="fill:var(--accent-soft);stroke:var(--accent);stroke-width:1.5"/>
    <text x="95" y="104" text-anchor="middle" style="font-weight:500">Pedido #48213</text>
    <text x="540" y="72" class="bad">worker ocioso</text>
  </svg>
</div>
```
```css
.diagram { background: var(--surface); border: 1px solid var(--line); border-radius: 10px; padding: 16px; overflow-x: auto; }
.diagram svg { display: block; min-width: 600px; width: 100%; height: auto; }
.diagram text { font-family: var(--mono); font-size: 12px; fill: var(--fg); }
.diagram .bad { fill: var(--bad); } .diagram .ok { fill: var(--ok); }
```

**Para decidir**
```html
<div class="questions"><h2>Para decidir</h2><ol><li>A correção 1 (fila) pode sair já, num PR separado da drenagem por lote?</li></ol></div>
```
```css
.questions { background: var(--accent-soft); border-radius: 10px; padding: 18px 20px; display: flex; flex-direction: column; gap: 12px; }
```

## Prompt

Crie um artefato HTML seguindo o template "Análise" (referência: análise de incidente em produção) sobre <assunto>. Use Space Grotesk nos títulos e números, IBM Plex Sans no texto e IBM Plex Mono no eyebrow, nos cabeçalhos de tabela, nos horários e no código. A coluna única tem 780px e o destaque é azul #1f6feb sobre fundo #f6f7f9, com ok/bad/warn em versões suaves e dark mode pelas variáveis do bloco Visual. A ordem é: eyebrow, h1 com o problema dito de forma direta, resumo e meta com pílula de status; três números-chave; cards de defeito (o que acontece, efeito em vermelho, correção em verde); linha do tempo em tabela; um bloco por defeito com a classe e o método no código e um diagrama SVG quando ajudar; tabela de correção (mudança, onde, teste); achados fora do escopo; caixa "Para decidir"; e rodapé dizendo como o levantamento foi feito. Use só números verificados.
