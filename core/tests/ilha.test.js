// Testes da lógica da ilha dos agentes (core/ui/ilha.html), sem janela nem DOM:
// a parte pura fica entre /* logica:inicio */ e /* logica:fim */.
// Rodam com `node core/tests/ilha.test.js` e dentro do `cargo test` (tests/ilha.rs).
"use strict";
const fs = require("fs"), path = require("path"), assert = require("assert");
const ui = path.join(__dirname, "..", "ui");
const html = fs.readFileSync(path.join(ui, "ilha.html"), "utf8");
const m = html.match(/\/\* logica:inicio[^\n]*\n([\s\S]*?)\/\* logica:fim \*\//);
assert(m, "marcadores da lógica sumiram de ilha.html");
global.window = global;
// t.js lê o idioma da página; sem catálogo, não mexe em mais nada do DOM.
global.document = { documentElement: { lang: "pt-BR" } };
eval(fs.readFileSync(path.join(ui, "t.js"), "utf8"));
const L = new Function(m[1] + "\nreturn Logica;")();

let n = 0;
const test = (name, fn) => { fn(); n++; console.log("ok -", name); };
const NOW = 1_000_000;
const ag = (id, estado, extra = {}) => ({ id, nome: id === "faisca" ? "Faísca" : id[0].toUpperCase() + id.slice(1), estado, tarefa_id: "t-" + id, tarefa: "tarefa de " + id, ts: NOW - 1000, avisar: estado === "falhou", falhas_seguidas: estado === "falhou" ? 1 : 0, ...extra });

test("estado em palavras", () => {
  assert.strictEqual(L.word(ag("faisca", "trabalhando")), "pensando");
  assert.strictEqual(L.word(ag("bia", "trabalhando")), "trabalhando");
  assert.strictEqual(L.word(ag("bia", "trabalhando", { etapa: "Executar", progresso: .5 })), "Executar · 3 de 4");
  assert.strictEqual(L.word(ag("bia", "aguardando_aprovacao")), "espera você");
  assert.strictEqual(L.word(ag("bia", "concluido")), "pronto");
  assert.strictEqual(L.word(ag("bia", "falhou")), "falhou");
  assert.strictEqual(L.word(ag("bia", "falhou", { falhas_seguidas: 3 })), "falhou 3 vezes seguidas");
});

test("fila: aprovação > falha > trabalhando > pronto", () => {
  const all = [ag("a", "concluido"), ag("b", "trabalhando"), ag("c", "falhou"), ag("d", "aguardando_aprovacao"), ag("e", "ocioso")];
  assert.deepStrictEqual(L.visible(all, NOW).map(a => a.id), ["d", "c", "b", "a"]);
});

test("quem sai e quando", () => {
  const done = ag("a", "concluido", { ts: NOW - L.SHOW_DONE - 1 });
  const fail = ag("b", "falhou", { ts: NOW - L.SHOW_DONE - 1 });
  // Pedido de aprovação nunca some sem decisão, por mais velho que seja.
  const wait = ag("c", "aguardando_aprovacao", { ts: 0 });
  assert.deepStrictEqual(L.visible([done, fail, wait], NOW).map(a => a.id), ["c", "b"]);
  assert.deepStrictEqual(L.visible([fail], NOW + L.SHOW_FAIL).map(a => a.id), []);
  // O despertador acorda quando o próximo sai; sem ninguém para sair, nada.
  assert.strictEqual(L.nextChange([ag("a", "concluido", { ts: NOW })], NOW), L.SHOW_DONE + 50);
  assert.strictEqual(L.nextChange([ag("a", "trabalhando"), wait], NOW), null);
});

test("falha repetida fica quieta", () => {
  const again = ag("a", "falhou", { avisar: false, falhas_seguidas: 4 });
  assert.deepStrictEqual(L.visible([again], NOW), []);
  assert.deepStrictEqual(L.quiet([again], NOW).map(a => a.id), ["a"]);
  assert.deepStrictEqual(L.changes([], [again]), []);
});

test("linha da ilha fechada", () => {
  let h = L.headline([ag("faisca", "trabalhando")]);
  assert.deepStrictEqual([h.lead, h.word, h.kind, h.rest], ["Faísca", "pensando", "work", "tarefa de faisca"]);
  h = L.headline(L.visible([ag("faisca", "trabalhando"), ag("bia", "trabalhando"), ag("caio", "aguardando_aprovacao")], NOW));
  assert.deepStrictEqual([h.lead, h.word, h.kind, h.rest], ["Caio", "espera você", "wait", "2 trabalhando"]);
  h = L.headline([ag("a", "aguardando_aprovacao"), ag("b", "aguardando_aprovacao")]);
  assert.deepStrictEqual([h.lead, h.word], ["2 aprovações", "esperam você"]);
  h = L.headline([ag("a", "trabalhando"), ag("b", "trabalhando"), ag("c", "trabalhando")]);
  assert.deepStrictEqual([h.lead, h.rest], ["3 agentes", "A, B, C"]);
  h = L.headline([ag("a", "falhou")]);
  assert.deepStrictEqual([h.word, h.kind], ["falhou", "fail"]);
});

test("custo discreto", () => {
  assert.strictEqual(L.use(ag("a", "trabalhando")), null);
  assert.strictEqual(L.use(ag("a", "trabalhando", { uso: 0 })), null);
  assert.deepStrictEqual(L.use(ag("a", "trabalhando", { uso: 12.4 })), { text: "12%", long: "12% do limite", label: "Custo: gastou 12% do seu limite de 5 horas" });
  assert.strictEqual(L.use(ag("a", "trabalhando", { uso: .3 })).text, "<1%");
});

test("o que mudou e o resumo da volta", () => {
  const before = [ag("faisca", "trabalhando"), ag("bia", "trabalhando")];
  const after = [ag("faisca", "aguardando_aprovacao"), ag("bia", "concluido")];
  const ch = L.changes(before, after);
  assert.deepStrictEqual(ch.map(c => c.estado), ["aguardando_aprovacao", "concluido"]);
  const away = new Map(ch.map(c => [c.id, c]));
  assert.strictEqual(L.recap(away, "tela"), "Enquanto você estava em tela cheia: Faísca espera aprovação e Bia terminou.");
  assert.strictEqual(L.recap(new Map([["bia", ch[1]]]), "foco"), "Durante o modo foco: Bia terminou.");
  // Só começar a trabalhar não merece resumo.
  assert.strictEqual(L.recap(new Map([["a", { nome: "A", estado: "trabalhando" }]]), "tela"), "");
  // Mesma tarefa, mesmo estado: nada mudou.
  assert.deepStrictEqual(L.changes(before, before), []);
});

test("escopos da aprovação (#64)", () => {
  const now = new Date(2026, 11, 18, 15, 0).getTime();
  const fim = new Date(2026, 11, 18, 23, 59, 59, 999).getTime();
  assert.strictEqual(L.endOfDay(now), fim);
  const ap = { id: "x", action: "git push", category: "push", tool: "Bash", agent: "Ana", project: "loja", scopes: ["once", "conversation", "always"] };
  assert.deepStrictEqual(L.scopes(ap, "Ana", now), [
    { scope: "conversation", text: "Aprovar nesta conversa" },
    { scope: "always", until: fim, text: "Hoje, sempre que Ana pedir git push em loja" },
    { scope: "always", text: "Sempre que Ana pedir git push em loja" },
  ]);
  // Sem conversa, sem projeto.
  assert.deepStrictEqual(L.scopes({ ...ap, project: null, scopes: ["once", "always"] }, "Ana", now).map(o => o.text), ["Hoje, sempre que Ana pedir git push", "Sempre que Ana pedir git push"]);
  // Tarefa inteira: só "uma vez", sem menu.
  assert.deepStrictEqual(L.scopes({ id: "y", action: "criar agente", category: "tarefa", tool: "", scopes: ["once"] }, "Faísca", now), []);
  assert.deepStrictEqual(L.scopes(null, "Ana", now), []);
  assert.deepStrictEqual(L.asks(ap), { lead: "Quer usar Bash:", code: "git push" });
  assert.deepStrictEqual(L.asks({ action: "criar agente", tool: "" }), { lead: "Pede para criar agente", code: "" });
});

test("monograma", () => {
  assert.strictEqual(L.mono({ nome: "bia" }), "B");
  assert.strictEqual(L.mono({ nome: "bia", monograma: "X" }), "X");
  assert.strictEqual(L.mono({}), "?");
});

test("100 agentes de uma vez não travam", () => {
  const states = ["trabalhando", "aguardando_aprovacao", "concluido", "falhou", "ocioso"];
  const all = Array.from({ length: 100 }, (_, i) => ag("a" + i, states[i % 5], { ts: NOW - i * 100 }));
  const t0 = Date.now();
  for (let i = 0; i < 100; i++) { L.headline(L.visible(all, NOW)); L.changes(all, all); }
  assert(Date.now() - t0 < 500, "lento demais");
  assert.strictEqual(L.visible(all, NOW).length, 80);
});

test("a página segue as regras", () => {
  // Nada anima para sempre, nem compasso de um segundo.
  assert(!/infinite|setInterval|requestAnimationFrame/.test(html), "animação ou compasso contínuo");
  // Sem emoji: identidade é cor e monograma.
  assert(!/\p{Extended_Pictographic}/u.test(html.replace(/·|…/g, "")), "emoji na ilha");
  // O escopo da aprovação só aparece quando o núcleo manda os escopos.
  assert(/opts\.length/.test(html) && /until/.test(html));
});

console.log(`${n} testes da ilha ok`);
