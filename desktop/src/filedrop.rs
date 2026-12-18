//! Arquivos soltos na Dock, como no macOS: num app, ele abre os arquivos; na
//! Lixeira, vão para a Lixeira; na Prateleira, ficam guardados; um programa ou
//! atalho solto na barra vira um app fixado.
//!
//! A página não vê o caminho de um arquivo solto nela (o navegador não mostra).
//! No Windows ela devolve os arquivos ao app com
//! `chrome.webview.postMessageWithAdditionalObjects`, e o WebView2 entrega cada
//! um como `ICoreWebView2File`, com o caminho de verdade. O jeito do wry
//! (`with_drag_drop_handler`) desligaria o arrastar da própria página, que a
//! Dock usa para reordenar os apps. No Linux ainda não: veja `docs/ARQUITETURA.md`.

use serde::Deserialize;

/// Para onde a página diz que os arquivos foram.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "to", rename_all = "lowercase")]
pub enum Target {
    /// Um app da Dock (fixado, aberto ou recente), pelo caminho dele.
    App { path: String },
    Lixeira,
    Prateleira,
    /// Uma pilha de pastas: abre a pasta.
    Pilha { path: String },
    /// Um vão da barra entre os apps fixados: fixa ali o que for programa.
    Barra { at: usize },
}

/// A mensagem que a página manda junto com os arquivos: `drop:{"to":"app","path":"…"}`.
pub fn parse(msg: &str) -> Option<Target> {
    serde_json::from_str(msg.strip_prefix("drop:")?).ok()
}

/// O que pode virar app fixado.
pub fn pinnable(path: &str) -> bool {
    let p = path.to_lowercase();
    if cfg!(windows) { p.ends_with(".exe") || p.ends_with(".lnk") } else { p.ends_with(".desktop") }
}

/// Os argumentos para abrir vários arquivos com um programa: cada um entre aspas.
pub fn args(files: &[String]) -> String {
    files.iter().filter(|f| !f.contains('"')).map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" ")
}

/// App que abre arquivo: não os da Loja (o Windows não passa arquivo por
/// `shell:AppsFolder`) nem coisas que não são programa.
pub fn opens_files(path: &str) -> bool {
    let p = path.to_lowercase();
    !p.starts_with("shell:") && (p.ends_with(".exe") || p.ends_with(".lnk") || p.ends_with(".desktop"))
}

/// Manda os arquivos para a Lixeira do Windows (dá para desfazer).
pub fn to_trash(files: Vec<String>) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW};
        // Lista terminada em dois zeros.
        let mut from: Vec<u16> = Vec::new();
        for f in files.iter().filter(|f| std::path::Path::new(f).exists()) {
            from.extend(f.encode_utf16());
            from.push(0);
        }
        if from.is_empty() {
            return;
        }
        from.push(0);
        let mut op = SHFILEOPSTRUCTW {
            hwnd: std::ptr::null_mut(),
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            pTo: std::ptr::null(),
            fFlags: (FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) as u16,
            fAnyOperationsAborted: 0,
            hNameMappings: std::ptr::null_mut(),
            lpszProgressTitle: std::ptr::null(),
        };
        // SAFETY: lista terminada em dois zeros, viva durante a chamada.
        unsafe { SHFileOperationW(&mut op) };
    });
    #[cfg(not(windows))]
    for f in files {
        let _ = std::process::Command::new("gio").args(["trash", &f]).spawn();
    }
}

/// O mesmo disco? (Como o Explorador: no mesmo disco, mover; em outro, copiar.)
pub fn same_drive(a: &str, b: &str) -> bool {
    let root = |p: &str| -> String {
        if cfg!(windows) { p.split(['\\', '/']).next().unwrap_or("").to_lowercase() } else { String::new() }
    };
    root(a) == root(b)
}

/// Arquivos soltos numa pilha vão para a pasta dela, como no Explorador: o
/// Windows pergunta se já existir um com o mesmo nome, e dá para desfazer.
pub fn to_folder(files: Vec<String>, dir: String) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        use windows_sys::Win32::UI::Shell::{FO_COPY, FO_MOVE, FOF_ALLOWUNDO, SHFILEOPSTRUCTW, SHFileOperationW};
        for (mv, group) in [(true, files.iter().filter(|f| same_drive(f, &dir)).collect::<Vec<_>>()), (false, files.iter().filter(|f| !same_drive(f, &dir)).collect())] {
            let mut from: Vec<u16> = Vec::new();
            for f in group {
                from.extend(f.encode_utf16());
                from.push(0);
            }
            if from.is_empty() {
                continue;
            }
            from.push(0);
            let to: Vec<u16> = dir.encode_utf16().chain([0, 0]).collect();
            let mut op = SHFILEOPSTRUCTW {
                hwnd: std::ptr::null_mut(),
                wFunc: if mv { FO_MOVE } else { FO_COPY },
                pFrom: from.as_ptr(),
                pTo: to.as_ptr(),
                fFlags: FOF_ALLOWUNDO as u16,
                fAnyOperationsAborted: 0,
                hNameMappings: std::ptr::null_mut(),
                lpszProgressTitle: std::ptr::null(),
            };
            // SAFETY: listas terminadas em dois zeros, vivas durante a chamada.
            unsafe { SHFileOperationW(&mut op) };
        }
    });
    #[cfg(not(windows))]
    for f in files {
        let _ = std::process::Command::new("gio").args(["move", &f, &dir]).spawn();
    }
}

/// Liga a escuta numa Dock. `got` recebe o destino e os caminhos.
#[cfg(windows)]
pub fn listen(view: &wry::WebView, got: impl Fn(Target, Vec<String>) + 'static) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs2};
    use webview2_com::{WebMessageReceivedEventHandler, take_pwstr};
    use windows_core::{Interface, PWSTR};
    use wry::WebViewExtWindows;
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut msg = PWSTR::null();
        // SAFETY: interfaces do próprio WebView2; o texto é liberado pelo take_pwstr.
        unsafe {
            if args.TryGetWebMessageAsString(&mut msg).is_err() {
                return Ok(());
            }
            let Some(to) = parse(&take_pwstr(msg)) else { return Ok(()) };
            let Ok(args2) = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>() else { return Ok(()) };
            let Ok(list) = args2.AdditionalObjects() else { return Ok(()) };
            let mut n = 0u32;
            let _ = list.Count(&mut n);
            let mut paths = Vec::new();
            for i in 0..n.min(64) {
                let Ok(file) = list.GetValueAtIndex(i).and_then(|o| o.cast::<ICoreWebView2File>()) else { continue };
                let mut p = PWSTR::null();
                if file.Path(&mut p).is_ok() {
                    paths.push(take_pwstr(p));
                }
            }
            if !paths.is_empty() {
                got(to, paths);
            }
        }
        Ok(())
    }));
    let mut token = 0i64;
    // SAFETY: o WebView2 guarda o handler enquanto a página existir.
    unsafe {
        let _ = view.webview().add_WebMessageReceived(&handler, &mut token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_destino() {
        assert_eq!(parse(r#"drop:{"to":"app","path":"C:\\a.lnk"}"#), Some(Target::App { path: r"C:\a.lnk".into() }));
        assert_eq!(parse(r#"drop:{"to":"lixeira"}"#), Some(Target::Lixeira));
        assert_eq!(parse(r#"drop:{"to":"barra","at":2}"#), Some(Target::Barra { at: 2 }));
        assert_eq!(parse(r#"drop:{"to":"pilha","path":"C:\\Users\\x\\Documents"}"#), Some(Target::Pilha { path: r"C:\Users\x\Documents".into() }));
        assert_eq!(parse(r#"open:{"to":"lixeira"}"#), None);
        assert_eq!(parse(r#"drop:{"to":"outro"}"#), None);
        assert_eq!(parse("drop:nada"), None);
    }

    #[test]
    fn argumentos_e_quem_abre() {
        assert_eq!(args(&[r"C:\a b.txt".into(), r"C:\c.png".into()]), r#""C:\a b.txt" "C:\c.png""#);
        assert_eq!(args(&[r#"C:\mau".txt"#.into()]), "");
        assert!(opens_files(r"C:\Program Files\App\app.exe"));
        assert!(opens_files(r"C:\Users\x\Start Menu\App.lnk"));
        assert!(!opens_files(r"shell:AppsFolder\Spotify!App"));
        assert!(!opens_files(r"C:\Users\x\Documents"));
    }

    #[test]
    fn mesmo_disco() {
        if cfg!(windows) {
            assert!(same_drive(r"C:\a\b.txt", r"c:\Users\x\Documents"));
            assert!(!same_drive(r"D:\b.txt", r"C:\Users\x"));
        } else {
            assert!(same_drive("/a", "/b"));
        }
    }

    #[test]
    fn o_que_vira_app_fixado() {
        if cfg!(windows) {
            assert!(pinnable(r"C:\x\App.EXE") && pinnable(r"C:\x\App.lnk"));
            assert!(!pinnable(r"C:\x\foto.png"));
        } else {
            assert!(pinnable("/usr/share/applications/firefox.desktop"));
        }
    }
}
