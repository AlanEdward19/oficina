// O desenho da Faísca fora do Mac, num lugar só: o corpo, as roupinhas e a
// caminha. Usam a mesma peça o pet que passeia, a casinha da Dock e o quarto
// dela. As formas são o vocabulário de core/src/mind/{outfit,decor}.rs, e o
// desenho segue o Pet.swift do Mac. Nada aqui anima: isso é do CSS de cada tela.
"use strict";

window.Faisca = window.Faisca || (() => {
  const HEX = /^#[0-9a-f]{6}$/i;
  const hex = (c, d = "#8e8e93") => HEX.test(c || "") ? c : d;
  const esc = s => String(s).replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
  /// Clareia (n > 0) ou escurece (n < 0) uma cor.
  const shade = (c, n) => "#" + [1, 3, 5].map(i => {
    const v = parseInt(hex(c).slice(i, i + 2), 16);
    return Math.round(n < 0 ? v * (1 + n) : v + (255 - v) * n).toString(16).padStart(2, "0");
  }).join("");
  const rect = (x, y, w, h, r, f, more = "") => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${f}" ${more}/>`;
  const oval = (x, y, rx, ry, f, more = "") => `<ellipse cx="${x}" cy="${y}" rx="${rx}" ry="${ry}" fill="${f}" ${more}/>`;
  const path = (d, f, more = "") => `<path d="${d}" fill="${f}" ${more}/>`;
  const line = (d, c, w) => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;

  const BODY = "M48 18 C66 40 84 56 84 74 C84 92 68 102 48 102 C28 102 12 92 12 74 C12 56 30 40 48 18 Z";
  const MOUTHS = { feliz: "M40 86 Q48 95 56 86", cansada: "M42 90 L54 90", carente: "M41 91 Q48 86 55 91", entediada: "M42 90 L54 89", triste: "M41 91 Q48 85 55 91" };
  const mouth = m => MOUTHS[m] || "M41 88 Q48 93 55 88";

  const eyes = kind => [37, 59].map(x => kind === "round" ? oval(x, 72, 7, 7, "#1a1a1a", 'class="eye"') + oval(x + 2.4, 69.4, 2.1, 2.1, "#fff", 'class="glint"')
    : kind === "dots" ? oval(x, 72, 3.4, 3.4, "#1a1a1a", 'class="eye"')
    : oval(x, 72, 5, 8, "#1a1a1a", 'class="eye"') + oval(x + 1.8, 68.4, 1.7, 1.7, "#fff", 'class="glint"')).join("");

  const DOME = "M23 47 C23 23 37 13 48 13 C59 13 73 23 73 47 Z";
  const HEAD = {
    cap: c => path(DOME, c) + rect(50, 42, 38, 7, 3.5, shade(c, -.25)) + oval(48, 14, 3, 2, shade(c, -.25)),
    beanie: c => path(DOME, c) + [34, 48, 62].map(x => line(`M${x} 38 Q${x + (x - 48) * -.12} 26 ${48 + (x - 48) * .35} 18`, shade(c, -.2), 1.6)).join("") + rect(19, 39, 58, 11, 5.5, shade(c, .75)) + oval(48, 12, 6.5, 6.5, shade(c, .75)),
    headset: c => line("M12 66 C12 14 84 14 84 66", c, 5) + rect(5, 58, 13, 24, 5, c) + rect(78, 58, 13, 24, 5, c) + line("M11 82 Q12 95 32 94", c, 3) + oval(34, 94, 4, 3.4, c),
    crown: c => path("M26 46 L70 46 L74 20 L60 31 L48 12 L36 31 L22 20 Z", c) + rect(26, 41, 44, 6, 2, shade(c, -.22)) + oval(48, 37, 3, 3.6, "#e5484d") + oval(36, 38, 2, 2.4, "#3a7bff") + oval(60, 38, 2, 2.4, "#3a7bff"),
    hardhat: c => path(DOME, c) + rect(43, 10, 10, 34, 5, shade(c, .3)) + rect(13, 42, 70, 7, 3.5, shade(c, -.16)),
    wizard: c => path("M24 46 L72 46 Q62 24 60 2 Q40 16 24 46 Z", c) + oval(48, 46, 33, 5.5, shade(c, -.22)) + path("M47 22 l1.8 4 4.2 .4 -3.2 2.8 1 4.2 -3.8 -2.2 -3.8 2.2 1 -4.2 -3.2 -2.8 4.2 -.4 Z", "#ffe08a") + oval(37, 37, 1.7, 1.7, "#ffe08a") + oval(60, 35, 1.7, 1.7, "#ffe08a"),
  };
  const FACE = {
    glasses_round: c => [37, 59].map(x => oval(x, 72, 10, 10, "rgba(255,255,255,.18)", `stroke="${c}" stroke-width="3"`)).join("") + line("M47 71 Q48 70 49 71", c, 3) + line("M27 71 L16 67", c, 2.4) + line("M69 71 L80 67", c, 2.4),
    glasses_square: c => [26.5, 49.5].map(x => rect(x, 63, 20, 18, 4.5, "rgba(255,255,255,.18)", `stroke="${c}" stroke-width="3"`)).join("") + line("M46.5 70 L49.5 70", c, 3) + line("M26 69 L16 66", c, 2.4) + line("M70 69 L80 66", c, 2.4),
    visor: c => rect(20, 61, 56, 21, 10.5, c, 'opacity=".82"') + line("M28 67 L46 67", "rgba(255,255,255,.65)", 2.6),
    monocle: c => oval(59, 72, 11, 11, "rgba(255,255,255,.2)", `stroke="${c}" stroke-width="3"`) + line("M67 80 Q78 88 74 98", c, 1.6),
  };
  const NECK = {
    bowtie: c => path("M48 95 L33 87 Q30 95 33 103 Z", c) + path("M48 95 L63 87 Q66 95 63 103 Z", c) + oval(48, 95, 4.4, 4.8, shade(c, .18)),
    scarf: c => path("M17 86 Q48 102 79 86 L75 96 Q48 111 21 96 Z", c) + path("M58 97 L69 94 L71 109 L61 111 Z", shade(c, -.18)) + line("M62 105 L70 103.4", shade(c, .45), 1.6),
    lanyard: c => line("M22 84 Q48 108 74 84", c, 3) + rect(40.5, 92, 15, 13, 2.5, "#fff", `stroke="${c}" stroke-width="1.6"`) + oval(48, 97, 2.6, 2.6, shade(c, .3)) + line("M44.5 101.6 L51.5 101.6", shade(c, .2), 1.4),
    tie: c => path("M42 88 L54 88 L50.5 94 L45.5 94 Z", c) + path("M45.5 94 L50.5 94 L54 103 L48 109 L42 103 Z", shade(c, -.14)),
  };
  const PROP = {
    laptop: rect(0, 82, 28, 19, 3, "#3a3a3c") + rect(2, 84, 24, 15, 1.5, "#5ac8fa", 'opacity=".28"') + oval(14, 91, 3, 3, "#fff") + rect(-4, 100, 36, 4, 2, "#8e8e93"),
    coffee: line("M91 89 q6 .5 5 6 q-1.4 4 -6 3.6", "#fff", 3) + rect(76, 85, 15, 18, 3.5, "#fff") + rect(76, 90, 15, 6, 0, "#c98a4b") + line("M81 81 q-2 -3 0 -6 M87 81 q-2 -3 0 -6", "rgba(255,255,255,.7)", 1.8),
    wrench: line("M16 101 L8 86", "#a0a0a8", 5) + line("M1.5 77 L3 84 L9 86 L14 81 L12 75", "#a0a0a8", 4),
    flask: path("M80 82 L88 82 L88 90 L96 103 Q96.5 105 94 105 L74 105 Q71.5 105 72 103 L80 90 Z", "rgba(255,255,255,.4)", 'stroke="#fff" stroke-width="1.6"') + path("M76.5 97 L91.5 97 L95 103.4 L73 103.4 Z", "#7cf2c4") + oval(82, 100, 1.5, 1.5, "#fff") + oval(87, 99, 1, 1, "#fff"),
  };

  const bodyOf = o => o ? hex(o.body, "#FF9E29") : "var(--tint)";
  /// O miolo do desenho (viewBox 0 0 96 104): props atrás, corpo, rosto e roupa.
  /// `o`: mood, outfit, eyes, antenna, sleeping e decor (na caminha).
  const inner = (o = {}) => {
    const w = o.outfit, tint = bodyOf(w);
    const pick = (table, p) => p && Object.hasOwn(table, p.shape) ? table[p.shape](hex(p.color)) : "";
    const head = pick(HEAD, w && w.head), neck = pick(NECK, w && w.neck);
    // O chapéu cobre a antena; o fone deixa ela de fora.
    const antenna = o.antenna !== false && (!head || w.head.shape === "headset");
    const badge = w && w.badge && w.badge.shape ? rect(61, 86, 25, 13, 4, hex(w.badge.color)) + `<text x="73.5" y="95.6" text-anchor="middle" font-size="9" font-weight="800" font-family="Segoe UI, system-ui, sans-serif" fill="#fff">${esc(w.badge.shape).slice(0, 18)}</text>` : "";
    const her = `<g class="her">
      ${w && Object.hasOwn(PROP, w.prop) && !o.decor ? `<g class="prop">${PROP[w.prop]}</g>` : ""}
      ${antenna ? `<g class="antenna"><line x1="48" y1="22" x2="48" y2="8" stroke="#333" stroke-width="3" stroke-linecap="round"/><circle class="spark" cx="48" cy="7" r="5" fill="var(--spark, #ffd60a)"/></g>` : ""}
      <path class="drop" d="${BODY}" fill="${tint}"/>
      <path d="M48 18 C57 30 66 40 73 49 C61 41 52 37 41 39 C43 32 45 25 48 18 Z" fill="#fff" opacity=".26"/>
      <g class="face" ${neck ? 'transform="translate(0 -6)"' : ""}><g class="eyes">${eyes(o.eyes)}</g><path class="mouth" d="${mouth(o.mood)}" stroke="#1a1a1a" stroke-width="2.6" fill="none" stroke-linecap="round"/>${pick(FACE, w && w.face)}</g>
      ${neck}${head}${badge}</g>`;
    if (!o.decor) return her;
    const b = bed(o.decor);
    return `<g class="bedback">${b.back}</g><g class="cozy">${her}</g><g class="bedfront">${b.front}</g>`;
  };

  /// A caminha: o fundo fica atrás dela; a manta e a borda, na frente. As
  /// medidas são as do Mac (y para cima), viradas e ampliadas pelo grupo.
  const bed = d => {
    const part = p => [p ? p.shape : "none", hex(p && p.color)];
    const [shape, base] = part(d.bed), [quilt, qc] = part(d.blanket), [extra, ec] = part(d.extra);
    const dark = shade(base, -.28), light = shade(base, .35);
    let back = "", front = "";
    if (extra === "pillow") back += rect(2, 19, 32, 17, 8, ec);
    if (extra === "moon") back += path("M76 78 A9 9 0 1 0 83 64 A7.5 7.5 0 0 1 76 78 Z", ec);
    if (extra === "lamp") back += rect(80, 0, 3, 46, 1.5, "#59595f") + path("M72 44 L91 44 L86 58 L77 58 Z", ec) + oval(81.5, 43, 9, 2, "#fff", 'opacity=".5"');
    back += {
      basket: path("M0 33 L84 33 L78 0 L6 0 Z", dark),
      nest: oval(42, 15, 46, 18, dark),
      cloud: oval(15, 19, 17, 14, light) + oval(42, 25, 22, 16, light) + oval(69, 19, 17, 14, light),
      box: rect(4, 0, 76, 35, 2, dark) + path("M4 35 L-8 44 L18 38 Z", base) + path("M80 35 L92 44 L66 38 Z", base),
    }[shape] || rect(0, 2, 84, 31, 15.5, dark);
    if (quilt !== "none") {
      const ink = shade(qc, -.3);
      const star = (x, y) => path(Array.from({ length: 10 }, (_, k) => { const r = k % 2 ? 1.9 : 4.2, a = k * Math.PI / 5 + Math.PI / 2; return `${k ? "L" : "M"}${(x + r * Math.cos(a)).toFixed(1)} ${(y + r * Math.sin(a)).toFixed(1)}`; }).join(" ") + " Z", ink);
      const row = (n, x0, step, fn) => Array.from({ length: n }, (_, i) => fn(x0 + i * step, i)).join("");
      front += path("M12 2 L72 2 L72 17 Q72 24 64 24 Q42 28 20 24 Q12 24 12 17 Z", qc)
        + (quilt === "stripes" ? row(6, 18, 9, x => line(`M${x + 1.5} 4 L${x + 1.5} 22`, ink, 3.6)) : quilt === "dots" ? row(6, 19, 9, (x, i) => oval(x, i % 2 ? 19.5 : 15.5, 2.1, 2.1, ink)) : quilt === "stars" ? row(5, 18, 12, (x, i) => star(x, i % 2 ? 20 : 17)) : "")
        + line("M15 22 Q42 27 69 22", shade(qc, .4), 1.4);
    }
    front += {
      basket: path("M2 14 L82 14 L77 -2 L7 -2 Z", base) + [2, 6, 10].map(y => line(`M6 ${y} L78 ${y}`, dark, 1.2)).join("") + rect(0, 12, 84, 4, 2, light),
      nest: oval(42, 5, 45, 10, base) + Array.from({ length: 9 }, (_, i) => line(`M${3 + i * 8.5} ${2 + i % 3 * 3} L${14 + i * 8.5} ${6 + (i + 1) % 3 * 3}`, i % 2 ? dark : light, 1.4)).join(""),
      cloud: oval(10, 5, 12, 9, base) + oval(30, 6, 14, 9.5, base) + oval(54, 6, 14, 9.5, base) + oval(74, 5, 12, 9, base) + rect(0, -3, 84, 10, 5, base),
      box: rect(4, -3, 76, 17, 2, base) + rect(36, -3, 12, 17, 1, light),
    }[shape] || rect(0, -3, 84, 17, 8.5, base) + line("M12 10 L72 10", light, 1.6);
    if (extra === "plant") front += rect(-3, -3, 13, 12, 2.5, "#b86b45") + path("M3 8 Q-7 14 -5 25 Q3 20 3 8 Z", ec) + path("M4 8 Q0 20 5 32 Q10 20 4 8 Z", shade(ec, .18)) + path("M5 8 Q5 18 14 23 Q15 12 5 8 Z", ec);
    if (extra === "bone") front += rect(60, 5, 15, 4.4, 2, ec) + [[60, 4.5], [60, 9.5], [75, 4.5], [75, 9.5]].map(([x, y]) => oval(x, y, 3.1, 3.1, ec)).join("");
    const at = s => `<g transform="translate(-6 99) scale(1.286 -1.286)">${s}</g>`;
    return { back: at(back), front: at(front) };
  };

  const svg = (o = {}) => `<svg class="faisca" viewBox="0 0 96 104" aria-hidden="true">${inner(o)}</svg>`;

  /// Carinho: o mouse indo e voltando em cima dela, sem clicar (cinco viradas em
  /// um segundo e meio). Um de cada vez: depois, dois segundos e meio de folga.
  const petting = (el, fn) => {
    let last = null, dir = 0, turns = [], until = 0;
    el.addEventListener("mousemove", e => {
      const now = performance.now();
      if (e.buttons || now < until) { last = null; turns = []; return; }
      const dx = last == null ? 0 : e.screenX - last;
      if (last != null && Math.abs(dx) < 3) return;
      last = e.screenX;
      if (dx && Math.sign(dx) !== dir) { dir = Math.sign(dx); turns.push(now); }
      turns = turns.filter(t => now - t < 1500);
      if (turns.length >= 5) { turns = []; until = now + 2500; fn(); }
    });
  };

  return { inner, svg, mouth, petting };
})();
