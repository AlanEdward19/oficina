//! Textos no idioma da pessoa, do lado nativo (bandeja, menus, avisos).
//!
//! A chave é o próprio texto em pt-BR, igual a `t()` nas páginas
//! (`core/ui/t.js`) e a `tr()` no Mac. Sem tradução, volta o texto em pt-BR.
//! Por enquanto só existe o pt-BR: o catálogo e a escolha do idioma vêm depois,
//! sem mudar quem chama.

use std::fmt::Display;

/// O texto no idioma da pessoa.
pub fn tr(pt: &'static str) -> &'static str {
    pt
}

/// Como `tr`, preenchendo `{0}`, `{1}`… com `args`.
#[allow(dead_code)]
pub fn trf(pt: &'static str, args: &[&dyn Display]) -> String {
    let mut out = tr(pt).to_string();
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), &a.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_catalogo_volta_o_texto() {
        assert_eq!(tr("Sair"), "Sair");
        assert_eq!(trf("Parar todos ({0})", &[&2]), "Parar todos (2)");
        assert_eq!(trf("{1} de {0}", &[&"a", &"b"]), "b de a");
    }
}
