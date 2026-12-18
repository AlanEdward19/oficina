// Textos no idioma da pessoa. A chave é o próprio texto em pt-BR (como no Mac):
// t("Parar todos ({0})", n) devolve a tradução com {0}, {1}… preenchidos.
// tn(n, "1 afazer", "{0} afazeres") escolhe a forma do plural pelo Intl.
// Sem catálogo (pt-BR, ou idioma ainda sem tradução) devolve o texto como está.
// O catálogo chega em window.OFICINA_LANG antes deste arquivo: o núcleo põe no
// começo da página, conforme o idioma do sistema ou o escolhido nos Ajustes.
// Datas e números: LOC (o lang da página) com toLocale…/Intl, nunca à mão.
// Na marcação estática, data-t traduz o texto do elemento; data-t="placeholder"
// traduz os atributos listados. Uma vez só, na carga.
// Valores que chegam do núcleo (nome de ferramenta, resultado, ação a aprovar):
// tv(valor) traduz; cada valor possível aparece uma vez na página com texto("…"),
// que não faz nada além de pôr a chave no catálogo da página.
(() => {
  if (window.t) return;
  const L = window.OFICINA_LANG || null;
  const LOC = window.LOC = document.documentElement.lang || "pt-BR";
  const fill = (r, a) => a.length ? r.replace(/\{(\d+)\}/g, (m, i) => a[i] ?? m) : r;
  window.t = window.tv = L ? (s, ...a) => fill(L[s] ?? s, a) : (s, ...a) => fill(s, a);
  window.texto = s => s;
  let plural = null;
  window.tn = (n, one, other, ...a) => {
    const num = typeof n === "number" ? n.toLocaleString(LOC) : n;
    if (!L) return fill(n === 1 ? one : other, [num, ...a]);
    plural ||= new Intl.PluralRules(LOC);
    const cat = plural.select(n), r = L[other];
    // Idiomas com mais de duas formas: "forma|forma|…" na ordem das categorias do Intl.
    if (r && r.includes("|")) {
      const forms = r.split("|"), cats = plural.resolvedOptions().pluralCategories;
      const order = ["zero", "one", "two", "few", "many", "other"].filter(c => cats.includes(c));
      return fill(forms[order.indexOf(cat)] ?? forms[forms.length - 1], [num, ...a]);
    }
    return fill(cat === "one" ? (L[one] ?? one) : (r ?? other), [num, ...a]);
  };
  if (!L) return;
  const run = () => {
    for (const el of document.querySelectorAll("[data-t]")) {
      const attrs = el.dataset.t.split(/\s+/).filter(Boolean);
      if (!attrs.length) { const k = el.textContent.trim(); el.textContent = L[k] ?? k; }
      for (const a of attrs) { const k = el.getAttribute(a); if (k) el.setAttribute(a, L[k] ?? k); }
    }
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", run, { once: true });
  else run();
})();
