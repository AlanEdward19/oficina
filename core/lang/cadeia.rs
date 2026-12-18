// Escolha do idioma, igual no núcleo (`core/src/lang.rs`) e no app de desktop
// (`desktop/src/lang.rs`), que incluem este arquivo com `include!`.
//
// A pessoa tem uma lista de idiomas em ordem (no Windows, a do MUI, que já
// traz o pacote parcial, o LIP, seguido do idioma-base dele). Para cada texto
// vale o primeiro idioma da lista que tiver tradução; no fim da lista, inglês.
// O pt-BR é o texto-fonte: chegou nele, a lista para ali.

/// Idiomas que a Oficina conhece: etiqueta do catálogo, nome no próprio idioma,
/// nome em inglês (para o prompt da Faísca) e se é um dos completos do Windows.
/// Os completos aparecem primeiro nos Ajustes; os parciais (LIP) caem no
/// idioma-base para o que não estiver traduzido.
pub const IDIOMAS: &[(&str, &str, &str, bool)] = &[
    ("pt-BR", "Português (Brasil)", "Brazilian Portuguese", true),
    ("ar", "العربية", "Arabic", true),
    ("bg", "Български", "Bulgarian", true),
    ("cs", "Čeština", "Czech", true),
    ("da", "Dansk", "Danish", true),
    ("de", "Deutsch", "German", true),
    ("el", "Ελληνικά", "Greek", true),
    ("en", "English (United States)", "English", true),
    ("en-GB", "English (United Kingdom)", "British English", true),
    ("es", "Español (España)", "Spanish", true),
    ("es-MX", "Español (México)", "Mexican Spanish", true),
    ("et", "Eesti", "Estonian", true),
    ("fi", "Suomi", "Finnish", true),
    ("fr", "Français (France)", "French", true),
    ("fr-CA", "Français (Canada)", "Canadian French", true),
    ("he", "עברית", "Hebrew", true),
    ("hr", "Hrvatski", "Croatian", true),
    ("hu", "Magyar", "Hungarian", true),
    ("it", "Italiano", "Italian", true),
    ("ja", "日本語", "Japanese", true),
    ("ko", "한국어", "Korean", true),
    ("lt", "Lietuvių", "Lithuanian", true),
    ("lv", "Latviešu", "Latvian", true),
    ("nb", "Norsk bokmål", "Norwegian Bokmål", true),
    ("nl", "Nederlands", "Dutch", true),
    ("pl", "Polski", "Polish", true),
    ("pt-PT", "Português (Portugal)", "European Portuguese", true),
    ("ro", "Română", "Romanian", true),
    ("ru", "Русский", "Russian", true),
    ("sk", "Slovenčina", "Slovak", true),
    ("sl", "Slovenščina", "Slovenian", true),
    ("sr-Latn", "Srpski (latinica)", "Serbian (Latin)", true),
    ("sv", "Svenska", "Swedish", true),
    ("th", "ไทย", "Thai", true),
    ("tr", "Türkçe", "Turkish", true),
    ("uk", "Українська", "Ukrainian", true),
    ("zh-Hans", "中文（简体）", "Simplified Chinese", true),
    ("zh-Hant", "中文（繁體）", "Traditional Chinese", true),
    ("af", "Afrikaans", "Afrikaans", false),
    ("am", "አማርኛ", "Amharic", false),
    ("as", "অসমীয়া", "Assamese", false),
    ("az", "Azərbaycan", "Azerbaijani", false),
    ("be", "Беларуская", "Belarusian", false),
    ("bn", "বাংলা", "Bangla", false),
    ("bs", "Bosanski", "Bosnian", false),
    ("ca", "Català", "Catalan", false),
    ("ca-ES-valencia", "Valencià", "Valencian", false),
    ("chr", "ᏣᎳᎩ", "Cherokee", false),
    ("cy", "Cymraeg", "Welsh", false),
    ("eu", "Euskara", "Basque", false),
    ("fa", "فارسی", "Persian", false),
    ("fil", "Filipino", "Filipino", false),
    ("ga", "Gaeilge", "Irish", false),
    ("gd", "Gàidhlig", "Scottish Gaelic", false),
    ("gl", "Galego", "Galician", false),
    ("gu", "ગુજરાતી", "Gujarati", false),
    ("ha", "Hausa", "Hausa", false),
    ("hi", "हिन्दी", "Hindi", false),
    ("hy", "Հայերեն", "Armenian", false),
    ("id", "Bahasa Indonesia", "Indonesian", false),
    ("ig", "Igbo", "Igbo", false),
    ("is", "Íslenska", "Icelandic", false),
    ("ka", "ქართული", "Georgian", false),
    ("kk", "Қазақ", "Kazakh", false),
    ("km", "ខ្មែរ", "Khmer", false),
    ("kn", "ಕನ್ನಡ", "Kannada", false),
    ("kok", "कोंकणी", "Konkani", false),
    ("ku", "کوردیی ناوەڕاست", "Central Kurdish", false),
    ("ky", "Кыргызча", "Kyrgyz", false),
    ("lb", "Lëtzebuergesch", "Luxembourgish", false),
    ("lo", "ລາວ", "Lao", false),
    ("mi", "Te Reo Māori", "Maori", false),
    ("mk", "Македонски", "Macedonian", false),
    ("ml", "മലയാളം", "Malayalam", false),
    ("mn", "Монгол", "Mongolian", false),
    ("mr", "मराठी", "Marathi", false),
    ("ms", "Bahasa Melayu", "Malay", false),
    ("mt", "Malti", "Maltese", false),
    ("ne", "नेपाली", "Nepali", false),
    ("nn", "Nynorsk", "Norwegian Nynorsk", false),
    ("nso", "Sesotho sa Leboa", "Northern Sotho", false),
    ("or", "ଓଡ଼ିଆ", "Odia", false),
    ("pa", "ਪੰਜਾਬੀ", "Punjabi", false),
    ("pa-Arab", "پنجابی", "Punjabi (Arabic)", false),
    ("prs", "دری", "Dari", false),
    ("quc", "K'iche'", "K'iche'", false),
    ("quz", "Runasimi", "Quechua", false),
    ("rw", "Kinyarwanda", "Kinyarwanda", false),
    ("sd", "سنڌي", "Sindhi", false),
    ("si", "සිංහල", "Sinhala", false),
    ("sq", "Shqip", "Albanian", false),
    ("sr-Cyrl", "Српски (ћирилица)", "Serbian (Cyrillic)", false),
    ("sw", "Kiswahili", "Swahili", false),
    ("ta", "தமிழ்", "Tamil", false),
    ("te", "తెలుగు", "Telugu", false),
    ("tg", "Тоҷикӣ", "Tajik", false),
    ("ti", "ትግርኛ", "Tigrinya", false),
    ("tk", "Türkmen", "Turkmen", false),
    ("tn", "Setswana", "Setswana", false),
    ("tt", "Татар", "Tatar", false),
    ("ug", "ئۇيغۇرچە", "Uyghur", false),
    ("ur", "اردو", "Urdu", false),
    ("uz", "O‘zbek", "Uzbek", false),
    ("vi", "Tiếng Việt", "Vietnamese", false),
    ("wo", "Wolof", "Wolof", false),
    ("xh", "isiXhosa", "isiXhosa", false),
    ("yo", "Yorùbá", "Yoruba", false),
    ("zu", "isiZulu", "isiZulu", false),
];

/// Idiomas escritos da direita para a esquerda.
pub fn rtl(tag: &str) -> bool {
    let t = tag.to_ascii_lowercase();
    let base = t.split('-').next().unwrap_or("");
    matches!(base, "ar" | "he" | "iw" | "fa" | "prs" | "ur" | "ug" | "sd" | "ku" | "ckb" | "ps" | "yi" | "dv") || t.starts_with("pa-arab")
}

/// Uma etiqueta do sistema no formato BCP 47: `pt_BR.UTF-8` vira `pt-BR`,
/// `ca_ES.UTF-8@valencia` vira `ca-ES-valencia`. `C` e `POSIX` não contam.
pub fn normalize(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('"');
    let (main, modifier) = match raw.split_once('@') {
        Some((m, x)) => (m, Some(x)),
        None => (raw, None),
    };
    let main = main.split('.').next().unwrap_or("").replace('_', "-");
    if main.is_empty() || main.eq_ignore_ascii_case("C") || main.eq_ignore_ascii_case("POSIX") {
        return None;
    }
    if !main.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || main.len() > 35 {
        return None;
    }
    Some(match modifier {
        Some(m) if !m.is_empty() && m.chars().all(|c| c.is_ascii_alphanumeric()) => format!("{main}-{m}"),
        _ => main,
    })
}

/// Os catálogos que servem a uma etiqueta, do mais específico ao mais geral.
/// `None` quando a etiqueta é o próprio pt-BR (o texto-fonte).
fn candidates(tag: &str) -> Option<Vec<String>> {
    let low = tag.to_ascii_lowercase();
    let parts: Vec<&str> = low.split('-').collect();
    let base = parts[0];
    let has = |p: &str| parts.iter().skip(1).any(|x| *x == p);
    if base == "pt" {
        // pt-BR e pt sozinho são o texto-fonte; o resto (Portugal, África) usa o pt-PT.
        return if parts.len() == 1 || has("br") { None } else { Some(vec!["pt-PT".into()]) };
    }
    let alias = match base {
        "zh" => Some(if has("hant") || has("tw") || has("hk") || has("mo") { "zh-Hant" } else { "zh-Hans" }),
        "iw" => Some("he"),
        "no" => Some("nb"),
        "in" => Some("id"),
        "tl" => Some("fil"),
        "ckb" => Some("ku"),
        "sr" if !has("latn") => Some("sr-Cyrl"),
        _ => None,
    };
    let mut out: Vec<String> = Vec::new();
    if let Some(a) = alias {
        out.push(a.into());
        if a == "sr-Cyrl" {
            out.push("sr-Latn".into());
        }
    }
    // Do mais longo ao mais curto: ca-ES-valencia, ca-ES, ca.
    let orig: Vec<&str> = tag.split('-').collect();
    for n in (1..=orig.len()).rev() {
        out.push(orig[..n].join("-"));
    }
    if base == "nn" {
        out.push("nb".into());
    }
    Some(out)
}

/// A cadeia de catálogos para a lista de idiomas da pessoa (a escolha dos
/// Ajustes primeiro, se houver). `has` diz se existe catálogo com a etiqueta
/// (sem diferenciar maiúsculas). Vazia quando o primeiro idioma é pt-BR: aí não
/// há nada a traduzir. Sem pt-BR no caminho, termina em inglês.
pub fn chain(prefs: &[String], has: &dyn Fn(&str) -> Option<&'static str>) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for p in prefs {
        let Some(tag) = normalize(p) else { continue };
        let Some(cands) = candidates(&tag) else { return out };
        for c in cands {
            if let Some(found) = has(&c) {
                if !out.contains(&found) {
                    out.push(found);
                }
            }
        }
        if out.last() == Some(&"pt-PT") {
            return out;
        }
    }
    if let Some(en) = has("en") {
        if !out.contains(&en) {
            out.push(en);
        }
    }
    out
}

/// A primeira etiqueta válida da lista: o idioma em que a Faísca responde e o
/// `lang` das páginas (datas e números seguem ela pelo `Intl`).
pub fn first(prefs: &[String]) -> String {
    prefs.iter().find_map(|p| normalize(p)).unwrap_or_else(|| "en".into())
}

/// Nome em inglês de uma etiqueta, para o prompt (`ca-ES` vira "Catalan").
pub fn english_name(tag: &str) -> Option<&'static str> {
    let low = tag.to_ascii_lowercase();
    if low == "pt" || low.starts_with("pt-br") {
        return Some("Brazilian Portuguese");
    }
    let cands = candidates(tag)?;
    cands.iter().find_map(|c| IDIOMAS.iter().find(|(t, ..)| t.eq_ignore_ascii_case(c)).map(|(_, _, en, _)| *en))
}

/// A lista de idiomas do sistema, em ordem de preferência. `OFICINA_IDIOMA`
/// (ex.: `de-DE,en-US`) troca a lista inteira: para testes, capturas e CI.
pub fn system_languages() -> Vec<String> {
    if let Some(list) = std::env::var("OFICINA_IDIOMA").ok().filter(|s| !s.trim().is_empty()) {
        return list.split(',').filter_map(normalize).collect();
    }
    #[cfg(windows)]
    {
        // GetUserPreferredUILanguages com MUI_LANGUAGE_NAME: "ca-ES\0es-ES\0\0".
        // A lista já traz o LIP e, depois dele, o idioma-base.
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserPreferredUILanguages(flags: u32, num: *mut u32, buf: *mut u16, len: *mut u32) -> i32;
        }
        const MUI_LANGUAGE_NAME: u32 = 0x8;
        let (mut num, mut len) = (0u32, 0u32);
        unsafe {
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut num, std::ptr::null_mut(), &mut len) != 0 && len > 0 {
                let mut buf = vec![0u16; len as usize];
                if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut num, buf.as_mut_ptr(), &mut len) != 0 {
                    return buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
                }
            }
        }
        Vec::new()
    }
    #[cfg(target_os = "macos")]
    {
        // AppleLanguages: ( "en-CA", "pt-BR" ). Uma consulta só, na primeira vez.
        let out = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let list: Vec<String> = text.split('"').skip(1).step_by(2).map(str::to_string).collect();
        if !list.is_empty() {
            return list;
        }
        posix_languages()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        posix_languages()
    }
}

/// `LANGUAGE` (lista com dois-pontos) e depois `LC_ALL`, `LC_MESSAGES`, `LANG`.
#[allow(dead_code)]
fn posix_languages() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        if let Some(n) = normalize(s) {
            if !out.contains(&n) {
                out.push(n);
            }
        }
    };
    let single = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    // LANGUAGE só vale com uma localidade definida (como no gettext).
    if single.as_deref().map(|s| normalize(s).is_some()).unwrap_or(false) {
        if let Ok(list) = std::env::var("LANGUAGE") {
            list.split(':').for_each(&mut push);
        }
    }
    if let Some(s) = single {
        push(&s);
    }
    out
}
