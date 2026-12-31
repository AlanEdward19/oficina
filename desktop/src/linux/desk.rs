//! O que os menus próprios da Dock pedem ao sistema no Linux: arquivos
//! recentes, volume, energia, ajustes, o nome de quem usa e os ícones dos apps.
//! Cada coisa só roda quando a pessoa abre o menu ou clica: nada fica medindo.

use super::pure;
use std::{path::PathBuf, process::Command};

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Roda um programa e espera numa thread à parte: sem processo zumbi e sem
/// travar a Dock. Falso se o programa nem existe.
fn fire(cmd: &[String]) -> bool {
    let Some((first, rest)) = cmd.split_first() else { return false };
    match Command::new(first).args(rest).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

/// A saída de um programa curto (em inglês, para ler sem depender do idioma).
fn output(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).env("LC_ALL", "C").output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Os últimos arquivos abertos que ainda existem.
pub fn recent(n: usize) -> Vec<(String, String)> {
    let xdg = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let Some(file) = xdg.or_else(|| home().map(|h| h.join(".local/share"))).map(|d| d.join("recently-used.xbel")) else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    pure::xbel_recent(&text)
        .into_iter()
        .filter(|p| std::path::Path::new(p).is_file())
        .take(n)
        .map(|p| (std::path::Path::new(&p).file_name().unwrap_or_default().to_string_lossy().into_owned(), p))
        .collect()
}

/// Volume (0 a 1) e mudo da saída padrão, pelo `pactl` (PulseAudio ou PipeWire).
pub fn volume() -> Option<(f32, bool)> {
    let v = output("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?;
    let m = output("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])?;
    Some((pure::pactl_volume(&v)?, pure::pactl_mute(&m)?))
}

pub fn set_volume(level: f32) {
    if level.is_finite() {
        let pct = format!("{}%", (level.clamp(0.0, 1.0) * 100.0).round());
        fire(&["pactl".into(), "set-sink-volume".into(), "@DEFAULT_SINK@".into(), pct]);
    }
}

pub fn set_mute(on: bool) {
    fire(&["pactl".into(), "set-sink-mute".into(), "@DEFAULT_SINK@".into(), if on { "1" } else { "0" }.into()]);
}

/// Bloquear, suspender, sair, reiniciar ou desligar: o primeiro jeito que existir.
pub fn power(what: &str) {
    let session = std::env::var("XDG_SESSION_ID").unwrap_or_default();
    for cmd in pure::power_commands(what, &session) {
        if fire(&cmd) {
            return;
        }
    }
}

/// Abre os ajustes do sistema que a Dock pede com um endereço do Windows.
/// Falso se o endereço não é de ajustes.
pub fn settings(uri: &str) -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let Some(cmd) = pure::settings_command(uri, &desktop) else { return false };
    if !fire(&cmd) {
        fire(&["gnome-control-center".into()]);
    }
    true
}

/// O nome de quem usa ("Maria Silva"), ou o da conta.
pub fn user() -> String {
    let login = std::env::var("USER").unwrap_or_default();
    std::fs::read_to_string("/etc/passwd").ok().and_then(|p| pure::gecos_name(&p, &login)).unwrap_or(login)
}

fn app_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/share/applications"), PathBuf::from("/var/lib/flatpak/exports/share/applications"), PathBuf::from("/var/lib/snapd/desktop/applications")];
    if let Some(h) = home() {
        dirs.push(h.join(".local/share/applications"));
    }
    dirs
}

/// O `.desktop` de um programa aberto (pelo nome do executável).
fn desktop_for(exe: &str) -> Option<PathBuf> {
    for dir in app_dirs() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            let exec = text.lines().find_map(|l| l.strip_prefix("Exec=")).and_then(pure::exec_program);
            if exec.is_some_and(|t| pure::same_app(&t, exe)) {
                return Some(p);
            }
        }
    }
    None
}

/// Miniatura de uma imagem do disco (as capturas de tela), em PNG, pelo GdkPixbuf
/// que já vem com o GTK.
pub fn thumb_png(path: &str, max: i32) -> Option<Vec<u8>> {
    let pb = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, max, max, true).ok()?;
    pb.save_to_bufferv("png", &[]).ok()
}

/// O ícone do app em PNG, do tema: pelo `.desktop` fixado ou, para um app
/// aberto, pelo `.desktop` do executável dele.
pub fn icon_png(path: &str) -> Option<Vec<u8>> {
    let desktop = if path.ends_with(".desktop") { Some(PathBuf::from(path)) } else { desktop_for(path) };
    let name = pure::desktop_icon(&std::fs::read_to_string(desktop?).ok()?)?;
    let mut bases = Vec::new();
    if let Some(h) = home() {
        bases.push(h.join(".local/share/icons").to_string_lossy().into_owned());
    }
    bases.extend(["/usr/share/icons", "/var/lib/flatpak/exports/share/icons"].map(String::from));
    pure::icon_candidates(&name, &bases).into_iter().find_map(|f| std::fs::read(f).ok().filter(|b| b.starts_with(b"\x89PNG")))
}
