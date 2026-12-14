// Motores de layout do mosaico e da colmeia. Funções puras: recebem o tamanho do
// palco, os terminais na ordem (fixados primeiro) e o preset de áreas, e devolvem
// um retângulo por terminal. O daemon guarda só a ordem, os tamanhos e as fixações.
(function () {
  'use strict';

  const SPANS = { '1x1': [1, 1], '2x1': [2, 1], '1x2': [1, 2], '2x2': [2, 2], '3x2': [3, 2], cheio: [99, 2] };

  function bestColumns(items, w, h, maxC) {
    const area = items.reduce((s, t) => {
      const [a, b] = SPANS[t.size_mosaico] || [1, 1];
      return s + Math.min(a, 3) * b;
    }, 0);
    let best = 1, bestScore = Infinity;
    for (let c = 1; c <= maxC; c++) {
      const rows = Math.max(1, Math.ceil(area / c));
      const ratio = (w / c) / (h / rows);
      const empty = rows * c - area;
      const score = Math.abs(Math.log(ratio / 1.9)) + empty * 0.32 + (ratio < 0.7 ? 2 : 0);
      if (score < bestScore) { bestScore = score; best = c; }
    }
    return best;
  }

  // Encaixe first-fit numa grade de C colunas, depois cada célula cresce para os
  // vãos vizinhos, para não sobrar espaço.
  function pack(items, box, gap) {
    const out = {};
    if (!items.length) return { rects: out, height: box.h };
    const maxC = Math.max(1, Math.min(6, Math.floor((box.w + gap) / (300 + gap))));
    const C = Math.min(maxC, bestColumns(items, box.w, box.h, maxC));
    const grid = []; // grid[r][c] = id
    const place = {};
    const free = (r, c) => !(grid[r] && grid[r][c]);
    const mark = (r, c, w, hh, id) => {
      for (let y = r; y < r + hh; y++) {
        grid[y] = grid[y] || [];
        for (let x = c; x < c + w; x++) grid[y][x] = id;
      }
    };
    for (const t of items) {
      let [w, hh] = SPANS[t.size_mosaico] || [1, 1];
      w = Math.min(w, C);
      let done = false;
      for (let r = 0; !done && r < 400; r++) {
        for (let c = 0; c + w <= C; c++) {
          let ok = true;
          for (let y = r; ok && y < r + hh; y++) for (let x = c; ok && x < c + w; x++) if (!free(y, x)) ok = false;
          if (ok) { mark(r, c, w, hh, t.id); place[t.id] = { r, c, w, h: hh }; done = true; break; }
        }
      }
    }
    const R = grid.length;
    // cresce para a direita e para baixo enquanto houver vão
    for (let pass = 0; pass < 2; pass++) {
      for (const t of items) {
        const p = place[t.id];
        let grew = true;
        while (grew) {
          grew = false;
          if (p.c + p.w < C) {
            let ok = true;
            for (let y = p.r; y < p.r + p.h; y++) if (!free(y, p.c + p.w)) ok = false;
            if (ok) { mark(p.r, p.c + p.w, 1, p.h, t.id); p.w++; grew = true; }
          }
          if (p.r + p.h < R) {
            let ok = true;
            for (let x = p.c; x < p.c + p.w; x++) if (!free(p.r + p.h, x)) ok = false;
            if (ok) { mark(p.r + p.h, p.c, p.w, 1, t.id); p.h++; grew = true; }
          }
          if (p.c > 0) {
            let ok = true;
            for (let y = p.r; y < p.r + p.h; y++) if (!free(y, p.c - 1)) ok = false;
            if (ok) { p.c--; p.w++; mark(p.r, p.c, 1, p.h, t.id); grew = true; }
          }
        }
      }
    }
    // linhas baixas cabem melhor que rolar a tela (o terminal ainda mostra ~5 linhas)
    const minRow = 112;
    const rowH = Math.max(minRow, (box.h - gap * (R - 1)) / R);
    const colW = (box.w - gap * (C - 1)) / C;
    for (const t of items) {
      const p = place[t.id];
      out[t.id] = {
        x: box.x + p.c * (colW + gap),
        y: box.y + p.r * (rowH + gap),
        w: p.w * colW + (p.w - 1) * gap,
        h: p.h * rowH + (p.h - 1) * gap,
      };
    }
    return { rects: out, height: box.y + R * rowH + (R - 1) * gap, cols: C };
  }

  function mosaico(W, H, terms, preset) {
    const pad = 12, gap = 12;
    const rects = {};
    let box = { x: pad, y: pad, w: W - 2 * pad, h: H - 2 * pad };
    const a1 = terms.find(t => t.pinned === 1);
    const a2 = terms.find(t => t.pinned === 2);
    const a3 = terms.find(t => t.pinned === 3);
    const a4 = terms.find(t => t.pinned === 4);
    let rest = terms;
    const two = preset === 'dois-focos' || preset === 'dois-focos-topo';
    const four = preset === 'quatro-focos';
    if (preset !== 'so-mosaico' && (a1 || ((a2 || a3 || a4) && (two || four)))) {
      const focus = four ? [a1, a2, a3, a4].filter(Boolean) : two ? [a1, a2].filter(Boolean) : [a1].filter(Boolean);
      rest = terms.filter(t => !focus.includes(t));
      const share = rest.length ? (two || four ? 0.62 : 0.608) : 1; // 0.608 = 1.55fr / (1.55fr + 1fr)
      if (preset === 'foco-topo' || preset === 'dois-focos-topo') {
        const fh = rest.length ? Math.round(box.h * 0.58) : box.h;
        if (focus.length === 2) {
          const hw = (box.w - gap) / 2;
          rects[focus[0].id] = { x: box.x, y: box.y, w: hw, h: fh, pinned: true };
          rects[focus[1].id] = { x: box.x + hw + gap, y: box.y, w: hw, h: fh, pinned: true };
        } else rects[focus[0].id] = { x: box.x, y: box.y, w: box.w, h: fh, pinned: true };
        box = { x: box.x, y: box.y + fh + gap, w: box.w, h: box.h - fh - gap };
      } else {
        const fw = Math.round(box.w * share);
        if (focus.length > 2) {
          // 3 ou 4 focos: grade 2x2 à esquerda
          const hw = (fw - gap) / 2, hh = (box.h - gap) / 2;
          focus.forEach((t, i) => {
            rects[t.id] = { x: box.x + (i % 2) * (hw + gap), y: box.y + Math.floor(i / 2) * (hh + gap), w: hw, h: hh, pinned: true };
          });
        } else if (focus.length === 2) {
          const hh = (box.h - gap) / 2;
          rects[focus[0].id] = { x: box.x, y: box.y, w: fw, h: hh, pinned: true };
          rects[focus[1].id] = { x: box.x, y: box.y + hh + gap, w: fw, h: hh, pinned: true };
        } else {
          rects[focus[0].id] = { x: box.x, y: box.y, w: fw, h: box.h, pinned: true };
        }
        box = { x: box.x + fw + gap, y: box.y, w: box.w - fw - gap, h: box.h };
      }
    }
    // Idle panels shrink to a 48px row (two per line) at the bottom of the side column.
    // Skipped when nothing else would be on screen, so the view is never an empty stage.
    const hasFocus = rest !== terms;
    let active = rest, idle = [];
    if (hasFocus || rest.some(t => !t.idle)) {
      active = rest.filter(t => !t.idle);
      idle = rest.filter(t => t.idle);
    }
    if (idle.length) {
      idle = idle.slice().sort((x, y) => (x.attn ? 0 : 1) - (y.attn ? 0 : 1)); // waiting first
      // Rich preview cards share the column height (96..260px each). One or two per row
      // depending on which fills more height, two only if each card stays >= 300px wide.
      const RICH_MIN = 96, RICH_MAX = 260, ACTIVE_MIN = 120, COMPACT_H = 48;
      const n = idle.length;
      const plan = (C, avail) => {
        const rows = Math.ceil(n / C);
        const rowH = Math.min(RICH_MAX, (avail - (rows - 1) * gap) / rows);
        return { C, rows, rowH, band: rows * rowH + (rows - 1) * gap };
      };
      // with live panels above, cards get at most ~45% of the column
      const avail = active.length ? Math.min(box.h - gap - ACTIVE_MIN, Math.round(box.h * 0.45)) : box.h;
      const cands = [1];
      if ((box.w - gap) / 2 >= 300 && n > 1) cands.push(2);
      const fit = cands.map(C => plan(C, avail)).filter(c => c.rowH >= RICH_MIN);
      let bandH, place;
      if (fit.length) {
        const best = fit.reduce((a, c) => (c.band > a.band + 1 ? c : a)); // ties keep the first (1 per row)
        const cw = (box.w - (best.C - 1) * gap) / best.C;
        bandH = best.band;
        place = (t, i) => {
          const col = i % best.C, row = Math.floor(i / best.C);
          const wide = best.C === 2 && n % 2 === 1 && i === n - 1;
          return { x: box.x + (wide ? 0 : col * (cw + gap)), y: 0, rowY: row * (best.rowH + gap), w: wide ? box.w : cw, h: best.rowH, rich: true };
        };
      } else {
        // too many for rich cards: compact 48px rows, two per line
        const rows = Math.ceil(n / 2);
        const cw = (box.w - gap) / 2;
        bandH = rows * COMPACT_H + (rows - 1) * gap;
        place = (t, i) => {
          const wide = n % 2 === 1 && i === n - 1;
          return { x: box.x + (wide ? 0 : (i % 2) * (cw + gap)), y: 0, rowY: Math.floor(i / 2) * (COMPACT_H + gap), w: wide ? box.w : cw, h: COMPACT_H, rich: false };
        };
      }
      const top = active.length ? box.y + box.h - bandH : box.y;
      idle.forEach((t, i) => {
        const p = place(t, i);
        rects[t.id] = { x: p.x, y: top + p.rowY, w: p.w, h: p.h, collapsed: true, idle: true, rich: p.rich };
      });
      if (active.length) box = { x: box.x, y: box.y, w: box.w, h: Math.max(ACTIVE_MIN, box.h - bandH - gap) };
      else box = { x: box.x, y: box.y + bandH + gap, w: box.w, h: Math.max(0, box.h - bandH - gap) };
    }
    const packed = pack(active, box, gap);
    Object.assign(rects, packed.rects);
    return { rects, height: Math.max(H, packed.height + pad) };
  }

  // Colmeia: hexágonos de topo plano do mesmo tamanho, em colunas desencontradas
  // (as ímpares descem meio hexágono). Escolhe o número de colunas que dá o maior
  // hexágono sem precisar rolar; se nem o menor couber, rola. Cada célula é um
  // terminal de verdade, só que menor e com a cor do estado na borda. Portais também
  // são hexágonos; o navegador nativo (retangular) fica no retângulo central.
  const HEX_ASPECT = 0.9;   // altura / largura do hexágono
  const HEX_MIN_W = 400;
  function colmeia(W, H, terms) {
    const pad = 22, gap = 6;
    const rects = {};
    if (!terms.length) return { rects, height: H };
    const hexes = terms;
    const inner = W - 2 * pad;
    let bottom = pad;

    if (hexes.length) {
      const n = hexes.length;
      const shape = C => {
        const cw = Math.min(560, (inner - gap * (C - 1)) / (0.75 * (C - 1) + 1));
        const ch = cw * HEX_ASPECT;
        const R = Math.ceil(n / C);
        const total = R * ch + (R - 1) * gap + (C > 1 && n > 1 ? ch / 2 + gap / 2 : 0);
        return { C, w: cw, h: ch, total, stepX: 0.75 * cw + gap };
      };
      const cands = [];
      for (let C = 1; C <= n; C++) cands.push(shape(C));
      const avail = H - 2 * pad;
      // só vale hexágono com largura mínima; entre esses, o maior que cabe sem
      // rolar. Se nenhum couber, o menor deles (rola menos).
      const big = cands.filter(c => c.w >= HEX_MIN_W);
      const fits = big.filter(c => c.total <= avail);
      let pick;
      if (!big.length) pick = cands.reduce((a, b) => (b.w > a.w ? b : a));
      else if (fits.length) pick = fits.reduce((a, b) => (b.w > a.w ? b : a));
      else pick = big.reduce((a, b) => (b.w < a.w ? b : a));
      // estica a altura para ocupar o espaço livre (até 35% a mais que o regular)
      const grow = Math.max(1, Math.min(1.35, avail / pick.total));
      pick.h *= grow;
      const usedW = pick.w + (pick.C - 1) * pick.stepX;
      const x0 = pad + Math.max(0, (inner - usedW) / 2);
      const fs = Math.max(9, Math.min(13, Math.round(pick.w / 34)));
      hexes.forEach((t, i) => {
        const c = i % pick.C, r = Math.floor(i / pick.C);
        const y = pad + r * (pick.h + gap) + (c % 2 ? (pick.h + gap) / 2 : 0);
        rects[t.id] = { x: x0 + c * pick.stepX, y, w: pick.w, h: pick.h, hex: true, fs };
        bottom = Math.max(bottom, y + pick.h);
      });
      bottom += gap * 2;
    }

    return { rects, height: Math.max(H, bottom + pad) };
  }

  window.RegLayout = { mosaico, colmeia, SPANS };
})();
