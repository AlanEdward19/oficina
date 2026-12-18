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
  u.lang = LOC;
  const base = LOC.slice(0, 2).toLowerCase();
  const v = speechSynthesis.getVoices().find(v => v.lang && v.lang.toLowerCase().startsWith(base));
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
    document.documentElement.style.setProperty("--size", s.size || 1);
    if ($("faisca")) { Pet.draw({ eyes: s.eyes, antenna: s.antenna }); requestAnimationFrame(() => Pet.hits()); }
    if ($("name")) $("name").textContent = s.name;
    document.title = s.name;
  } catch (_) {}
}

// MARK: Pet

const Pet = {
  look: { outfit: null, eyes: "tall", antenna: true, mood: "" },

  /// Redesenha a Faísca quando muda o humor, a roupa ou o jeito dela.
  draw(patch) {
    Object.assign(this.look, patch);
    const html = Faisca.inner(this.look) + '<g class="bang"><circle cx="84" cy="26" r="11" fill="#e5484d"/><path d="M84 19.5 V27.5 M84 32 V32.2" stroke="#fff" stroke-width="3.6" stroke-linecap="round"/></g>';
    if (html !== this.html) { this.html = html; $("faisca").innerHTML = html; }
  },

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
    if (b.classList.contains("on")) { const r = b.getBoundingClientRect(); parts.push([r.left - 2, r.top - 2, r.width + 4, r.height + 10]); }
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
    // Presa na Dock, é a casinha que pergunta; a resposta volta por `answer`.
    if (asks && window.Oficina.docked) {
      this.asked = actions.map(x => x[1]);
      return ipc("ask:" + JSON.stringify({ text, actions: actions.map(([label, , solid]) => ({ label, solid: !!solid })) }));
    }
    const b = $("balloon");
    // Uma pergunta esperando resposta não some por causa de um pensamento solto.
    if (!asks && b.classList.contains("on") && $("actions").children.length) return;
    if (asks) ipc("out");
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
    this.fit();
    this.wake(asks);
    clearTimeout(this.hideTimer);
    if (!asks) this.hideTimer = setTimeout(() => { b.classList.remove("on"); this.hits(); }, 7000);
  },

  /// Perto da beira da tela o balão sairia dela: desliza para dentro. A janela anda com
  /// ela sem avisar a página, então confere de vez em quando enquanto o balão está aberto.
  fit() {
    const b = $("balloon");
    clearTimeout(this.fitTimer);
    if (!b.classList.contains("on")) return this.hits();
    const half = b.offsetWidth / 2, mid = screenX + innerWidth / 2 - (screen.availLeft || 0);
    const room = Math.max(0, Math.min(innerWidth / 2 - half - 8, half - 22));
    const want = Math.min(0, screen.availWidth - 8 - (mid + half)) + Math.max(0, 8 - (mid - half));
    const shift = Math.round(Math.max(-room, Math.min(room, want)));
    if (shift !== this.shift) { this.shift = shift; b.style.setProperty("--shift", shift + "px"); }
    this.hits();
    this.fitTimer = setTimeout(() => this.fit(), 300);
  },

  /// Um recado que não pode se perder: com ela em casa, quem mostra é a Dock.
  tell(text) { if (this.atHome) ipc("tell:" + text); else this.say(text); },

  /// Uma rajada curta de vida: um balanço e para. Com uma pergunta, balança mais e a
  /// faísca brilha. Pensamento solto vem a cada poucos segundos: aí, só de vez em quando.
  wake(asks) {
    const f = $("faisca"), now = performance.now();
    if (!asks && now < (this.restUntil || 0)) return;
    this.restUntil = now + 25000;
    f.classList.remove("alive");
    f.classList.toggle("asks", !!asks);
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
    this.draw({ mood: m || "" });
  },

  /// Uma cara por uns segundos (a tarefa deu certo, ou não) e volta ao humor dela.
  face(mood, ms) {
    this.draw({ mood });
    clearTimeout(this.faceTimer);
    this.faceTimer = setTimeout(() => this.draw({ mood: this.lastMood.split(",")[0] }), ms);
  },

  /// Carinho: fecha os olhos, sorri e conta para a mente.
  petted() {
    const f = $("faisca");
    f.classList.add("bliss");
    setTimeout(() => f.classList.remove("bliss"), 1400);
    this.face("feliz", 2600);
    this.play("hop", 650);
    mindEvent("pet_petted");
  },

  wire() {
    const f = $("faisca");
    let down = null;
    // Com a captura, um puxão rápido continua chegando aqui mesmo fora dela.
    f.addEventListener("pointerdown", e => { if (e.button === 0) { down = { x: e.screenX, y: e.screenY }; f.setPointerCapture(e.pointerId); } });
    f.addEventListener("pointermove", e => {
      if (down && (Math.abs(e.screenX - down.x) > 3 || Math.abs(e.screenY - down.y) > 3)) { down = null; ipc("drag"); mindEvent("pet_drag"); }
    });
    f.addEventListener("pointerup", e => { if (down && e.button === 0) { this.play("hop", 650); ipc("chat"); mindEvent("pet_click"); } down = null; });
    Faisca.petting(f, () => this.petted());
    // Botão direito: o menu da Oficina (conversar, esconder, Sair da Oficina…).
    document.addEventListener("contextmenu", e => { e.preventDefault(); down = null; ipc("menu"); });
  },
};

/// Conta à mente dela o que fizeram com ela (só em casa: longe, quem sabe é o outro computador).
function mindEvent(kind) { if (C.mode === "casa") api("/v1/mind/events", [{ kind }]).catch(() => {}); }

/// O que ela responde quando dizem sim.
function accepted(action) {
  const kind = action && action.type;
  if (kind === "chat") ipc("chat");
  else if (kind === "outfit") Pet.tell(t("Já volto com a roupa nova!"));
  else if (kind === "decor") Pet.tell(t("Vou arrumar a casinha. Te aviso quando ficar pronta."));
  else if (kind === "open_app") ipc("open-app:" + action.bundle);
  else if (kind === "task") Pet.tell(t("Mandei um agente pesquisar. Te aviso."));
}

/// Reage às tarefas: comemora quando termina, murcha quando falha e levanta a
/// mão quando alguma espera a sua aprovação.
const work = new Map(), waiting = new Set();
function taskChanged(task) {
  if (!task) return;
  const was = work.get(task.id), end = ["done", "failed", "cancelled"].includes(task.status);
  if (end) work.delete(task.id); else work.set(task.id, task.status);
  if (task.status === "awaiting_approval") waiting.add(task.id); else waiting.delete(task.id);
  if ($("faisca").classList.toggle("waiting", waiting.size > 0) !== !!Pet.bang) { Pet.bang = waiting.size > 0; ipc("waiting:" + (Pet.bang ? 1 : 0)); }
  if (!was || !end || task.status === "cancelled") return;
  const ok = task.status === "done";
  if (!Pet.atHome) { if (ok) Pet.play("spin", 650); Pet.face(ok ? "feliz" : "triste", 4000); }
  // Roupa e casinha ela mesma pediu ou prometeu: conta como foi.
  if (/^(Criar roupinha|Decorar casinha)/.test(task.text || "")) Pet.tell(ok ? task.output : noClaude(task.error) ? t("Para criar coisas novas eu preciso do Claude Code instalado neste computador. As do meu quarto já vêm prontas!") : t("Não consegui criar agora. {0}", task.error || ""));
}

/// O núcleo não achou o claude: o erro começa com esta frase, no idioma da tela.
function noClaude(err) {
  const head = t("Não consegui executar o claude: {0}", "\u0000").split("\u0000")[0].trim();
  return !!err && (err.startsWith(head) || err.startsWith(t("Não consegui executar o claude.")));
}

async function petCasa() {
  let last = null, seen = "";
  const brief = b => {
    if (!b) return;
    Pet.mood(b.mood, b.sleeping);
    const was = Pet.look.outfit && Pet.look.outfit.id, now = b.outfit && b.outfit.id;
    if (was !== now) { Pet.draw({ outfit: b.outfit || null }); if (last && !Pet.atHome) Pet.play("spin", 650); }
    const key = JSON.stringify([b.mood, b.sleeping, now, b.decor && b.decor.id, b.initiative && b.initiative.id, b.thought && b.thought.at]);
    if (key !== seen) { seen = key; ipc("mind"); }
    if (b.thought && (!last || !last.thought || b.thought.at !== last.thought.at) && last) Pet.say(b.thought.text);
    const i = b.initiative;
    if (i && (!last || !last.initiative || last.initiative.id !== i.id)) {
      const answer = async ok => {
        const r = await api(`/v1/mind/initiatives/${i.id}/${ok ? "accept" : "decline"}`, {});
        if (ok && r.ok) accepted(i.action);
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
    if (ev.kind === "task") taskChanged(ev.task);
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
      if (c.kind === "arrive") Pet.say(t("Cheguei!"));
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
  const render = task => {
    if (conv && task.conversation !== conv) return;
    if (task.text) Chat.add("me", task.text, task.id + "u");
    const out = task.error || task.output || (task.status === "awaiting_approval" ? t("Esperando sua aprovação.") : "…");
    Chat.add("her", out, task.id);
  };
  try { for (const task of await get("/v1/tasks")) render(task); } catch (_) {}
  const where = p => { $("where").textContent = p.holder === "casa" ? t("neste computador") : t("em {0}", p.room); };
  try { where(await get("/v1/presence")); } catch (_) {}
  events(ev => {
    if (ev.kind === "task") render(ev.task);
    if (ev.kind === "delta") { const el = document.querySelector(`[data-id="${ev.id}"]`); if (el) el.textContent = (el.textContent === "…" ? "" : el.textContent) + ev.text; }
    if (ev.kind === "presence") where(ev.presence);
  });
  const send = async text => {
    const r = await api("/v1/messages", { text, conversation: conv });
    if (!r.ok) { Chat.add("note", t("Não consegui enviar.")); return; }
    const task = await r.json();
    conv = task.conversation;
    localStorage.setItem("conversa", conv);
    render(task);
  };
  return send;
}

async function chatCorpo() {
  $("where").textContent = t("com a Faísca de {0}", C.home || "Mac");
  window.Oficina.receive = c => {
    if (c.kind === "say") Chat.add("her", c.text);
    if (c.kind === "arrive") Chat.add("note", t("Ela chegou aqui."));
    if (c.kind === "leave") Chat.add("note", t("Ela voltou para {0}.", C.home || "Mac"));
  };
  return async text => {
    for (let attempt = 0; attempt < 4; attempt++) {
      const r = await api("/v1/body/heard", { text });
      if (r.ok) return;
      if (r.status !== 409) break;
      // Ela está em outro lugar: chama para cá e tenta de novo.
      if (attempt === 0) {
        const c = await (await api("/v1/body/call", {})).json().catch(() => ({}));
        Chat.add("note", c.result === "ocupada" ? t("Ela está ocupada com alguém em {0}. Já avisei.", C.home || "Mac") : t("Chamando a Faísca…"));
        if (c.result === "ocupada") return;
      }
      await sleep(1500);
    }
    Chat.add("note", t("Ela não veio. Tente de novo daqui a pouco."));
  };
}

window.Oficina = {
  async pet() {
    if (this.__petStarted) return;
    this.__petStarted = true;
    Pet.draw();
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
  /// Cutuca o ícone que foi visitar.
  nudge() { Pet.play("hop", 650); },
  /// Na mão da pessoa (arrastada) ou solta.
  held(on) {
    const f = $("faisca");
    clearTimeout(Pet.walkTimer);
    // Uma pergunta vai junto na mão (o balão anda com ela); um pensamento solto, não.
    if (on && !$("actions").children.length) $("balloon").classList.remove("on");
    if (on) { Pet.atHome = false; f.classList.remove("walk", "fast", "rise", "dive", "spin", "hop", "alive", "sleeping", "look-l", "look-r"); Pet.hits(); }
    f.classList.toggle("held", !!on);
  },
  /// Responderam na casinha da Dock ao que ela perguntou.
  answer(i) { const fn = (Pet.asked || [])[i]; Pet.asked = null; if (fn) fn(); },
  /// Mudaram as cores, os olhos ou o tamanho dela.
  relook() { applyLook(); },
  /// Trocou de ambiente na Dock: um giro de alegria.
  spin() { Pet.play("spin", 650); },
  /// Em casa ou fora (sem Dock, ela mora no canto da tela).
  home(on) { Pet.atHome = !!on; if (on) { $("balloon").classList.remove("on"); $("faisca").classList.remove("dive"); } },
  /// Ela não passeia (só na Dock ou desligada).
  docked: false,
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
      if (manual) Pet.tell(t("Não consegui ver se há versão nova agora. Tente daqui a pouco."));
      // Sem internet ou limite da API: tenta de novo daqui a 20 min.
      else setTimeout(() => this.update(build, platform, false), 20 * 60e3);
      return;
    }
    const n = Number((/^b(\d+)$/.exec(rel.tag_name || "") || [])[1]);
    if (!(n > build)) {
      if (manual) Pet.tell(t("Você já está na versão mais nova ({0}).", build));
      return;
    }
    const file = assets.map(n => (rel.assets || []).find(a => a.name === n)).find(Boolean);
    const url = (file && file.browser_download_url) || rel.html_url;
    ipc(`update:${n} ${url}`);
    // Avisa uma vez por build; depois fica só o item na bandeja.
    if (!manual && localStorage.getItem("build-avisada") === String(n)) return;
    localStorage.setItem("build-avisada", String(n));
    // Só na Dock ou desligada, ela não sai para perguntar: o recado diz onde atualizar.
    if ($("faisca") && this.docked) Pet.tell(t("Saiu uma Oficina nova (versão {0}). Atualize pelo ícone da bandeja.", n));
    else if ($("faisca")) Pet.say(t("Saiu uma Oficina nova (versão {0}).", n), [
      [t("Atualizar"), () => ipc(`update-open:${url}`), true],
      [t("Depois"), () => {}],
    ]);
  },
};

}
