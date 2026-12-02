---
name: Relatório de evidência
description: Use para provar que um PR ou uma entrega funciona de ponta a ponta, com screenshots recortadas de cada checagem, tabela de resultados e como rodar.
referencia: relatório de evidência de PR
cor: "#0B7285"
---

## Quando usar

- Evidência de PR: suíte E2E (ex.: Playwright) rodada contra o ambiente local, com uma screenshot por checagem.
- Relatório de QA que precisa mostrar "o que se vê na tela" região por região, com o resultado de cada comportamento.
- Prova de correção de bug (controle × correção, antes × depois).
- Não use para planos, análises ou runbooks: aqui o conteúdo é o resultado de uma execução já feita.

## Estrutura

1. **Cabeçalho**: eyebrow ("Relatório de execução · área · item · front"), `h1` com o que foi validado, `lead` de 1–2 frases (contra o quê, o que cobre), chips de status (passou/falhou/escopo/banco intocado) e navegação em pílulas para as seções.
2. **01 Resumo**: tabela `results` com Comportamento | Escopo | Resultado (status ok/bad/warn) + caixa `expect` com a leitura do resultado.
3. **02 Ambiente**: card com lista `kv` (Escopo, Backend com branch/commit/container, Front com imagem, Testes com repo/branch/commit, Dados/seed, Banco original).
4. **03 Telas**: um card por comportamento: título + id de teste em `code`, parágrafo `muted` explicando o caso, par de recortes (`pair` com `crop`) com `tag` vê/resultado, e `details` "Ver as telas inteiras" com a grade `full-grid`.
5. **04 Regressões, bug e robustez**: card de bug (repro, causa provável, recorte `crop gone` com borda vermelha) + `checklist` (✅ / ⚠️ não testado).
6. **05 Como rodar**: bloco `term` escuro com os comandos.
7. **Rodapé** `footer-note` com a data da geração.

## Visual

- Fontes (Google Fonts): **IBM Plex Sans Condensed** 600/700 em títulos e números de seção; **IBM Plex Sans** 400/500/600 no texto; **IBM Plex Mono** em código e terminal.
- Largura: coluna única `.page { max-width: 920px }`, `gap: 40px` entre seções; `padding-inline: 16px` no body.
- Corpo 16px / line-height 1.55; `h1 clamp(1.9rem, 4.5vw, 2.5rem)`, `h2 1.4rem`, `h3 1.05rem`.
- Cards com borda 1px, raio 10px, padding 18px 20px, `gap: 12px`; pílulas com raio 999px.
- Variáveis de cor (claro e escuro):

```css
:root {
  --bg: #F2F4F7; --surface: #FFFFFF; --surface-2: #E9EDF2;
  --ink: #17212B; --ink-2: #4A5866; --ink-3: #74818E; --line: #D5DCE4;
  --accent: #0B7285; --accent-soft: #DCEFF3;
  --ok: #2B6E45; --ok-soft: #DDF1E4;
  --warn: #9A5B00; --warn-soft: #FFF1D6;
  --bad: #A33A32; --bad-soft: #F8E0DD;
  --term-bg: #0D1418; --term-ink: #DCEEEA; --term-muted: #6C8B87; --term-accent: #6FD9C7;
  --shadow: 0 1px 2px rgba(23, 33, 43, .06);
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    color-scheme: dark;
    --bg: #0E1318; --surface: #161C23; --surface-2: #1E262F;
    --ink: #E7ECF1; --ink-2: #AEB9C4; --ink-3: #7F8B97; --line: #2A343F;
    --accent: #4FC3D0; --accent-soft: #123A41;
    --ok: #7BD39A; --ok-soft: #14301F;
    --warn: #F0B35A; --warn-soft: #3A2B10;
    --bad: #F08B82; --bad-soft: #3B1A17;
    --shadow: none;
  }
}
:root[data-theme="dark"] { /* mesmos valores do bloco escuro acima */ }
```

## Componentes

**Chips de status**
```html
<div class="chips"><span class="chip ok">43 de 44 testes passam, nas 3 execuções</span><span class="chip bad">1 bug de produto encontrado</span><span class="chip accent">só web (app mobile não validado)</span></div>
```
```css
.chip { display: inline-flex; align-items: center; gap: 6px; font-size: .78rem; font-weight: 500; padding: 4px 10px; border-radius: 999px; border: 1px solid var(--line); background: var(--surface); color: var(--ink-2); }
.chip::before { content: ""; width: 7px; height: 7px; border-radius: 50%; background: var(--ink-3); flex: none; }
.chip.ok { border-color: transparent; background: var(--ok-soft); color: var(--ok); }
.chip.ok::before { background: var(--ok); }
```

**Cabeçalho de seção numerada**
```html
<section class="step" id="resumo"><div class="step-head"><span class="step-num">01</span><div class="step-head-text"><h2>Resumo</h2><p>Cada comportamento do PR #123 e o resultado na web.</p></div></div>…</section>
```
```css
.step-num { font-family: "IBM Plex Sans Condensed", sans-serif; font-weight: 700; font-size: 1.6rem; color: var(--accent); line-height: 1; flex: none; min-width: 1.6ch; }
```

**Recorte de screenshot (janela sobre um print 1920×1080)**
```html
<figure><div class="crop" style="--x:284;--y:90;--w:620;--h:120"><img src="shots/orders-08-first-page-1-15-of-61.jpg" alt="1–15 de 61 na lista de pedidos" loading="lazy"></div><figcaption><span class="tag ok">vê</span>primeira página: 1–15 de 61</figcaption></figure>
```
```css
.crop { position: relative; overflow: hidden; aspect-ratio: var(--w) / var(--h); max-width: 100%; border: 1px solid var(--line); border-radius: 8px; background: var(--surface-2); }
.crop img { position: absolute; top: 0; left: 0; max-width: none; width: calc(1920 / var(--w) * 100%); transform: translate(calc(var(--x) / 1920 * -100%), calc(var(--y) / 1080 * -100%)); }
.crop.gone { border-color: var(--bad); box-shadow: 0 0 0 1px var(--bad); }
```

**Tabela de resultados com status**
```html
<tr><td>Sem seletor de tamanho de página</td><td>1 cenário</td><td><span class="status ok">passou</span></td></tr>
```
```css
table.results th { color: var(--ink-3); font-size: .72rem; font-weight: 600; letter-spacing: .03em; text-transform: uppercase; }
.status { display: inline-flex; align-items: center; gap: 6px; font-size: .8rem; font-weight: 600; padding: 3px 9px; border-radius: 999px; white-space: nowrap; }
.status.ok { background: var(--ok-soft); color: var(--ok); }
.status.bad { background: var(--bad-soft); color: var(--bad); }
```

**Lista chave-valor (ambiente)**
```html
<dl class="kv"><dt>Escopo</dt><dd>Somente o front <strong>web</strong>.</dd><dt>Banco original</dt><dd><code>acme_orders</code> não foi tocado.</dd></dl>
```
```css
.kv { display: grid; grid-template-columns: max-content minmax(0,1fr); gap: 8px 14px; font-size: .9rem; margin: 0; }
.kv dt { color: var(--ink-3); font-size: .78rem; font-weight: 600; letter-spacing: .03em; text-transform: uppercase; padding-top: .15em; }
```

**Telas inteiras recolhidas**
```html
<details><summary>Ver as telas inteiras</summary><div class="full-grid"><div><div class="shot"><img src="shots/…jpg" alt="…" loading="lazy"></div><div class="shot-cap"><strong>orders-08-last-page-61-of-61</strong> última página: 61–61 de 61</div></div></div></details>
```

**Checklist de robustez**
```html
<div class="check-item"><span class="mark">⚠️</span><div><div class="check-title">Não testado</div><div class="check-detail">App mobile (fora do escopo pedido).</div></div></div>
```

**Terminal**
```html
<div class="term"><div class="term-bar"><span class="term-label">playwright</span></div><pre><span class="tok-cmt"># specs</span>
npx playwright test tests/authentication.spec.ts tests/orders</pre></div>
```
```css
.term { position: relative; background: var(--term-bg); color: var(--term-ink); border-radius: 8px; overflow: hidden; }
.term-bar { display: flex; align-items: center; justify-content: space-between; padding: 7px 12px; background: rgba(255,255,255,.04); border-bottom: 1px solid rgba(255,255,255,.08); }
.term pre { margin: 0; padding: 13px 14px; font-size: .8rem; line-height: 1.55; overflow-x: auto; white-space: pre-wrap; word-break: break-all; }
```

## Prompt

Crie um artefato HTML seguindo o template "Relatório de evidência" (referência: relatório de evidência de PR) sobre <assunto>. Use IBM Plex Sans Condensed nos títulos e nos números de seção, IBM Plex Sans no texto e IBM Plex Mono no código. A cor de destaque é teal #0B7285, sobre fundo #F2F4F7. As cores ficam nas variáveis do bloco Visual, com dark mode por `prefers-color-scheme` e por `[data-theme]`. Use uma coluna única de 920px. Abra com eyebrow, h1, lead, chips de status e navegação em pílulas. Depois venham as seções numeradas 01 Resumo (tabela de resultados), 02 Ambiente (lista chave-valor com branches, commits e imagens), 03 Telas (um card por comportamento com par de recortes `.crop` e `details` com as telas inteiras), 04 Regressões e robustez (bugs com repro e causa, checklist do que não foi testado) e 05 Como rodar (bloco de terminal escuro). Todo resultado deve vir de uma execução real e ter uma screenshot. Não invente resultado.
