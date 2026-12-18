//! Pilhas de pastas, como na Dock do macOS: uma pasta na Dock que abre em
//! leque, grade ou lista. A página pede o conteúdo só quando a pilha abre (ou
//! uma vez, para desenhar o rosto "pilha"); nada fica olhando a pasta.

use serde::Serialize;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Item {
    pub name: String,
    pub path: String,
    pub dir: bool,
    #[serde(skip)]
    pub mtime: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    /// Mais novos primeiro (data de modificação).
    Data,
    Nome,
    /// Pastas primeiro, depois pela extensão.
    Tipo,
}

impl Sort {
    pub fn parse(s: &str) -> Sort {
        match s {
            "nome" => Sort::Nome,
            "tipo" => Sort::Tipo,
            _ => Sort::Data,
        }
    }
}

/// Compara nomes como uma pessoa: sem maiúsculas e com números pelo valor
/// ("foto 2" antes de "foto 10").
pub fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.next_if(|c| c.is_ascii_digit()) {
                    n.push(c);
                }
                let mut m = String::new();
                while let Some(d) = y.next_if(|d| d.is_ascii_digit()) {
                    m.push(d);
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

fn ext(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn sort(items: &mut [Item], how: Sort) {
    match how {
        Sort::Data => items.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| natural(&a.name, &b.name))),
        Sort::Nome => items.sort_by(|a, b| natural(&a.name, &b.name)),
        Sort::Tipo => items.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| ext(&a.name).cmp(&ext(&b.name))).then_with(|| natural(&a.name, &b.name))),
    }
}

/// O que a página recebe: a pasta, os primeiros `n` itens e quantos são ao todo.
#[derive(Debug, Serialize)]
pub struct Listing {
    pub path: String,
    pub name: String,
    pub items: Vec<Item>,
    pub total: usize,
}

pub fn list(dir: &Path, how: Sort, n: usize) -> Option<Listing> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut items: Vec<Item> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !crate::system::listed(&name) {
                return None;
            }
            let meta = e.metadata().ok()?;
            let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            Some(Item { name, path: e.path().to_string_lossy().into_owned(), dir: meta.is_dir(), mtime })
        })
        .collect();
    let total = items.len();
    sort(&mut items, how);
    items.truncate(n);
    let name = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| dir.to_string_lossy().into_owned());
    Some(Listing { path: dir.to_string_lossy().into_owned(), name, items, total })
}

/// A pasta pedida é uma das pilhas da Dock, ou fica dentro de uma (navegar
/// pelas subpastas na grade e na lista). Nada fora delas é listado.
pub fn allowed(path: &Path, stacks: &[PathBuf]) -> bool {
    let norm = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    let p = norm(path);
    !path.components().any(|c| matches!(c, std::path::Component::ParentDir)) && stacks.iter().any(|s| p.starts_with(&norm(s)))
}

/// As pilhas que o `look` da Dock tem (`stacks: [{path, …}]`).
pub fn of_look(look: &serde_json::Value) -> Vec<PathBuf> {
    look.get("stacks").and_then(|s| s.as_array()).into_iter().flatten().filter_map(|s| s.get("path")?.as_str().map(PathBuf::from)).collect()
}

/// No Linux, as pastas do usuário vêm de `~/.config/user-dirs.dirs`
/// (`XDG_DOWNLOAD_DIR="$HOME/Downloads"`).
#[cfg_attr(windows, allow(dead_code))]
pub fn xdg_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let line = text.lines().map(str::trim).find(|l| l.starts_with(key) && l[key.len()..].trim_start().starts_with('='))?;
    let v = line.split_once('=')?.1.trim().trim_matches('"');
    let v = v.strip_prefix("$HOME").map(|r| home.join(r.trim_start_matches('/'))).unwrap_or_else(|| PathBuf::from(v));
    (v != home).then_some(v)
}

/// As pastas que a Dock sugere para virar pilha.
pub fn known() -> Vec<(&'static str, PathBuf)> {
    let names = [("downloads", "Downloads"), ("documentos", "Documents"), ("imagens", "Pictures"), ("area", "Desktop"), ("musicas", "Music"), ("videos", "Videos")];
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath};
        let ids = [FOLDERID_Downloads, FOLDERID_Documents, FOLDERID_Pictures, FOLDERID_Desktop, FOLDERID_Music, FOLDERID_Videos];
        names
            .iter()
            .zip(ids.iter())
            .filter_map(|((k, _), id)| {
                let mut p: *mut u16 = std::ptr::null_mut();
                // SAFETY: o Windows aloca o texto; liberado com CoTaskMemFree.
                unsafe {
                    if SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) != 0 || p.is_null() {
                        return None;
                    }
                    let len = (0..).take_while(|&i| *p.add(i) != 0).count();
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                    windows_sys::Win32::System::Com::CoTaskMemFree(p as _);
                    Some((*k, PathBuf::from(s)))
                }
            })
            .filter(|(_, p)| p.is_dir())
            .collect()
    }
    #[cfg(not(windows))]
    {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
        let dirs = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
        let keys = ["XDG_DOWNLOAD_DIR", "XDG_DOCUMENTS_DIR", "XDG_PICTURES_DIR", "XDG_DESKTOP_DIR", "XDG_MUSIC_DIR", "XDG_VIDEOS_DIR"];
        names.iter().zip(keys).map(|((k, d), key)| (*k, xdg_dir(&dirs, key, &home).unwrap_or_else(|| home.join(d)))).filter(|(_, p)| p.is_dir()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(name: &str, dir: bool, mtime: u64) -> Item {
        Item { name: name.into(), path: format!("/x/{name}"), dir, mtime }
    }
    fn names(v: &[Item]) -> Vec<&str> {
        v.iter().map(|i| i.name.as_str()).collect()
    }

    #[test]
    fn nomes_como_gente() {
        assert_eq!(natural("foto 2.png", "foto 10.png"), Ordering::Less);
        assert_eq!(natural("Banana", "abacaxi"), Ordering::Greater);
        assert_eq!(natural("a", "A"), Ordering::Equal);
        assert_eq!(natural("v007", "v7"), Ordering::Equal);
        assert_eq!(natural("x", "x1"), Ordering::Less);
    }

    #[test]
    fn ordens_da_pilha() {
        let base = vec![it("b.txt", false, 30), it("Fotos", true, 10), it("a 10.png", false, 20), it("a 9.png", false, 40)];
        let mut v = base.clone();
        sort(&mut v, Sort::Data);
        assert_eq!(names(&v), ["a 9.png", "b.txt", "a 10.png", "Fotos"]);
        let mut v = base.clone();
        sort(&mut v, Sort::Nome);
        assert_eq!(names(&v), ["a 9.png", "a 10.png", "b.txt", "Fotos"]);
        let mut v = base;
        sort(&mut v, Sort::Tipo);
        assert_eq!(names(&v), ["Fotos", "a 9.png", "a 10.png", "b.txt"]);
        assert_eq!(Sort::parse("nome"), Sort::Nome);
        assert_eq!(Sort::parse("?"), Sort::Data);
    }

    #[test]
    fn so_dentro_das_pilhas() {
        let stacks = [PathBuf::from("/home/x/Documentos")];
        assert!(allowed(Path::new("/home/x/Documentos"), &stacks));
        assert!(allowed(Path::new("/home/x/Documentos/Notas"), &stacks));
        assert!(!allowed(Path::new("/home/x/Documentos2"), &stacks));
        assert!(!allowed(Path::new("/home/x/Documentos/../.ssh"), &stacks));
        assert!(!allowed(Path::new("/etc"), &stacks));
        assert!(!allowed(Path::new("/home/x/Documentos"), &[]));
        let look = serde_json::json!({"stacks": [{"path": "/a"}, {"nada": 1}, {"path": "/b"}]});
        assert_eq!(of_look(&look), [PathBuf::from("/a"), PathBuf::from("/b")]);
    }

    #[test]
    fn pastas_do_linux() {
        let home = Path::new("/home/x");
        let text = "# comentário\nXDG_DOWNLOAD_DIR=\"$HOME/Baixados\"\nXDG_MUSIC_DIR=\"/mnt/musica\"\nXDG_VIDEOS_DIR=\"$HOME/\"\n";
        assert_eq!(xdg_dir(text, "XDG_DOWNLOAD_DIR", home), Some(PathBuf::from("/home/x/Baixados")));
        assert_eq!(xdg_dir(text, "XDG_MUSIC_DIR", home), Some(PathBuf::from("/mnt/musica")));
        // Apontar para a própria pasta pessoal é o jeito de "desligar" uma pasta.
        assert_eq!(xdg_dir(text, "XDG_VIDEOS_DIR", home), None);
        assert_eq!(xdg_dir(text, "XDG_DOCUMENTS_DIR", home), None);
    }

    #[test]
    fn lista_uma_pasta_de_verdade() {
        let dir = std::env::temp_dir().join(format!("oficina-pilha-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Sub")).unwrap();
        for f in ["nota 2.txt", "nota 10.txt", ".oculto", "baixando.crdownload"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let l = list(&dir, Sort::Nome, 2).unwrap();
        assert_eq!(l.total, 3);
        assert_eq!(names(&l.items), ["nota 2.txt", "nota 10.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
