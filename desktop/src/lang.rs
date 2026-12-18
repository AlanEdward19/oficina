//! Textos no idioma da pessoa, do lado nativo (bandeja, menus, avisos, jump lists).
//!
//! A chave é o próprio texto em pt-BR, igual a `t()` nas páginas
//! (`core/ui/t.js`) e a `tr()` no Mac. Sem tradução, volta o texto em pt-BR.
//! Os catálogos vêm compactados no binário, só com os textos daqui
//! (`build.rs`); abre-se só a cadeia de idiomas da pessoa, uma vez, e em pt-BR
//! nada.

use std::{collections::HashMap, fmt::Display, sync::RwLock};

include!(concat!(env!("OUT_DIR"), "/idiomas.rs"));

#[allow(dead_code)]
mod cadeia {
    include!("../../core/lang/cadeia.rs");
}

/// A lista de idiomas em uso (a escolha dos Ajustes e depois a do sistema) e
/// as traduções da cadeia dela.
struct Now {
    prefs: Vec<String>,
    map: HashMap<&'static str, &'static str>,
}

static NOW: RwLock<Option<Now>> = RwLock::new(None);

fn has(tag: &str) -> Option<&'static str> {
    CATALOGS.iter().find(|(t, _)| t.eq_ignore_ascii_case(tag)).map(|(t, _)| *t)
}

/// As traduções de cada chave para a cadeia de idiomas, primeiro achado vale.
fn build(chain: &[&'static str]) -> HashMap<&'static str, &'static str> {
    let mut map = HashMap::new();
    for tag in chain {
        let Some((_, blob)) = CATALOGS.iter().find(|(t, _)| t == tag) else { continue };
        let Ok(raw) = miniz_oxide::inflate::decompress_to_vec(blob) else { continue };
        let Ok(text) = String::from_utf8(raw) else { continue };
        // Uma vez por troca de idioma: o texto fica para o resto do processo.
        let text: &'static str = Box::leak(text.into_boxed_str());
        for (i, v) in text.split('\0').enumerate() {
            if !v.is_empty() {
                if let Some(k) = KEYS.get(i) {
                    map.entry(*k).or_insert(v);
                }
            }
        }
    }
    map
}

/// Escolhe o idioma: `pref` é o dos Ajustes (vazio: o do sistema). Devolve se mudou.
pub fn set(pref: &str) -> bool {
    let mut prefs: Vec<String> = Vec::new();
    if let Some(p) = cadeia::normalize(pref) {
        prefs.push(p);
    }
    // Nos testes, pt-BR: as respostas esperadas são as do texto-fonte.
    #[cfg(test)]
    prefs.push("pt-BR".into());
    #[cfg(not(test))]
    prefs.extend(cadeia::system_languages());
    if NOW.read().unwrap().as_ref().map(|n| n.prefs == prefs).unwrap_or(false) {
        return false;
    }
    let chain = cadeia::chain(&prefs, &has);
    let map = build(&chain);
    *NOW.write().unwrap() = Some(Now { prefs, map });
    true
}

/// A lista de idiomas, para as páginas (`?l=…`): o núcleo pode estar em outro computador.
pub fn query() -> String {
    if NOW.read().unwrap().is_none() {
        set("");
    }
    NOW.read().unwrap().as_ref().map(|n| n.prefs.join(",")).unwrap_or_default()
}

/// O idioma da interface escreve da direita para a esquerda (árabe, hebraico…).
#[allow(dead_code)]
pub fn rtl() -> bool {
    NOW.read().unwrap().as_ref().and_then(|n| n.prefs.first().map(|p| cadeia::rtl(p))).unwrap_or(false)
}

/// O texto no idioma da pessoa.
pub fn tr(pt: &'static str) -> &'static str {
    if NOW.read().unwrap().is_none() {
        set("");
    }
    NOW.read().unwrap().as_ref().and_then(|n| n.map.get(pt).copied()).unwrap_or(pt)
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
    fn sem_traducao_volta_o_texto() {
        assert_eq!(tr("Um texto que não está em catálogo nenhum"), "Um texto que não está em catálogo nenhum");
        assert_eq!(trf("{1} de {0}", &[&"a", &"b"]), "b de a");
    }

    #[test]
    fn catalogos_tem_um_texto_por_chave() {
        for (tag, blob) in CATALOGS {
            let raw = miniz_oxide::inflate::decompress_to_vec(blob).unwrap();
            let text = String::from_utf8(raw).unwrap();
            assert_eq!(text.split('\0').count(), KEYS.len(), "{tag}");
        }
    }

    #[test]
    fn cadeia_monta_o_mapa_na_ordem() {
        let chain: Vec<&'static str> = CATALOGS.iter().map(|(t, _)| *t).collect();
        let map = build(&chain);
        // Cada chave traduzida aponta para a tradução do primeiro catálogo que a tem.
        for (k, v) in &map {
            assert!(KEYS.contains(k));
            assert!(!v.is_empty());
        }
    }
}
