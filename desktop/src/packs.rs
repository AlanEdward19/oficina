//! Pacotes de ícones: pastas com imagens em `<dados>/icones/<pacote>/`.
//! O nome do arquivo é o nome do app (`code.png`, `spotify.svg`); a Dock troca
//! o ícone de quem tiver o mesmo nome. Serve pacote baixado ou feito à mão.

use std::collections::BTreeMap;
use std::path::Path;

/// Até quanto de cada imagem e quantas por pacote.
const MAX_FILE: u64 = 512 * 1024;
const MAX_FILES: usize = 800;

fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

/// Chave de busca: só letras e números, em minúsculas ("Visual Studio Code" → "visualstudiocode").
pub fn key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Nomes dos pacotes (as pastas), em ordem.
pub fn list(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    out.sort_by_key(|n| n.to_lowercase());
    out
}

/// Ícones de um pacote: chave → data URL. Nome com barra ou ".." não sai da pasta.
pub fn load(dir: &Path, name: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        return out;
    }
    let Ok(rd) = std::fs::read_dir(dir.join(name)) else { return out };
    let mut files: Vec<_> = rd.flatten().filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false)).collect();
    files.sort_by_key(|e| e.file_name());
    for e in files.into_iter().take(MAX_FILES) {
        let p = e.path();
        let (Some(stem), Some(ext)) = (p.file_stem().and_then(|s| s.to_str()), p.extension().and_then(|s| s.to_str())) else { continue };
        let Some(mime) = mime(&ext.to_lowercase()) else { continue };
        if e.metadata().map(|m| m.len() > MAX_FILE).unwrap_or(true) {
            continue;
        }
        let k = key(stem);
        if k.is_empty() || out.contains_key(&k) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&p) {
            out.insert(k, format!("data:{mime};base64,{}", crate::dock::base64(&bytes)));
        }
    }
    out
}

/// A galeria que vem com a Oficina (gerada por `scripts/galeria.py`): desenhos
/// próprios, um por tipo de app, vestidos de jeitos diferentes. Sem internet.
const GALLERY: &str = include_str!("../../core/ui/galeria.json");

/// Instala um pacote da galeria em `<dir>/<nome>/`: um SVG por app conhecido.
/// Devolve quantos ícones escreveu (0 = pacote que não existe).
pub fn install(dir: &Path, name: &str) -> usize {
    let Ok(g) = serde_json::from_str::<serde_json::Value>(GALLERY) else { return 0 };
    let Some(pack) = g["packs"].as_array().and_then(|l| l.iter().find(|p| p["name"] == name)) else { return 0 };
    let (Some(icons), Some(apps)) = (pack["icons"].as_object(), g["apps"].as_object()) else { return 0 };
    let folder = dir.join(name);
    if std::fs::create_dir_all(&folder).is_err() {
        return 0;
    }
    let mut n = 0;
    for (app, glyph) in apps {
        let Some(svg) = glyph.as_str().and_then(|g| icons.get(g)).and_then(|s| s.as_str()) else { continue };
        // Só letras e números: o nome do arquivo não sai da pasta.
        if app.is_empty() || key(app) != *app || !svg.starts_with("<svg") {
            continue;
        }
        if std::fs::write(folder.join(format!("{app}.svg")), svg).is_ok() {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-packs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn chave_do_nome() {
        assert_eq!(key("Visual Studio Code"), "visualstudiocode");
        assert_eq!(key("code"), "code");
        assert_eq!(key("Navegador-2"), "navegador2");
    }

    #[test]
    fn pacote_da_pasta() {
        let d = tmp("load");
        std::fs::create_dir_all(d.join("Neon")).unwrap();
        std::fs::create_dir_all(d.join("Outro")).unwrap();
        std::fs::write(d.join("Neon/Code.png"), [137, 80, 78, 71]).unwrap();
        std::fs::write(d.join("Neon/spotify.svg"), "<svg/>").unwrap();
        std::fs::write(d.join("Neon/leia-me.txt"), "não é ícone").unwrap();
        std::fs::write(d.join("Neon/grande.png"), vec![0u8; (MAX_FILE + 1) as usize]).unwrap();
        assert_eq!(list(&d), vec!["Neon", "Outro"]);
        let icons = load(&d, "Neon");
        assert_eq!(icons.keys().collect::<Vec<_>>(), vec!["code", "spotify"]);
        assert!(icons["spotify"].starts_with("data:image/svg+xml;base64,"));
        assert!(load(&d, "../Neon").is_empty());
        assert!(load(&d, "nao-existe").is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn galeria_instala_um_pacote() {
        let d = tmp("galeria");
        assert_eq!(install(&d, "Não existe"), 0);
        assert_eq!(install(&d, "../fora"), 0);
        let n = install(&d, "Pastel");
        assert!(n > 150, "instalou {n}");
        assert!(list(&d).contains(&"Pastel".to_string()));
        let icons = load(&d, "Pastel");
        assert_eq!(icons.len(), n);
        for app in ["code", "spotify", "explorer", "firefox", "safari", "finder"] {
            assert!(icons[app].starts_with("data:image/svg+xml;base64,"), "{app}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
