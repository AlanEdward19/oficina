//! O que o menu Iniciar da Faísca mostra: apps (inclusive os da Loja), arquivos
//! abertos há pouco, quem está usando e os botões de energia. Nada disto sai do
//! computador nem chega à Faísca.

use crate::dock::{self, App};
#[cfg(not(target_os = "linux"))]
use std::path::PathBuf;

/// Prefixo do caminho de um app da Loja na pasta virtual de apps do Shell.
pub const STORE: &str = r"shell:AppsFolder\";

/// Os programas do Menu Iniciar mais os apps da Loja, em ordem alfabética.
pub fn apps() -> Vec<App> {
    let mut out = dock::installed();
    let have: std::collections::HashSet<String> = out.iter().map(|a| a.name.to_lowercase()).collect();
    out.extend(store_apps().into_iter().filter(|a| !have.contains(&a.name.to_lowercase())));
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// A família de um app da Loja ("Microsoft.WindowsCalculator_8wekyb3d8bbwe"),
/// pelo caminho na pasta de apps. Nas comparações ela faz as vezes do executável.
pub fn family(path: &str) -> Option<String> {
    let id = path.strip_prefix(STORE)?;
    id.split_once('!').map(|(f, _)| format!("pkg:{}", f.to_lowercase()))
}

/// O executável aberto é deste app? `target` é um caminho em minúsculas ou a
/// família de um app da Loja, cuja pasta é "Nome_versão_arquitetura__editor".
pub fn same(target: &str, exe: &str) -> bool {
    // No Linux o `.desktop` aponta para um atalho (`/snap/bin/firefox`) e o processo
    // roda de outra pasta: vale o nome do programa.
    let Some(family) = target.strip_prefix("pkg:") else {
        return if cfg!(target_os = "linux") { crate::linux::pure::same_app(target, exe) } else { target == exe };
    };
    let Some((name, publisher)) = family.rsplit_once('_') else { return false };
    exe.split_once(r"\windowsapps\").and_then(|(_, rest)| rest.split('\\').next()).is_some_and(|dir| dir.split('_').next() == Some(name) && dir.rsplit('_').next() == Some(publisher))
}

/// Os últimos arquivos abertos que ainda existem, do mais novo para o mais velho.
pub fn recent(n: usize) -> Vec<App> {
    #[cfg(target_os = "linux")]
    return crate::linux::recent(n).into_iter().map(|(name, path)| App { name, path }).collect();
    #[cfg(not(target_os = "linux"))]
    recent_links(n)
}

/// Os atalhos de `Recent` do Windows.
#[cfg(not(target_os = "linux"))]
fn recent_links(n: usize) -> Vec<App> {
    let Some(dir) = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Recent")) else { return Vec::new() };
    let mut links: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    links.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = std::collections::HashSet::new();
    links
        .into_iter()
        .take(n * 6)
        .filter_map(|(_, p)| {
            let target = dock::lnk_target(&std::fs::read(&p).ok()?)?;
            // Pasta de rede fora do ar travaria a leitura: só unidades locais.
            let path = PathBuf::from(&target);
            let local = target.as_bytes().get(1) == Some(&b':');
            (local && path.is_file() && seen.insert(target.to_lowercase())).then(|| App { name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(), path: target })
        })
        .take(n)
        .collect()
}

/// Bloquear, suspender, reiniciar, desligar ou sair da conta. Programas com
/// algo por salvar ainda podem segurar o desligamento, como no Windows.
#[cfg(windows)]
pub fn power(what: &str) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::{Power::SetSuspendState, Shutdown::LockWorkStation};
    let args: &[&str] = match what {
        "lock" => {
            // SAFETY: sem argumentos.
            unsafe { LockWorkStation() };
            return;
        }
        "sleep" => {
            // A chamada só volta quando o computador acorda: fora do laço da janela.
            // SAFETY: sem ponteiros.
            std::thread::spawn(|| unsafe { SetSuspendState(false, false, false) });
            return;
        }
        "restart" => &["/r", "/t", "0"],
        "shutdown" => &["/s", "/hybrid", "/t", "0"],
        "logoff" => &["/l"],
        _ => return,
    };
    let _ = std::process::Command::new("shutdown").args(args).creation_flags(0x0800_0000).spawn();
}

#[cfg(not(windows))]
pub fn power(what: &str) {
    #[cfg(target_os = "linux")]
    crate::linux::power(what);
    #[cfg(not(target_os = "linux"))]
    let _ = what;
}

/// O nome de quem está usando ("Maria Silva"), ou o da conta.
pub fn user() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
        let mut buf = [0u16; 256];
        let mut n = buf.len() as u32;
        // SAFETY: o tamanho informado é o do buffer.
        if unsafe { GetUserNameExW(NameDisplay, buf.as_mut_ptr(), &mut n) } && n > 0 {
            return String::from_utf16_lossy(&buf[..n as usize]);
        }
    }
    #[cfg(target_os = "linux")]
    return crate::linux::user();
    #[cfg(not(target_os = "linux"))]
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default()
}

/// A janela que estava na frente quando o Iniciar abriu, para perguntar à Faísca
/// sobre ela. `before`: a que a tecla Windows ou o atalho tirou da frente; sem
/// ela, a da frente agora ou, se a frente é a própria Dock (clicaram nela), a
/// última de outro app. Área de trabalho e barra de tarefas não contam.
#[cfg(windows)]
pub fn front(before: Option<isize>, sample: &crate::system::Sample) -> Option<crate::frente::Front> {
    use crate::{frente, system};
    let w = match before {
        Some(h) => sample.wins.iter().find(|w| w.hwnd == frente::root(h))?,
        None if system::foreground_is_mine() => sample.wins.iter().find(|w| w.front)?,
        None => {
            let h = frente::root(frente::foreground());
            sample.wins.iter().find(|w| w.hwnd == h)?
        }
    };
    let app = sample.names.get(&w.exe).cloned().unwrap_or_else(|| system::app_name(&w.path));
    Some(frente::Front { hwnd: w.hwnd, app, title: frente::title(w.hwnd), blind: frente::blind(w.hwnd) })
}

/// Endereços do próprio Windows que o menu pode abrir.
pub fn settings_uri(uri: &str) -> bool {
    (uri.starts_with("ms-settings:") || uri == "ms-availablenetworks:") && uri.bytes().all(|b| b.is_ascii_alphanumeric() || b"-:".contains(&b))
}

/// Os apps da Loja, pela pasta virtual do Shell.
#[cfg(windows)]
fn store_apps() -> Vec<App> {
    use crate::com::{Com, take_text, wide};
    use std::ffi::c_void;
    use windows_sys::{Win32::UI::Shell::SHCreateItemFromParsingName, core::GUID};
    const IID_ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
    const BHID_ITEMS: GUID = GUID::from_u128(0x94f60519_2850_4924_aa5a_d15e84868039);
    const IID_ENUM: GUID = GUID::from_u128(0x70629033_e363_4a28_a567_0db78006e6d7);
    const NAME: i32 = 0;
    const PARSING: i32 = 0x8001_8001_u32 as i32;
    dock::com_init();
    let folder = wide("shell:AppsFolder");
    let mut out = Vec::new();
    // SAFETY: BindToHandler é o método 3 e GetDisplayName o 5 de IShellItem; Next é
    // o 3 de IEnumShellItems. Cada interface é solta pelo `Com` e cada texto, por `take_text`.
    unsafe {
        let mut ptr = std::ptr::null_mut();
        if SHCreateItemFromParsingName(folder.as_ptr(), std::ptr::null_mut(), &IID_ITEM, &mut ptr) < 0 {
            return out;
        }
        let Some(root) = Com::own(ptr) else { return out };
        let bind: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *const GUID, *mut *mut c_void) -> i32 = root.method(3);
        let mut ptr = std::ptr::null_mut();
        if bind(root.raw(), std::ptr::null_mut(), &BHID_ITEMS, &IID_ENUM, &mut ptr) < 0 {
            return out;
        }
        let Some(list) = Com::own(ptr) else { return out };
        let next: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void, *mut u32) -> i32 = list.method(3);
        while out.len() < 2000 {
            let (mut item, mut got) = (std::ptr::null_mut(), 0u32);
            if next(list.raw(), 1, &mut item, &mut got) != 0 || got == 0 {
                break;
            }
            let Some(item) = Com::own(item) else { break };
            let text = |kind: i32| {
                let f: unsafe extern "system" fn(*mut c_void, i32, *mut *mut u16) -> i32 = item.method(5);
                let mut p = std::ptr::null_mut();
                (f(item.raw(), kind, &mut p) >= 0).then(|| take_text(p)).filter(|s| !s.is_empty())
            };
            // Só os da Loja ("família!app"): os outros já vêm dos atalhos.
            if let (Some(name), Some(id)) = (text(NAME), text(PARSING).filter(|id| id.contains('!'))) {
                out.push(App { name, path: format!("{STORE}{id}") });
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn store_apps() -> Vec<App> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_da_loja_pelo_pacote() {
        let t = family(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").unwrap();
        assert_eq!(t, "pkg:microsoft.windowscalculator_8wekyb3d8bbwe");
        assert!(same(&t, r"c:\program files\windowsapps\microsoft.windowscalculator_11.2502.2.0_x64__8wekyb3d8bbwe\calculatorapp.exe"));
        assert!(!same(&t, r"c:\program files\windowsapps\microsoft.paint_11.2502.2.0_x64__8wekyb3d8bbwe\mspaint.exe"));
        assert!(!same(&t, r"c:\windows\system32\calc.exe"));
        assert!(same(r"c:\a.exe", r"c:\a.exe"));
        assert_eq!(family(r"C:\a.lnk"), None);
    }

    #[test]
    fn so_abre_ajustes_do_windows() {
        assert!(settings_uri("ms-settings:network-wifi"));
        assert!(settings_uri("ms-availablenetworks:"));
        assert!(!settings_uri("https://exemplo.com"));
        assert!(!settings_uri("ms-settings:x&calc"));
        assert!(!settings_uri(r"c:\windows\system32\cmd.exe"));
    }

    #[cfg(windows)]
    #[test]
    fn acha_apps_da_loja() {
        // Servidores (e os runners) podem não ter nenhum: o formato é o que importa.
        for a in store_apps() {
            assert!(!a.name.is_empty() && family(&a.path).is_some(), "{a:?}");
        }
    }
}
