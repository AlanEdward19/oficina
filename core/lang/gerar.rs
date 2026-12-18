// Monta os catálogos na compilação. Incluído pelo `build.rs` do núcleo e do app
// de desktop: cada um acha as chaves que usa no próprio código e embute, por
// idioma, só as traduções dessas chaves, compactadas com deflate.
//
// Formato embutido: `KEYS` (as chaves em pt-BR, em ordem) e, por idioma, os
// valores na mesma ordem separados por `\0` (vazio = sem tradução).

#[allow(dead_code)]
mod gerar {
    use std::{collections::BTreeSet, fs, path::Path};

    /// Lê um catálogo `{"texto em pt-BR": "tradução", …}`. Só strings; o resto é erro.
    pub fn parse_catalog(src: &str) -> Result<Vec<(String, String)>, String> {
        let b: Vec<char> = src.chars().collect();
        let mut i = 0;
        let ws = |i: &mut usize| {
            while *i < b.len() && b[*i].is_whitespace() {
                *i += 1;
            }
        };
        let string = |i: &mut usize| -> Result<String, String> {
            if b.get(*i) != Some(&'"') {
                return Err(format!("esperava \" na posição {i}"));
            }
            *i += 1;
            let mut s = String::new();
            loop {
                let c = *b.get(*i).ok_or("texto sem fim")?;
                *i += 1;
                match c {
                    '"' => return Ok(s),
                    '\\' => {
                        let e = *b.get(*i).ok_or("escape sem fim")?;
                        *i += 1;
                        match e {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            'b' => s.push('\u{8}'),
                            'f' => s.push('\u{c}'),
                            '/' => s.push('/'),
                            '\\' => s.push('\\'),
                            '"' => s.push('"'),
                            'u' => {
                                let hex: String = b.get(*i..*i + 4).ok_or("\\u curto")?.iter().collect();
                                *i += 4;
                                let mut code = u32::from_str_radix(&hex, 16).map_err(|e| e.to_string())?;
                                if (0xD800..0xDC00).contains(&code) && b.get(*i) == Some(&'\\') && b.get(*i + 1) == Some(&'u') {
                                    let lo: String = b.get(*i + 2..*i + 6).ok_or("\\u curto")?.iter().collect();
                                    let lo = u32::from_str_radix(&lo, 16).map_err(|e| e.to_string())?;
                                    *i += 6;
                                    code = 0x10000 + ((code - 0xD800) << 10) + (lo - 0xDC00);
                                }
                                s.push(char::from_u32(code).ok_or("\\u inválido")?);
                            }
                            x => return Err(format!("escape \\{x} desconhecido")),
                        }
                    }
                    c => s.push(c),
                }
            }
        };
        let mut out = Vec::new();
        ws(&mut i);
        if b.get(i) != Some(&'{') {
            return Err("o catálogo é um objeto {…}".into());
        }
        i += 1;
        ws(&mut i);
        if b.get(i) == Some(&'}') {
            return Ok(out);
        }
        loop {
            ws(&mut i);
            let k = string(&mut i)?;
            ws(&mut i);
            if b.get(i) != Some(&':') {
                return Err(format!("esperava : depois de {k:?}"));
            }
            i += 1;
            ws(&mut i);
            let v = string(&mut i)?;
            out.push((k, v));
            ws(&mut i);
            match b.get(i) {
                Some(',') => i += 1,
                Some('}') => return Ok(out),
                _ => return Err(format!("esperava , ou }} depois de {:?}", out.last().map(|p: &(String, String)| &p.1))),
            }
        }
    }

    /// O texto de um literal entre aspas duplas (JS ou Rust) que começa em `b[i]`.
    fn literal(b: &[char], i: usize) -> Option<String> {
        literal_at(b, i).map(|(s, _)| s)
    }

    /// Como `literal`, com a posição logo depois da aspa final.
    fn literal_at(b: &[char], mut i: usize) -> Option<(String, usize)> {
        if b.get(i) != Some(&'"') {
            return None;
        }
        i += 1;
        let mut s = String::new();
        loop {
            let c = *b.get(i)?;
            i += 1;
            match c {
                '"' => return Some((s, i)),
                '\n' => return None,
                '\\' => {
                    let e = *b.get(i)?;
                    i += 1;
                    match e {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        '0' => s.push('\0'),
                        'u' if b.get(i) == Some(&'{') => {
                            let end = (i..b.len()).find(|j| b[*j] == '}')?;
                            let hex: String = b[i + 1..end].iter().collect();
                            s.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                            i = end + 1;
                        }
                        'u' => {
                            let hex: String = b.get(i..i + 4)?.iter().collect();
                            s.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                            i += 4;
                        }
                        '\n' => {
                            // Rust: barra no fim da linha junta com a próxima, sem os espaços.
                            while b.get(i).map(|c| c.is_whitespace()).unwrap_or(false) {
                                i += 1;
                            }
                        }
                        x => s.push(x),
                    }
                }
                c => s.push(c),
            }
        }
    }

    /// As chaves de `t("…")`, `tr("…")` etc. num código-fonte: o primeiro
    /// argumento, quando é um literal entre aspas duplas.
    pub fn scan_calls(src: &str, names: &[&str], out: &mut BTreeSet<String>) {
        let b: Vec<char> = src.chars().collect();
        for name in names {
            let n: Vec<char> = name.chars().collect();
            let mut i = 0;
            while i + n.len() < b.len() {
                if b[i..i + n.len()] == n[..] && b[i + n.len()] == '(' {
                    let before = if i == 0 { ' ' } else { b[i - 1] };
                    // Linhas de comentário não contam (exemplos na documentação).
                    let line_start = b[..i].iter().rposition(|c| *c == '\n').map_or(0, |p| p + 1);
                    let head: String = b[line_start..i].iter().collect();
                    let head = head.trim_start();
                    let comment = head.starts_with("//") || head.starts_with("/*") || head.starts_with('*');
                    if !comment && !(before.is_alphanumeric() || before == '_' || before == '$' || before == '.') {
                        let mut j = i + n.len() + 1;
                        if *name == "tn" {
                            // tn(n, "1 afazer", "{0} afazeres"): as duas formas depois do número.
                            let mut depth = 0i32;
                            while j < b.len() && !(depth == 0 && b[j] == ',') {
                                match b[j] {
                                    '(' | '[' | '{' => depth += 1,
                                    ')' | ']' | '}' => depth -= 1,
                                    _ => {}
                                }
                                if depth < 0 {
                                    break;
                                }
                                j += 1;
                            }
                            j += 1;
                            for _ in 0..2 {
                                while j < b.len() && b[j].is_whitespace() {
                                    j += 1;
                                }
                                let Some((k, end)) = literal_at(&b, j) else { break };
                                j = end;
                                while j < b.len() && (b[j].is_whitespace() || b[j] == ',') {
                                    j += 1;
                                }
                                out.insert(k);
                            }
                            i += 1;
                            continue;
                        }
                        while j < b.len() && b[j].is_whitespace() {
                            j += 1;
                        }
                        if let Some(k) = literal(&b, j) {
                            out.insert(k);
                        }
                    }
                }
                i += 1;
            }
        }
    }

    /// Textos estáticos do HTML marcados com `data-t`: sem valor, o texto do
    /// elemento; com valor, os atributos listados (`data-t="placeholder title"`).
    pub fn scan_static(html: &str, out: &mut BTreeSet<String>) {
        let mut rest = html;
        while let Some(p) = rest.find(" data-t") {
            // Só o atributo data-t (não data-tip, data-tray, data-theme…).
            if !matches!(rest[p + 7..].chars().next(), Some('=' | '>' | ' ' | '/')) {
                rest = &rest[p + 7..];
                continue;
            }
            let tag_start = rest[..p].rfind('<').unwrap_or(0);
            let tag_end = p + rest[p..].find('>').unwrap_or(rest.len() - p - 1);
            let tag = &rest[tag_start..tag_end];
            let after = &rest[p + 7..];
            let attrs: Vec<&str> = if let Some(v) = after.strip_prefix("=\"") {
                v[..v.find('"').unwrap_or(0)].split_whitespace().collect()
            } else {
                Vec::new()
            };
            if attrs.is_empty() {
                let body = &rest[tag_end + 1..];
                let text = body[..body.find('<').unwrap_or(0)].trim();
                if !text.is_empty() {
                    out.insert(unescape_html(text));
                }
            }
            for a in attrs {
                let pat = format!(" {a}=\"");
                if let Some(q) = tag.find(&pat) {
                    let v = &tag[q + pat.len()..];
                    out.insert(unescape_html(&v[..v.find('"').unwrap_or(0)]));
                }
            }
            rest = &rest[tag_end.max(p + 7)..];
        }
    }

    fn unescape_html(s: &str) -> String {
        s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    }

    /// Os scripts locais que uma página carrega (`<script src="app.js">`).
    pub fn page_scripts(html: &str) -> Vec<String> {
        html.split("<script src=\"").skip(1).filter_map(|s| s.split('"').next()).map(str::to_string).collect()
    }

    /// Todos os `.rs` de uma pasta, recursivamente.
    pub fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                rust_files(&p, out);
            } else if p.extension().map(|e| e == "rs").unwrap_or(false) {
                out.push(p);
            }
        }
    }

    /// Os catálogos de `core/lang/*.json`: (etiqueta, pares).
    pub fn catalogs(dir: &Path) -> Vec<(String, Vec<(String, String)>)> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(dir) else { return out };
        let mut paths: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "json").unwrap_or(false)).collect();
        paths.sort();
        for p in paths {
            println!("cargo:rerun-if-changed={}", p.display());
            let tag = p.file_stem().unwrap().to_string_lossy().into_owned();
            let src = fs::read_to_string(&p).unwrap_or_default();
            match parse_catalog(&src) {
                Ok(pairs) => out.push((tag, pairs)),
                Err(e) => panic!("catálogo {} inválido: {e}", p.display()),
            }
        }
        out
    }

    /// Escreve `idiomas.rs` em `OUT_DIR`: `KEYS`, `CATALOGS` e, se houver, `PAGES`.
    pub fn write(out_dir: &Path, keys: &BTreeSet<String>, catalogs: &[(String, Vec<(String, String)>)], pages: &[(String, BTreeSet<String>)]) {
        let keys: Vec<&String> = keys.iter().collect();
        let mut rs = String::new();
        rs.push_str(&format!("pub static KEYS: [&str; {}] = [\n", keys.len()));
        for k in &keys {
            rs.push_str(&format!("    {k:?},\n"));
        }
        rs.push_str("];\n");
        rs.push_str("pub static CATALOGS: &[(&str, &[u8])] = &[\n");
        let mut raw_total = 0usize;
        let mut packed_total = 0usize;
        for (tag, pairs) in catalogs {
            let map: std::collections::HashMap<&str, &str> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let mut blob = String::new();
            let mut any = false;
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    blob.push('\0');
                }
                if let Some(v) = map.get(k.as_str()).filter(|v| !v.is_empty()) {
                    blob.push_str(v);
                    any = true;
                }
            }
            if !any {
                continue;
            }
            let packed = miniz_oxide::deflate::compress_to_vec(blob.as_bytes(), 10);
            raw_total += blob.len();
            packed_total += packed.len();
            let file = out_dir.join(format!("lang-{tag}.bin"));
            fs::write(&file, &packed).unwrap();
            rs.push_str(&format!("    ({tag:?}, include_bytes!({:?})),\n", file.display().to_string()));
        }
        rs.push_str("];\n");
        if !pages.is_empty() {
            let index: std::collections::HashMap<&str, usize> = keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
            rs.push_str("pub static PAGES: &[(&str, &[u16])] = &[\n");
            for (page, set) in pages {
                let ids: Vec<String> = set.iter().filter_map(|k| index.get(k.as_str())).map(|i| i.to_string()).collect();
                rs.push_str(&format!("    ({page:?}, &[{}]),\n", ids.join(",")));
            }
            rs.push_str("];\n");
        }
        rs.push_str(&format!("// {} chaves; catálogos: {raw_total} bytes, {packed_total} compactados.\n", keys.len()));
        fs::write(out_dir.join("idiomas.rs"), rs).unwrap();
    }
}
