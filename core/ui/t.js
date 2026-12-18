// Textos no idioma da pessoa. A chave é o próprio texto em pt-BR (como no Mac):
// t("Parar todos ({0})", n) devolve a tradução com {0}, {1}… preenchidos.
// Sem catálogo (pt-BR, ou idioma ainda sem tradução) devolve o texto como está.
// O catálogo chega em window.OFICINA_LANG antes deste arquivo; quem preenche é o
// núcleo, conforme o idioma do Windows ou o escolhido nos Ajustes.
(() => {
  if (window.t) return;
  const L = window.OFICINA_LANG || {};
  window.t = (s, ...a) => {
    const r = L[s] ?? s;
    return a.length ? r.replace(/\{(\d+)\}/g, (m, i) => a[i] ?? m) : r;
  };
})();
