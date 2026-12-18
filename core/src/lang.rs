//! Textos no idioma da pessoa: o catálogo que vai junto de cada página servida
//! e os poucos textos que o próprio núcleo escreve.
//!
//! Os catálogos (`core/lang/*.json`) entram no binário compactados, só com as
//! chaves que alguém usa (`build.rs`). Nada é aberto enquanto o idioma for
//! pt-BR; nos outros, só os idiomas da cadeia da pessoa, na hora de servir a
//! página, sem guardar nada na memória.

use std::sync::{OnceLock, RwLock};

include!(concat!(env!("OUT_DIR"), "/idiomas.rs"));

#[allow(dead_code)]
mod cadeia {
    include!("../lang/cadeia.rs");
}
#[allow(unused_imports)]
pub use cadeia::{english_name, first, normalize, rtl, IDIOMAS};

/// O idioma escolhido nos Ajustes (vazio: o do sistema).
static PREF: RwLock<String> = RwLock::new(String::new());

pub fn set_pref(tag: &str) {
    *PREF.write().unwrap() = tag.to_string();
}

/// A lista do sistema, lida uma vez só.
fn system() -> &'static [String] {
    static SYSTEM: OnceLock<Vec<String>> = OnceLock::new();
    // Nos testes, pt-BR: as respostas esperadas são as do texto-fonte, seja qual
    // for o idioma da máquina que roda.
    #[cfg(test)]
    return SYSTEM.get_or_init(|| vec!["pt-BR".into()]);
    #[cfg(not(test))]
    SYSTEM.get_or_init(cadeia::system_languages)
}

/// A lista de preferência: a escolha dos Ajustes e depois a do sistema. Quem
/// abre a página pode mandar a lista dele (`?l=en-CA,pt-BR`): o app de desktop
/// manda a do computador em que a tela aparece, que pode não ser este.
pub fn prefs(from_page: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let pref = PREF.read().unwrap().clone();
    if !pref.is_empty() {
        out.push(pref);
    }
    match from_page.filter(|s| !s.trim().is_empty()) {
        Some(list) => out.extend(list.split(',').filter_map(normalize)),
        None => out.extend(system().iter().cloned()),
    }
    out
}

fn has(tag: &str) -> Option<&'static str> {
    CATALOGS.iter().find(|(t, _)| t.eq_ignore_ascii_case(tag)).map(|(t, _)| *t)
}

/// Os catálogos a consultar, em ordem. Vazio em pt-BR.
pub fn chain(prefs: &[String]) -> Vec<&'static str> {
    cadeia::chain(prefs, &has)
}

/// Os textos de um idioma, na ordem de `KEYS` (vazio = sem tradução).
fn values(tag: &str) -> Option<String> {
    let (_, blob) = CATALOGS.iter().find(|(t, _)| *t == tag)?;
    let raw = miniz_oxide::inflate::decompress_to_vec(blob).ok()?;
    String::from_utf8(raw).ok()
}

/// Fontes por escrita: o Segoe UI não tem todas. Só entra fora do pt-BR.
const FONTS: &str = concat!(
    ":lang(ja) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Yu Gothic UI\",\"Meiryo UI\",\"Noto Sans CJK JP\",\"Hiragino Sans\",system-ui,sans-serif!important}",
    ":lang(zh) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Microsoft YaHei UI\",\"Noto Sans CJK SC\",\"PingFang SC\",system-ui,sans-serif!important}",
    ":lang(zh-TW) body,:lang(zh-HK) body,:lang(zh-MO) body,:lang(zh-Hant) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Microsoft JhengHei UI\",\"Noto Sans CJK TC\",\"PingFang TC\",system-ui,sans-serif!important}",
    ":lang(ko) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Malgun Gothic\",\"Noto Sans CJK KR\",\"Apple SD Gothic Neo\",system-ui,sans-serif!important}",
    ":lang(hi) body,:lang(mr) body,:lang(ne) body,:lang(kok) body,:lang(bn) body,:lang(as) body,:lang(gu) body,:lang(pa) body,:lang(or) body,:lang(ta) body,:lang(te) body,:lang(kn) body,:lang(ml) body,:lang(si) body",
    "{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Nirmala UI\",\"Noto Sans\",system-ui,sans-serif!important}",
    ":lang(th) body,:lang(lo) body,:lang(km) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Leelawadee UI\",\"Noto Sans\",system-ui,sans-serif!important}",
    ":lang(am) body,:lang(ti) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Ebrima\",\"Noto Sans Ethiopic\",system-ui,sans-serif!important}",
    ":lang(chr) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Gadugi\",\"Noto Sans Cherokee\",system-ui,sans-serif!important}",
    ":lang(pa-Arab) body,:lang(sd) body,:lang(ur) body,:lang(ug) body,:lang(ku) body,:lang(fa) body,:lang(prs) body,:lang(ar) body,:lang(he) body{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Noto Sans Arabic\",\"Noto Sans Hebrew\",system-ui,sans-serif!important}",
);

/// O que vai no começo do `<head>` de uma página fora do pt-BR: o catálogo dela
/// (`window.OFICINA_LANG`, antes do `t.js`) e as fontes. `None` em pt-BR.
pub fn page_head(page: &str, prefs: &[String]) -> Option<String> {
    let chain = chain(prefs);
    if chain.is_empty() {
        return None;
    }
    let ids = PAGES.iter().find(|(p, _)| *p == page).map(|(_, ids)| *ids).unwrap_or(&[]);
    let texts: Vec<String> = chain.iter().filter_map(|t| values(t)).collect();
    let cols: Vec<Vec<&str>> = texts.iter().map(|t| t.split('\0').collect()).collect();
    let mut json = String::from("{");
    for &i in ids {
        let i = i as usize;
        if let Some(v) = cols.iter().find_map(|c| c.get(i).filter(|v| !v.is_empty())) {
            if json.len() > 1 {
                json.push(',');
            }
            json.push_str(&serde_json::to_string(KEYS[i]).unwrap());
            json.push(':');
            json.push_str(&serde_json::to_string(v).unwrap());
        }
    }
    json.push('}');
    // "</script" dentro de um texto fecharia a tag antes da hora.
    let json = json.replace("</", "<\\/");
    Some(format!("<style>{FONTS}</style><script>window.OFICINA_LANG={json};</script>"))
}

/// O `<html …>` da página: `lang` para o `Intl` e as fontes, `dir` para o árabe e o hebraico.
pub fn html_attrs(prefs: &[String]) -> String {
    let lang = first(prefs);
    if rtl(&lang) { format!("lang=\"{lang}\" dir=\"rtl\"") } else { format!("lang=\"{lang}\"") }
}

/// Marca um texto para traduzir depois com `tr` (botões guardados como
/// `&'static str`): o build acha a chave, e o valor não muda.
pub const fn texto(pt: &'static str) -> &'static str {
    pt
}

/// Um texto do núcleo no idioma da pessoa (a escolha dos Ajustes, senão o sistema).
#[allow(dead_code)]
pub fn tr(pt: &str) -> String {
    let chain = chain(&prefs(None));
    if chain.is_empty() {
        return pt.to_string();
    }
    let Ok(i) = KEYS.binary_search(&pt) else { return pt.to_string() };
    for tag in chain {
        if let Some(v) = values(tag).and_then(|t| t.split('\0').nth(i).filter(|v| !v.is_empty()).map(str::to_string)) {
            return v;
        }
    }
    pt.to_string()
}

/// Traduz um texto marcado antes com `texto("…")` (a chave já está no catálogo).
pub fn traduz(pt: &str) -> String {
    tr(pt)
}

/// Como `tr`, preenchendo `{0}`, `{1}`…
#[allow(dead_code)]
pub fn trf(pt: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = tr(pt);
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), &a.to_string());
    }
    out
}

/// A regra de idioma do prompt da Faísca e dos agentes.
pub fn reply_rule() -> String {
    reply_rule_for(&prefs(None))
}

fn reply_rule_for(prefs: &[String]) -> String {
    let tag = first(prefs);
    let low = tag.to_ascii_lowercase();
    if low == "pt" || low.starts_with("pt-br") {
        return "Responda em português do Brasil.".into();
    }
    match english_name(&tag) {
        Some(name) => format!("Responda sempre em {name} (código {tag}), mesmo que estas instruções estejam em português."),
        None => format!("Responda sempre no idioma de código {tag}, mesmo que estas instruções estejam em português."),
    }
}

/// A lista para os Ajustes: os completos do Windows primeiro, depois os parciais.
pub fn list_json() -> String {
    let items: Vec<serde_json::Value> = IDIOMAS
        .iter()
        .map(|(tag, name, _, full)| serde_json::json!({ "tag": tag, "name": name, "full": full }))
        .collect();
    serde_json::to_string(&items).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn fake(tag: &str) -> Option<&'static str> {
        const HAVE: &[&str] = &["en", "es", "fr", "de", "ca", "ja", "ar", "he", "zh-Hans", "zh-Hant", "pt-PT", "nb", "sr-Latn", "sr-Cyrl", "pa-Arab", "ku"];
        HAVE.iter().find(|t| t.eq_ignore_ascii_case(tag)).copied()
    }

    #[test]
    fn pt_br_nao_traduz_nada() {
        assert!(cadeia::chain(&v(&["pt-BR"]), &fake).is_empty());
        assert!(cadeia::chain(&v(&["pt-BR", "en-US"]), &fake).is_empty());
        assert!(cadeia::chain(&v(&["pt"]), &fake).is_empty());
    }

    #[test]
    fn ingles_do_canada_cai_no_ingles() {
        assert_eq!(cadeia::chain(&v(&["en-CA", "en-US"]), &fake), vec!["en"]);
    }

    #[test]
    fn lip_cai_no_idioma_base_e_depois_no_ingles() {
        // Catalão (LIP) tem o espanhol como base: a lista do Windows já vem assim.
        assert_eq!(cadeia::chain(&v(&["ca-ES", "es-ES"]), &fake), vec!["ca", "es", "en"]);
        assert_eq!(cadeia::chain(&v(&["ca-ES-valencia", "es-ES"]), &fake), vec!["ca", "es", "en"]);
        // Sem catálogo nenhum: inglês.
        assert_eq!(cadeia::chain(&v(&["xx-YY"]), &fake), vec!["en"]);
    }

    #[test]
    fn para_no_pt_br_no_meio_da_lista() {
        assert_eq!(cadeia::chain(&v(&["ja-JP", "pt-BR", "en-US"]), &fake), vec!["ja"]);
        assert_eq!(cadeia::chain(&v(&["pt-PT", "en-US"]), &fake), vec!["pt-PT"]);
        assert_eq!(cadeia::chain(&v(&["pt-AO"]), &fake), vec!["pt-PT"]);
    }

    #[test]
    fn chines_e_servio_pela_escrita() {
        assert_eq!(cadeia::chain(&v(&["zh-CN"]), &fake), vec!["zh-Hans", "en"]);
        assert_eq!(cadeia::chain(&v(&["zh-TW"]), &fake), vec!["zh-Hant", "en"]);
        assert_eq!(cadeia::chain(&v(&["zh-Hant-HK"]), &fake), vec!["zh-Hant", "en"]);
        assert_eq!(cadeia::chain(&v(&["sr-Latn-RS"]), &fake), vec!["sr-Latn", "en"]);
        assert_eq!(cadeia::chain(&v(&["sr-Cyrl-RS", "sr-Latn-RS"]), &fake), vec!["sr-Cyrl", "sr-Latn", "en"]);
        assert_eq!(cadeia::chain(&v(&["pa-Arab-PK"]), &fake), vec!["pa-Arab", "en"]);
        assert_eq!(cadeia::chain(&v(&["ku-Arab-IQ"]), &fake), vec!["ku", "en"]);
        assert_eq!(cadeia::chain(&v(&["nn-NO", "nb-NO"]), &fake), vec!["nb", "en"]);
    }

    #[test]
    fn etiquetas_do_linux_e_lixo() {
        assert_eq!(normalize("pt_BR.UTF-8").as_deref(), Some("pt-BR"));
        assert_eq!(normalize("ca_ES.UTF-8@valencia").as_deref(), Some("ca-ES-valencia"));
        assert_eq!(normalize("C"), None);
        assert_eq!(normalize("POSIX"), None);
        assert_eq!(normalize("en\"><script>"), None);
        assert_eq!(cadeia::chain(&v(&["C", "de_DE.UTF-8"]), &fake), vec!["de", "en"]);
    }

    #[test]
    fn direcao_e_nomes() {
        assert!(rtl("ar-SA") && rtl("he") && rtl("fa-IR") && rtl("ur-PK") && rtl("pa-Arab-PK") && rtl("ku-Arab-IQ"));
        assert!(!rtl("pa-IN") && !rtl("en") && !rtl("pt-BR"));
        assert_eq!(english_name("ca-ES"), Some("Catalan"));
        assert_eq!(english_name("zh-TW"), Some("Traditional Chinese"));
        assert_eq!(english_name("de-AT"), Some("German"));
    }

    #[test]
    fn regra_da_resposta() {
        assert!(reply_rule_for(&v(&["ja-JP", "en-US"])).contains("Japanese (código ja-JP)"));
        assert!(reply_rule_for(&v(&["xx-YY"])).contains("código xx-YY"));
        assert_eq!(reply_rule_for(&v(&["pt-BR"])), "Responda em português do Brasil.");
        // Nos testes o sistema é pt-BR.
        assert_eq!(reply_rule(), "Responda em português do Brasil.");
    }

    #[test]
    fn catalogos_embutidos_tem_as_chaves_em_ordem() {
        assert!(KEYS.windows(2).all(|w| w[0] < w[1]), "KEYS fora de ordem: tr() usa busca binária");
        for (tag, _) in CATALOGS {
            let text = values(tag).unwrap();
            assert_eq!(text.split('\0').count(), KEYS.len(), "{tag}: número de textos diferente do de chaves");
        }
    }

    mod gerador {
        include!("../lang/gerar.rs");
        use std::collections::BTreeSet;

        fn keys(src: &str, names: &[&str]) -> Vec<String> {
            let mut out = BTreeSet::new();
            gerar::scan_calls(src, names, &mut out);
            out.into_iter().collect()
        }

        #[test]
        fn acha_os_literais_e_ignora_o_resto() {
            let js = r#"
                el.title = t("Abrir {0}", nome);
                const x = alert("não"); split("-"); data.t("nem isto");
                // t("comentário não conta")
                tn(lista.length, "1 afazer", "{0} afazeres");
                t(variavel);
                const s = `<b>${t("Com \"aspas\" e \u00e7")}</b>`;
            "#;
            assert_eq!(keys(js, &["t", "tn"]), vec!["1 afazer", "Abrir {0}", "Com \"aspas\" e ç", "{0} afazeres"]);
            let rs = r#"let a = tr("Sair"); let b = trf("De {0}", &[&x]); let c = texto("Ok"); str("x");"#;
            assert_eq!(keys(rs, &["tr", "trf", "texto"]), vec!["De {0}", "Ok", "Sair"]);
        }

        #[test]
        fn marcacao_estatica_com_data_t() {
            let html = r#"<span id="w" data-t>conectando…</span><div data-tip="x">não</div><textarea data-t="placeholder" placeholder="Fale &quot;oi&quot;"></textarea>"#;
            let mut out = BTreeSet::new();
            gerar::scan_static(html, &mut out);
            assert_eq!(out.into_iter().collect::<Vec<_>>(), vec!["Fale \"oi\"", "conectando…"]);
            assert_eq!(gerar::page_scripts(r#"<script src="t.js"></script><script src="app.js"></script>"#), vec!["t.js", "app.js"]);
        }

        #[test]
        fn le_o_catalogo_json() {
            let pairs = gerar::parse_catalog("{\n\"Sair\": \"Quit\",\n\"A\\nB\": \"\\u00e9 \\ud83d\\ude00\"\n}").unwrap();
            assert_eq!(pairs, vec![("Sair".to_string(), "Quit".to_string()), ("A\nB".to_string(), "é 😀".to_string())]);
            assert!(gerar::parse_catalog("{\"a\": 1}").is_err());
            assert!(gerar::parse_catalog("[]").is_err());
            assert_eq!(gerar::parse_catalog(" { } ").unwrap(), vec![]);
        }
    }

    #[test]
    fn pagina_em_pt_br_vai_sem_nada() {
        assert!(page_head("dock.html", &v(&["pt-BR"])).is_none());
        assert_eq!(html_attrs(&v(&["ar-SA"])), "lang=\"ar-SA\" dir=\"rtl\"");
        assert_eq!(html_attrs(&v(&["en-CA"])), "lang=\"en-CA\"");
    }
}
