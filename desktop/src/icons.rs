//! Ícones dos apps guardados em disco. Tirar um ícone do Shell leva de 50 ms a
//! meio segundo; lido daqui, menos de um milissegundo. Um arquivo por app, com o
//! nome feito do caminho e da data dele (e do programa que o atalho abre): app
//! atualizado ganha outro nome, e o ícone é tirado de novo.

use crate::{dock, start};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Argumento da cópia do app que só prepara os ícones (ver `warm_apart`).
pub const WARM: &str = "--icones";

fn dir() -> Option<PathBuf> {
    let base = std::env::var_os(if cfg!(windows) { "LOCALAPPDATA" } else { "XDG_CACHE_HOME" }).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = base.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join(if cfg!(windows) { "Oficina" } else { "oficina" }).join("icones"))
}

/// FNV-1a: curto e sempre igual, de uma versão para outra do app.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn stamp(p: &Path) -> String {
    let Ok(m) = fs::metadata(p) else { return String::new() };
    let at = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    format!("{at}.{}", m.len())
}

fn name(path: &str, big: bool) -> String {
    let mut id = format!("1|{big}|{}", path.to_lowercase());
    if !path.starts_with(start::STORE) {
        id += &format!("|{}", stamp(Path::new(path)));
        if path.to_lowercase().ends_with(".lnk") {
            if let Some(t) = dock::target(path) {
                id += &format!("|{t}|{}", stamp(Path::new(&t)));
            }
        }
    }
    format!("{:016x}.png", hash(&id))
}

fn file(path: &str) -> Option<PathBuf> {
    Some(dir()?.join(name(path, dock::BIG_ICONS.load(Ordering::Relaxed))))
}

/// O ícone guardado, se houver. Um guardado sem compressão (versões antigas) é
/// comprimido e regravado na primeira leitura.
pub fn cached(path: &str) -> Option<Vec<u8>> {
    let f = file(path)?;
    let png = fs::read(&f).ok().filter(|b| b.starts_with(b"\x89PNG") && b.ends_with(b"IEND\xaeB`\x82"))?;
    match dock::repack(&png) {
        Some(small) => {
            save(&f, &small);
            Some(small)
        }
        None => Some(png),
    }
}

/// Grava ao lado e troca: ninguém lê um arquivo pela metade.
fn save(f: &Path, png: &[u8]) {
    let part = f.with_extension(format!("{}-{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
    let _ = fs::create_dir_all(f.parent().unwrap_or(f));
    if fs::write(&part, png).is_ok() && fs::rename(&part, f).is_err() {
        let _ = fs::remove_file(&part);
    }
}

/// Tira o ícone do Shell e guarda para a próxima vez.
pub fn fetch(path: &str) -> Option<Vec<u8>> {
    let png = dock::icon_png(path)?;
    if let Some(f) = file(path) {
        save(&f, &png);
    }
    Some(png)
}

/// Prepara os ícones de todos os apps num processo à parte, sem pressa: o Shell
/// guarda na memória de quem pede uma cópia grande de cada ícone, e assim ela vai
/// embora junto com o processo.
#[cfg(windows)]
pub fn warm_apart() {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW_BELOW_NORMAL: u32 = 0x0800_0000 | 0x4000;
    let Ok(exe) = std::env::current_exe() else { return };
    let size = if dock::BIG_ICONS.load(Ordering::Relaxed) { "grandes" } else { "normais" };
    let _ = std::process::Command::new(exe).args([WARM, size]).creation_flags(NO_WINDOW_BELOW_NORMAL).spawn();
}

/// O que esse processo à parte faz.
pub fn warm(big: bool) {
    dock::BIG_ICONS.store(big, Ordering::Relaxed);
    dock::com_init();
    for a in start::apps() {
        if cached(&a.path).is_none() {
            fetch(&a.path);
        }
    }
    prune();
}

/// Ícones de apps que mudaram ou saíram: depois de 60 dias o arquivo é apagado
/// (o de um app em uso é tirado de novo, e só isso).
fn prune() {
    let old = SystemTime::now() - Duration::from_secs(60 * 86_400);
    for e in dir().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < old) {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_muda_com_o_app_e_com_o_tamanho() {
        let f = std::env::temp_dir().join(format!("oficina-icone-{}.exe", std::process::id()));
        fs::write(&f, b"um").unwrap();
        let p = f.to_string_lossy().into_owned();
        let first = name(&p, false);
        if cfg!(windows) {
            assert_eq!(first, name(&p.to_uppercase(), false), "o Windows não liga para maiúsculas");
        }
        assert_ne!(first, name(&p, true));
        fs::write(&f, b"atualizado").unwrap();
        assert_ne!(first, name(&p, false), "app atualizado, ícone novo");
        let _ = fs::remove_file(&f);
        assert_eq!(name(r"shell:AppsFolder\A_b!App", false), name(r"shell:AppsFolder\A_b!App", false));
    }
}
