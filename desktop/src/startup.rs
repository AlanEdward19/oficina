//! "Abrir ao iniciar" no menu de um app da Dock (o "Abrir ao Iniciar Sessão" do macOS).
//!
//! Windows: atalho `.lnk` vai copiado para a pasta Inicializar; programa e app
//! da Loja ganham uma entrada em `HKCU\…\Run`. Conta como ligado qualquer um dos
//! dois que aponte para o mesmo programa, inclusive o que o próprio app criou;
//! desligar tira todos eles (como o Gerenciador de Tarefas faz).
//! Linux: o `.desktop` do app vai copiado para `~/.config/autostart`.

use std::path::{Path, PathBuf};

/// O comando que a entrada do Run roda.
pub fn command(path: &str) -> String {
    if path.starts_with(crate::start::STORE) {
        format!("explorer.exe \"{path}\"")
    } else {
        format!("\"{path}\"")
    }
}

/// Uma entrada do Run (ou um atalho do Inicializar) aponta para este programa?
/// `exe` vem em minúsculas, como o `dock::target` devolve.
pub fn mentions(data: &str, exe: &str) -> bool {
    let norm = |s: &str| s.to_lowercase().replace('/', "\\");
    !exe.is_empty() && norm(data).contains(&norm(exe))
}

/// O nome da entrada no Run: o do app, sem o que o registro não aceita.
pub fn value_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control() && *c != '\\').take(60).collect();
    format!("{} (Oficina)", if n.trim().is_empty() { "App" } else { n.trim() })
}

/// O `.desktop` em autostart está ligado (não escondido nem desligado no GNOME).
#[cfg_attr(windows, allow(dead_code))]
pub fn desktop_on(text: &str) -> bool {
    !text.lines().any(|l| {
        let l = l.trim().to_lowercase().replace(' ', "");
        l == "hidden=true" || l == "x-gnome-autostart-enabled=false"
    })
}

fn startup_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|c| c.join("autostart"))
    }
}

/// `path` é o que está fixado na Dock; `exe`, para onde ele aponta (minúsculas).
pub fn is_on(path: &str, exe: &str) -> bool {
    let Some(dir) = startup_dir() else { return false };
    #[cfg(windows)]
    {
        if run::values().iter().any(|(_, d)| mentions(d, exe) || mentions(d, path)) {
            return true;
        }
        links(&dir).iter().any(|(_, t)| mentions(t, exe))
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        let f = dir.join(Path::new(path).file_name().unwrap_or_default());
        std::fs::read_to_string(f).is_ok_and(|t| desktop_on(&t))
    }
}

pub fn set(path: &str, exe: &str, name: &str, on: bool) {
    let Some(dir) = startup_dir() else { return };
    let file = Path::new(path).file_name().map(|f| dir.join(f));
    #[cfg(windows)]
    {
        if on {
            let lnk = path.to_lowercase().ends_with(".lnk");
            match file {
                Some(f) if lnk => {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::copy(path, f);
                }
                _ => run::set(&value_name(name), &command(path)),
            }
        } else {
            for (v, d) in run::values() {
                if mentions(&d, exe) || mentions(&d, path) {
                    run::delete(&v);
                }
            }
            for (f, t) in links(&dir) {
                if mentions(&t, exe) {
                    let _ = std::fs::remove_file(f);
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, name);
        let Some(f) = file else { return };
        if on {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::copy(path, f);
        } else {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// Os atalhos da pasta Inicializar e para onde cada um aponta.
#[cfg(windows)]
fn links(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|p| {
            let t = crate::dock::lnk_target(&std::fs::read(&p).ok()?).map(|t| crate::dock::expand_env(&t))?;
            Some((p, t))
        })
        .collect()
}

#[cfg(windows)]
mod run {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegEnumValueW, RegOpenKeyExW, RegSetValueExW,
    };

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open(access: u32) -> Option<HKEY> {
        let key: Vec<u16> = RUN.encode_utf16().collect();
        let mut h: HKEY = std::ptr::null_mut();
        // SAFETY: nome terminado em zero; a chave é fechada por quem pediu.
        (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, access, &mut h) } == ERROR_SUCCESS).then_some(h)
    }

    /// Nome e texto de cada entrada (só as de texto).
    pub fn values() -> Vec<(String, String)> {
        let Some(h) = open(KEY_READ) else { return Vec::new() };
        let mut out = Vec::new();
        for i in 0.. {
            let mut name = [0u16; 260];
            let mut data = [0u16; 2048];
            let (mut nl, mut dl, mut kind) = (name.len() as u32, (data.len() * 2) as u32, 0u32);
            // SAFETY: buffers com os tamanhos informados.
            let r = unsafe { RegEnumValueW(h, i, name.as_mut_ptr(), &mut nl, std::ptr::null(), &mut kind, data.as_mut_ptr() as *mut u8, &mut dl) };
            if r != ERROR_SUCCESS {
                // Valor grande demais pula; fim da lista para.
                if r == windows_sys::Win32::Foundation::ERROR_MORE_DATA {
                    continue;
                }
                break;
            }
            if kind == REG_SZ || kind == windows_sys::Win32::System::Registry::REG_EXPAND_SZ {
                let d = &data[..(dl as usize / 2).min(data.len())];
                let d: Vec<u16> = d.iter().copied().take_while(|c| *c != 0).collect();
                out.push((String::from_utf16_lossy(&name[..nl as usize]), String::from_utf16_lossy(&d)));
            }
        }
        // SAFETY: aberta acima.
        unsafe { RegCloseKey(h) };
        out
    }

    pub fn set(name: &str, data: &str) {
        let Some(h) = open(KEY_SET_VALUE) else { return };
        let (n, d) = (wide(name), wide(data));
        // SAFETY: texto terminado em zero, tamanho em bytes contando o zero.
        unsafe {
            RegSetValueExW(h, n.as_ptr(), 0, REG_SZ, d.as_ptr() as *const u8, (d.len() * 2) as u32);
            RegCloseKey(h);
        }
    }

    pub fn delete(name: &str) {
        let Some(h) = open(KEY_SET_VALUE) else { return };
        let n = wide(name);
        // SAFETY: nome terminado em zero.
        unsafe {
            RegDeleteValueW(h, n.as_ptr());
            RegCloseKey(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comando_e_nome() {
        assert_eq!(command(r"C:\Apps\Foo\foo.exe"), r#""C:\Apps\Foo\foo.exe""#);
        assert_eq!(command(r"shell:AppsFolder\Spotify.Spotify!App"), r#"explorer.exe "shell:AppsFolder\Spotify.Spotify!App""#);
        assert_eq!(value_name("Discord"), "Discord (Oficina)");
        assert_eq!(value_name("  \n"), "App (Oficina)");
        assert_eq!(value_name(r"a\b"), "ab (Oficina)");
    }

    #[test]
    fn entrada_aponta_para_o_programa() {
        let exe = r"c:\users\x\appdata\local\discord\update.exe";
        assert!(mentions(r#""C:\Users\X\AppData\Local\Discord\Update.exe" --processStart Discord.exe"#, exe));
        assert!(mentions("C:/Users/X/AppData/Local/Discord/Update.exe", exe));
        assert!(!mentions(r#""C:\Program Files\Outro\outro.exe""#, exe));
        assert!(!mentions("qualquer coisa", ""));
    }

    #[test]
    fn autostart_do_linux() {
        assert!(desktop_on("[Desktop Entry]\nExec=foo\n"));
        assert!(!desktop_on("[Desktop Entry]\nHidden=true\n"));
        assert!(!desktop_on("[Desktop Entry]\nX-GNOME-Autostart-enabled = false\n"));
    }
}
