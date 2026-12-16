// A Faísca fora do Mac: o pet e a conversa, em páginas que o app de desktop
// (Windows e Linux) abre em janelas nativas. Dois jeitos de existir:
//   casa  — este computador tem o core e a mente dela;
//   corpo — a mente está em outro computador (o Mac) e este é um corpo dela.
// O app injeta window.OFICINA = {mode, token, home}.
"use strict";

// O WebView2 (Windows) roda o script do documento mais de uma vez para a mesma
// navegação; sem a guarda, o "const" redeclarado na segunda vez quebra tudo
// com SyntaxError antes de qualquer coisa rodar (inclusive o Oficina.pet()/chat()
// chamado inline logo depois deste arquivo).
if (!window.__appBooted) {
window.__appBooted = true;

const C = window.OFICINA || { mode: "casa", token: "" };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ipc = m => window.ipc && window.ipc.postMessage(m);
const $ = id => document.getElementById(id);

async function api(path, json, method) {
  const headers = { Authorization: "Bearer " + C.token };
  if (json !== undefined) headers["Content-Type"] = "application/json";
  return fetch(path, { method: method || (json !== undefined ? "POST" : "GET"), headers, body: json !== undefined ? JSON.stringify(json) : undefined });
}

async function get(path) {
  const r = await api(path);
  if (!r.ok) throw new Error(await r.text());
  const t = await r.text();
  return t ? JSON.parse(t) : null;
}

/// Fala em voz alta com a voz do sistema (no Windows, as vozes em português do Windows).
function speak(text) {
  if (!("speechSynthesis" in window) || !text) return;
  const u = new SpeechSynthesisUtterance(text.replace(/[*_#`>]/g, ""));
  u.lang = "pt-BR";
  const v = speechSynthesis.getVoices().find(v => v.lang && v.lang.toLowerCase().startsWith("pt"));
  if (v) u.voice = v;
  speechSynthesis.speak(u);
}

/// Eventos do core (SSE com token, por fetch).
async function events(onEvent) {
  for (;;) {
    try {
      const r = await api("/v1/events");
      const reader = r.body.getReader();
      const dec = new TextDecoder();
      let buf = "";
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buf += dec.decode(value, { stream: true });
        let i;
        while ((i = buf.indexOf("\n\n")) >= 0) {
          const block = buf.slice(0, i);
          buf = buf.slice(i + 2);
          const data = block.split("\n").filter(l => l.startsWith("data:")).map(l => l.slice(5).trim()).join("\n");
          if (data) { try { onEvent(JSON.parse(data)); } catch (_) {} }
        }
      }
    } catch (_) {}
    await sleep(2000);
  }
}

async function applyLook() {
  if (C.mode !== "casa") return;
  try {
    const s = await get("/v1/settings");
    document.documentElement.style.setProperty("--tint", s.body_color);
    document.documentElement.style.setProperty("--spark", s.spark_color);
    if ($("name")) $("name").textContent = s.name;
    document.title = s.name;
  } catch (_) {}
}

// MARK: Pet

const Pet = {
  hideTimer: null,
  /// Em casa (na casinha da Dock): a janela está escondida e os pensamentos
  /// aparecem na própria casinha.
  atHome: true,
  lastMood: "",

  /// Uma animação curta, com começo e fim (nada fica animando sozinho).
  play(cls, ms) {
    const f = $("faisca");
    f.classList.remove("walk", "fast", "rise", "dive", "spin", "hop");
    void f.getBoundingClientRect();
    f.classList.add(cls);
    clearTimeout(this.playTimer);
    if (ms) this.playTimer = setTimeout(() => f.classList.remove(cls), ms);
  },

  /// Só o desenho (e o balão aberto) recebe o mouse: em volta dela, o clique
  /// passa para o que está embaixo da janela.
  hits() {
    // Pelo lugar dela na página, não pelo desenho na tela: no meio de um pulo
    // ou de uma animação o desenho está deslocado e o recorte sairia errado.
    // Folga em cima para os pulinhos e o giro.
    const f = $("faisca"), w = f.clientWidth, h = f.clientHeight;
    const parts = [[(innerWidth - w) / 2 - 6, innerHeight - h - 18, w + 12, h + 18]];
    const b = $("balloon");
    if (b.classList.contains("on")) parts.push([b.offsetLeft - 2, b.offsetTop - 2, b.offsetWidth + 4, b.offsetHeight + 4]);
    const msg = "hit:" + parts.map(p => p.map(n => Math.round(n)).join(",")).join(";");
    if (msg !== this.lastHits) { this.lastHits = msg; ipc(msg); }
  },

  show(on) {
    $("faisca").classList.toggle("gone", !on);
    ipc(on ? "show" : "hide");
  },

  say(text, actions) {
    const asks = !!(actions && actions.length);
    // Em casa, um pensamento solto fica na casinha da Dock; com botões, ela sai para perguntar.
    if (this.atHome && !asks) return;
    if (asks) ipc("out");
    const b = $("balloon");
    $("say").textContent = text;
    const a = $("actions");
    a.innerHTML = "";
    for (const [label, fn, solid] of actions || []) {
      const btn = document.createElement("button");
      btn.textContent = label;
      if (solid) btn.className = "solid";
      btn.onclick = () => { b.classList.remove("on"); this.hits(); ipc("quiet"); fn(); };
      a.appendChild(btn);
    }
    b.classList.add("on");
    this.hits();
    this.wake();
    clearTimeout(this.hideTimer);
    if (!asks) this.hideTimer = setTimeout(() => { b.classList.remove("on"); this.hits(); }, 7000);
  },

  /// Uma rajada curta de vida: balança e a faísca brilha, depois para.
  wake() {
    const f = $("faisca");
    f.classList.remove("alive");
    void f.getBoundingClientRect();
    f.classList.add("alive");
    clearTimeout(this.aliveTimer);
    this.aliveTimer = setTimeout(() => f.classList.remove("alive"), 6600);
  },

  /// Pisca a cada 3 a 7 segundos; com a janela escondida, nada acontece.
  blink() {
    const f = $("faisca");
    if (!document.hidden && !f.classList.contains("sleeping") && !(this.reduce ||= matchMedia("(prefers-reduced-motion: reduce)")).matches) {
      f.classList.add("blinking");
      setTimeout(() => f.classList.remove("blinking"), 140);
    }
    // De vez em quando: cada piscada redesenha a janela.
    setTimeout(() => this.blink(), 10000 + Math.random() * 15000);
  },

  mood(m, sleeping) {
    const key = `${m || ""},${sleeping ? 1 : 0}`;
    if (key !== this.lastMood) { this.lastMood = key; ipc("mood:" + key); }
    const f = $("faisca");
    f.classList.toggle("sleeping", !!sleeping);
    const mouth = $("mouth");
    const shapes = { feliz: "M40 86 Q48 95 56 86", cansada: "M42 90 L54 90", carente: "M41 91 Q48 86 55 91", entediada: "M42 90 L54 89" };
    mouth.setAttribute("d", shapes[m] || "M41 88 Q48 93 55 88");
  },

  wire() {
    const f = $("faisca");
    let down = null;
    f.addEventListener("mousedown", e => { if (e.button === 0) down = { x: e.screenX, y: e.screenY }; });
    f.addEventListener("mousemove", e => {
      if (down && (Math.abs(e.screenX - down.x) > 3 || Math.abs(e.screenY - down.y) > 3)) { down = null; ipc("drag"); }
    });
    f.addEventListener("mouseup", e => { if (down && e.button === 0) { this.play("hop", 650); ipc("chat"); } down = null; });
    // Botão direito: o menu da Oficina (conversar, esconder, Sair da Oficina…).
    document.addEventListener("contextmenu", e => { e.preventDefault(); down = null; ipc("menu"); });
  },
};

async function petCasa() {
  let last = null;
  const brief = b => {
    if (!b) return;
    Pet.mood(b.mood, b.sleeping);
    if (b.thought && (!last || !last.thought || b.thought.at !== last.thought.at) && last) Pet.say(b.thought.text);
    const i = b.initiative;
    if (i && (!last || !last.initiative || last.initiative.id !== i.id)) {
      const answer = async ok => {
        const r = await api(`/v1/mind/initiatives/${i.id}/${ok ? "accept" : "decline"}`, {});
        if (ok && r.ok && i.action.type === "chat") ipc("chat");
      };
      const acts = [[i.accept, () => answer(true), true], [i.decline, () => answer(false)]];
      if (i.never) acts.push([i.never, () => api(`/v1/mind/initiatives/${i.id}/never`, {})]);
      Pet.say(i.text, acts);
    }
    last = b;
  };
  try { brief(await get("/v1/mind")); } catch (_) {}
  try { const p = await get("/v1/presence"); Pet.show(p.holder === "casa"); } catch (_) { Pet.show(true); }
  events(ev => {
    if (ev.kind === "mind") brief(ev.mind);
    if (ev.kind === "presence") Pet.show(ev.presence.holder === "casa");
  });
}

/// Corpo: este computador recebe a Faísca quando ela vem para cá.
async function petCorpo() {
  Pet.show(false);
  for (;;) {
    let r;
    try { r = await api("/v1/body/next?wait=20"); } catch (_) { await sleep(3000); continue; }
    if (r.status === 401) { ipc("forgotten"); await sleep(10000); continue; }
    if (!r.ok) { await sleep(3000); continue; }
    const res = await r.json();
    Pet.show(res.here);
    // Chegou aqui: sai da casinha para ser vista, e depois segue a vida.
    if (res.here && Pet.atHome) { ipc("out"); setTimeout(() => ipc("quiet"), 8000); }
    for (const c of res.commands || []) {
      ipc("relay:" + JSON.stringify(c));
      if (c.kind === "arrive") Pet.say("Cheguei!");
      if (c.kind === "say") { Pet.say(c.text); speak(c.text); }
      if (c.kind === "listen") ipc("listen");
    }
  }
}

// MARK: Conversa

const Chat = {
  add(kind, text, id) {
    let el = id && document.querySelector(`[data-id="${id}"]`);
    if (!el) {
      el = document.createElement("div");
      el.className = "msg " + kind;
      if (id) el.dataset.id = id;
      $("thread").appendChild(el);
    }
    el.textContent = text;
    $("thread").scrollTop = $("thread").scrollHeight;
  },
};

async function chatCasa() {
  let conv = localStorage.getItem("conversa") || null;
  const render = t => {
    if (conv && t.conversation !== conv) return;
    if (t.text) Chat.add("me", t.text, t.id + "u");
    const out = t.error || t.output || (t.status === "awaiting_approval" ? "Precisa da sua aprovação no Mac." : "…");
    Chat.add("her", out, t.id);
  };
  try { for (const t of await get("/v1/tasks")) render(t); } catch (_) {}
  const where = p => { $("where").textContent = p.holder === "casa" ? "neste computador" : "na " + p.room; };
  try { where(await get("/v1/presence")); } catch (_) {}
  events(ev => {
    if (ev.kind === "task") render(ev.task);
    if (ev.kind === "delta") { const el = document.querySelector(`[data-id="${ev.id}"]`); if (el) el.textContent = (el.textContent === "…" ? "" : el.textContent) + ev.text; }
    if (ev.kind === "presence") where(ev.presence);
  });
  const send = async text => {
    const r = await api("/v1/messages", { text, conversation: conv });
    if (!r.ok) { Chat.add("note", "Não consegui enviar."); return; }
    const t = await r.json();
    conv = t.conversation;
    localStorage.setItem("conversa", conv);
    render(t);
  };
  return send;
}

async function chatCorpo() {
  $("where").textContent = "com a Faísca do " + (C.home || "Mac");
  window.Oficina.receive = c => {
    if (c.kind === "say") Chat.add("her", c.text);
    if (c.kind === "arrive") Chat.add("note", "Ela chegou aqui.");
    if (c.kind === "leave") Chat.add("note", "Ela voltou para o " + (C.home || "Mac") + ".");
  };
  return async text => {
    for (let attempt = 0; attempt < 4; attempt++) {
      const r = await api("/v1/body/heard", { text });
      if (r.ok) return;
      if (r.status !== 409) break;
      // Ela está em outro lugar: chama para cá e tenta de novo.
      if (attempt === 0) {
        const c = await (await api("/v1/body/call", {})).json().catch(() => ({}));
        Chat.add("note", c.result === "ocupada" ? "Ela está ocupada com alguém no " + (C.home || "Mac") + ". Já avisei." : "Chamando a Faísca…");
        if (c.result === "ocupada") return;
      }
      await sleep(1500);
    }
    Chat.add("note", "Ela não veio. Tente de novo daqui a pouco.");
  };
}

window.Oficina = {
  async pet() {
    if (this.__petStarted) return;
    this.__petStarted = true;
    Pet.wire();
    Pet.blink();
    requestAnimationFrame(() => Pet.hits());
    // A janela acabou de aparecer: o recorte volta depois de ela pintar (ver show_win no app).
    window.hitsAgain = () => { Pet.lastHits = ""; requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => Pet.hits(), 60))); };
    await applyLook();
    if (C.mode === "corpo") petCorpo(); else petCasa();
  },

  async chat() {
    if (this.__chatStarted) return;
    this.__chatStarted = true;
    await applyLook();
    const send = C.mode === "corpo" ? await chatCorpo() : await chatCasa();
    const input = $("input");
    const go = () => {
      const text = input.value.trim();
      if (!text) return;
      input.value = "";
      Chat.add("me", text);
      send(text);
    };
    $("send").onclick = go;
    input.addEventListener("keydown", e => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); go(); } });
    input.focus();
  },

  /// O app chama isto para trazer comandos que o pet recebeu.
  receive(_) {},

  // O passeio, conduzido pelo app (ele move a janela; aqui só o corpo mexe).
  /// Saiu da casinha: aparece com um pulo.
  rise() { Pet.atHome = false; Pet.play("rise", 420); Pet.hits(); },
  /// Andando por `ms` milissegundos (0 para parar), olhando para onde vai.
  walk(ms, right, fast) {
    const f = $("faisca");
    clearTimeout(Pet.walkTimer);
    f.classList.remove("look-l", "look-r");
    if (!ms) { f.classList.remove("walk", "fast"); return; }
    f.style.setProperty("--steps", Math.max(1, Math.round(ms / (fast ? 300 : 520))));
    Pet.play("walk");
    f.classList.toggle("fast", !!fast);
    f.classList.add(right ? "look-r" : "look-l");
    Pet.walkTimer = setTimeout(() => f.classList.remove("walk", "fast", "look-l", "look-r"), ms + 80);
  },
  /// Chegou na porta: mergulha na casinha (o app esconde a janela logo depois).
  dive() { $("balloon").classList.remove("on"); Pet.play("dive"); },
  /// Trocou de ambiente na Dock: um giro de alegria.
  spin() { Pet.play("spin", 650); },
  /// Em casa ou fora (sem Dock, ela mora no canto da tela).
  home(on) { Pet.atHome = !!on; if (on) { $("balloon").classList.remove("on"); $("faisca").classList.remove("dive"); } },
  /// A Dock pede para ela falar (o foco acabou, por exemplo).
  say(text) { if ($("faisca")) Pet.say(text); },
  focus() { $("input") && $("input").focus(); },

  /// Procura uma build nova da Oficina (só nos apps baixados da página de builds).
  /// A única coisa enviada é o pedido à API pública do GitHub, sem dado nenhum de quem usa.
  async update(build, platform, manual) {
    // No Windows, o instalador (atualiza no lugar); builds antigas só têm o .zip.
    const assets = { windows: ["Oficina-Instalador.exe", "Oficina-Windows.zip"], linux: ["Oficina-Linux.tar.gz"] }[platform] || [];
    let rel;
    try {
      const r = await fetch("https://api.github.com/repos/AlanEdward19/oficina/releases/latest", { headers: { Accept: "application/vnd.github+json" } });
      if (!r.ok) throw 0;
      rel = await r.json();
    } catch {
      if (manual) Pet.say("Não consegui ver se há build nova agora. Tente daqui a pouco.");
      // Sem internet ou limite da API: tenta de novo daqui a 20 min.
      else setTimeout(() => this.update(build, platform, false), 20 * 60e3);
      return;
    }
    const n = Number((/^b(\d+)$/.exec(rel.tag_name || "") || [])[1]);
    if (!(n > build)) {
      if (manual) Pet.say(`Você já está na build mais nova (${build}).`);
      return;
    }
    const file = assets.map(n => (rel.assets || []).find(a => a.name === n)).find(Boolean);
    const url = (file && file.browser_download_url) || rel.html_url;
    ipc(`update:${n} ${url}`);
    // Avisa uma vez por build; depois fica só o item na bandeja.
    if (!manual && localStorage.getItem("build-avisada") === String(n)) return;
    localStorage.setItem("build-avisada", String(n));
    if ($("faisca")) Pet.say(`Saiu uma Oficina nova (build ${n}).`, [
      ["Atualizar", () => ipc(`update-open:${url}`), true],
      ["Depois", () => {}],
    ]);
  },
};

}
