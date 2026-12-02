---
name: Plano técnico
description: Use para propor um plano de implementação em fases para o time, com fluxograma em SVG, especificação técnica, decisões numeradas e passos com dono e dependência.
referencia: plano técnico de uma fase
cor: "#0f7a78"
---

## Quando usar

- Plano de uma fase ou de uma issue grande (ex.: #123), lido pelo time antes e durante a implementação.
- Quando há um fluxo com decisões (losangos) que precisa ser visto como diagrama.
- Quando é preciso registrar decisões D1…Dn com data e o que mudou por causa delas.
- Não use para relatar um incidente (use **análise**) nem para executar passos com checkbox (use **runbook**).

## Estrutura

1. **Hero**: `kicker` (issue · tema · fase x de y), `h1` com o resultado da fase, `lede` com o resumo em 3–4 frases, pílula de status (ex.: "Proposto · aguardando aprovação · revisão de dd/mm") e links para os artefatos irmãos.
2. **Onde estamos**: parágrafo + `plate` com SVG do fluxo de passos (feito, em andamento, a fazer, mexe em prod), marcador "você está aqui" e `legend`.
3. **O caminho**: segundo `plate` com o fluxo de ponta a ponta (zonas tracejadas por ator, losangos de decisão) + `caption` explicando as cores.
4. **Especificação**: tabelas `tbl` comparando opções (ex.: serviço antigo × serviço novo × no cliente) + grade de regras `rules`.
5. **Detalhe por item**: cards `tpl` em duas colunas (meta à esquerda, `pre` com o payload à direita), gerados por JS a partir de dados.
6. **Mapas e tabelas auxiliares**: o que muda no que já existe, cenários, esquema.
7. **Plano de implementação**: lista `impl` de passos `st` numerados, com tags de repo, descrição e `who` (papel no time · dependência). Borda teal = construção; âmbar (`gate`) = validação ou escrita em prod.
8. **Decisões**: lista `dec` de cards `d` com borda âmbar à esquerda, "Dn · pergunta" e a decisão em negrito com data.
9. **Fontes**: lista com caminhos e links.

## Visual

- Fontes: **Archivo** 500/700/800 em títulos (`h1` 800, `clamp(2rem, 5vw, 3rem)`); **IBM Plex Sans** 400/500/600 no texto; **IBM Plex Mono** 400/500 em código e no `pre`.
- Largura: `.wrap { max-width: 1040px }`, `display: grid; gap: 56px` entre seções, `padding-block: 40px 72px`; cada `section` com `gap: 18px`.
- Corpo 16px / 1.6. Os plates rolam para o lado no celular (`svg { min-width: 860px }`).
- Raio 12px nos plates e cards `tpl`, 10px em tabelas, 8px em passos e decisões.
- Paleta: neutros de aço; teal = fluxo; âmbar = gate ou decisão; verde = o que o cliente vê.

```css
:root {
  --bg: #f3f5f7; --surface: #ffffff; --ink: #18202a; --muted: #566272; --line: #d5dbe2;
  --steel: #7b8794; --steel-soft: #e6eaef; --flow: #0f7a78; --flow-soft: #dcefee;
  --stop: #b45c00; --stop-soft: #fbead6; --ok: #2f7d32; --ok-soft: #e1f0e1;
  --font-display: "Archivo", "Helvetica Neue", Arial, sans-serif;
  --font-body: "IBM Plex Sans", "Segoe UI", system-ui, sans-serif;
  --font-mono: "IBM Plex Mono", ui-monospace, Menlo, monospace;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #11161c; --surface: #18202a; --ink: #e6ebf0; --muted: #9aa6b4; --line: #2b3542;
    --steel: #8a97a6; --steel-soft: #222c38; --flow: #4cc2bd; --flow-soft: #15302f;
    --stop: #f0a347; --stop-soft: #3a2a17; --ok: #7cc97f; --ok-soft: #1c2f1d; color-scheme: dark;
  }
}
:root[data-theme="dark"] { /* mesmos valores do bloco escuro acima */ }
```

## Componentes

**Hero com status e links**
```html
<header class="hero">
  <span class="kicker">#123 · cupons por loja · fase 1 de 2</span>
  <h1>Fase 1: cupons no checkout atual, prontos para o novo</h1>
  <p class="lede">…</p>
  <span class="status">Proposto · aguardando aprovação · revisão de 30/11/2026</span>
  <div class="links"><a href="…">Plano geral da #123</a><a href="…">Fase 2 da #123</a></div>
</header>
```
```css
.status { display: inline-flex; width: fit-content; background: var(--stop-soft); color: var(--stop); font-size: 0.85rem; font-weight: 600; padding: 4px 12px; border-radius: 999px; }
```

**Plate de fluxograma (SVG com classes por papel)**
```html
<div class="plate" role="img" aria-label="…">
  <svg viewBox="0 0 1080 560" xmlns="http://www.w3.org/2000/svg">
    <rect x="22" y="40" width="184" height="66" rx="10" class="s-ok" stroke-width="1.6"/>
    <text x="114.0" y="68" class="tok" text-anchor="middle">1 · ADR dos cupons</text>
    <text x="114.0" y="89" class="t2" text-anchor="middle">feito · PR #124 (draft)</text>
    <path d="M542 328 L652 370 L542 412 L432 370 Z" class="s-dia" stroke-width="1.6"/>
  </svg>
</div>
```
```css
.plate { background: var(--surface); border: 1px solid var(--line); border-radius: 12px; padding: 18px; overflow-x: auto; }
.plate svg { display: block; width: 100%; height: auto; min-width: 860px; }
.s-flow { fill: var(--flow-soft); stroke: var(--flow); }
.s-stop { fill: var(--stop-soft); stroke: var(--stop); }
.s-ok { fill: var(--ok-soft); stroke: var(--ok); }
.s-dia { fill: var(--surface); stroke: var(--flow); }
.s-next { fill: none; stroke: var(--steel); stroke-dasharray: 5 4; }
.a { stroke: var(--steel); fill: none; stroke-width: 1.8; }
.t1 { fill: var(--ink); font-family: var(--font-display); font-weight: 700; font-size: 15px; }
.zone { fill: none; stroke: var(--line); stroke-dasharray: 6 5; }
```

**Legenda**
```html
<div class="legend"><span><i style="background:var(--ok-soft);border-color:var(--ok)"></i>feito</span><span><i style="background:var(--stop-soft);border-color:var(--stop)"></i>mexe em prod</span></div>
```

**Regras em cards com borda superior**
```html
<div class="rules"><div class="rule"><h3><span class="ph">__X__</span> placeholder</h3><p>Valor da instância, trocado a cada start.</p></div></div>
```
```css
.rules { display: grid; grid-template-columns: repeat(auto-fit, minmax(230px, 1fr)); gap: 12px; }
.rule { background: var(--surface); border: 1px solid var(--line); border-top: 3px solid var(--flow); border-radius: 0 0 10px 10px; padding: 14px 16px; display: grid; gap: 6px; align-content: start; }
```

**Passo de implementação**
```html
<div class="st gate"><span class="n">9</span><div class="b"><div class="h"><b>Ligar os cupons em prod</b><span class="tag stop">prod</span><span class="tag stop">go por loja</span></div><p>Loja a loja, pelo mapa acima.</p><span class="who">backend sênior · só com aprovação de cada loja</span></div></div>
```
```css
.st { display: grid; grid-template-columns: 2.4em minmax(0,1fr); gap: 10px; background: var(--surface); border: 1px solid var(--line); border-left: 4px solid var(--flow); border-radius: 8px; padding: 12px 14px; }
.st.gate { border-left-color: var(--stop); }
.st .n { font-family: var(--font-display); font-weight: 800; font-size: 1.3rem; color: var(--muted); line-height: 1.2; }
.st .who { font-family: var(--font-mono); font-size: 0.75rem; color: var(--muted); }
```

**Decisão numerada**
```html
<div class="d"><b class="q">D1 · Onde fica a regra de desconto máximo?</b><p><b>Decidido em 30/11: no serviço de preços, como hoje.</b> A regra por categoria fica para a #125.</p></div>
```
```css
.d { background: var(--surface); border: 1px solid var(--line); border-left: 4px solid var(--stop); border-radius: 8px; padding: 12px 16px; display: grid; gap: 6px; }
```

**Card de especificação com payload**
```css
.tpl { background: var(--surface); border: 1px solid var(--line); border-radius: 12px; display: grid; grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr); }
.tpl .meta { padding: 18px; display: grid; gap: 10px; align-content: start; border-right: 1px solid var(--line); }
.tpl pre { margin: 0; padding: 16px; font-family: var(--font-mono); font-size: 12.5px; line-height: 1.5; overflow-x: auto; background: var(--bg); border-radius: 0 12px 12px 0; }
```

## Prompt

Crie um artefato HTML seguindo o template "Plano técnico" (referência: plano técnico de uma fase) sobre <assunto>. Use Archivo nos títulos, IBM Plex Sans no texto e IBM Plex Mono no código, em uma coluna de 1040px com 56px entre seções. Use neutros de aço, teal #0f7a78 para o fluxo, âmbar #b45c00 para gates e decisões e verde #2f7d32 para o que o cliente vê. Inclua dark mode pelas variáveis do bloco Visual. A página deve ter: hero com kicker, h1, lede, pílula de status e links para artefatos relacionados; um plate SVG "Onde estamos", com os passos e o marcador "você está aqui"; um plate do caminho de ponta a ponta com losangos de decisão; tabelas de especificação; passos de implementação numerados com tags, papel no time e dependência, com borda âmbar nos que validam ou mexem em prod; decisões D1…Dn com data; e as fontes. Escreva como plano proposto que ainda espera aprovação.
