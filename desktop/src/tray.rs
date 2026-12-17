//! Os ícones da bandeja do Windows dentro da Dock. Só liga com o widget
//! Bandeja na Dock.
//!
//! Como fazem outras barras para Windows: uma janela "Shell_TrayWnd" nossa
//! recebe os avisos dos programas (`Shell_NotifyIcon`), guarda ícone e dica e
//! repassa cada aviso, sem mudar nada, à bandeja do próprio Windows, que
//! continua igual. Tirar o widget ou fechar a Oficina desfaz a janela, e os
//! programas voltam a falar só com o Windows. A dica de cada ícone só vai para
//! a Dock; nada disso chega à Faísca.

// Fora do Windows só sobra a parte que se testa (ler avisos, montar a lista).
#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::Value;

/// O widget Bandeja está na Dock (solto ou numa pilha), ou a central da Faísca,
/// que também mostra os ícones?
pub fn wanted(look: &Value) -> bool {
    let central = look.get("menus").and_then(|m| m.as_str()) != Some("windows");
    // Sem nada salvo, valem os widgets de fábrica, e a central está entre eles.
    let Some(ws) = look.get("widgets").and_then(|w| w.as_array()) else { return central };
    let has = |id: &str| ws.iter().any(|w| w.as_str() == Some(id) || w.as_array().is_some_and(|s| s.iter().any(|x| x.as_str() == Some(id))));
    has("bandeja") || (central && has("ajustes"))
}

/// Um aviso de `Shell_NotifyIcon`, como chega na `WM_COPYDATA` (sempre com
/// alças de 32 bits, para servir a programas de 32 e de 64).
#[derive(Debug, Default, PartialEq)]
pub struct Notice {
    pub message: u32,
    pub owner: u32,
    pub uid: u32,
    pub flags: u32,
    pub callback: u32,
    pub icon: u32,
    pub tip: String,
    pub state: u32,
    pub state_mask: u32,
    pub version: u32,
    pub guid: [u8; 16],
}

pub const NIM_ADD: u32 = 0;
pub const NIM_MODIFY: u32 = 1;
pub const NIM_DELETE: u32 = 2;
pub const NIM_SETVERSION: u32 = 4;
pub const NIF_MESSAGE: u32 = 0x1;
pub const NIF_ICON: u32 = 0x2;
pub const NIF_TIP: u32 = 0x4;
pub const NIF_STATE: u32 = 0x8;
pub const NIF_GUID: u32 = 0x20;
pub const NIS_HIDDEN: u32 = 0x1;

/// Lê o aviso: assinatura, mensagem e o NOTIFYICONDATA de 32 bits.
pub fn parse(b: &[u8]) -> Option<Notice> {
    let u32_at = |o: usize| b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    if u32_at(0)? != 0x3475_3423 {
        return None;
    }
    let n = 8; // começo do NOTIFYICONDATA
    let tip: Vec<u16> = (0..128).map_while(|i| b.get(n + 24 + 2 * i..n + 26 + 2 * i).map(|s| u16::from_le_bytes([s[0], s[1]]))).take_while(|&c| c != 0).collect();
    let mut guid = [0u8; 16];
    if let Some(g) = b.get(n + 936..n + 952) {
        guid.copy_from_slice(g);
    }
    Some(Notice {
        message: u32_at(4)?,
        owner: u32_at(n + 4)?,
        uid: u32_at(n + 8)?,
        flags: u32_at(n + 12)?,
        callback: u32_at(n + 16)?,
        icon: u32_at(n + 20)?,
        tip: String::from_utf16_lossy(&tip),
        state: u32_at(n + 280).unwrap_or(0),
        state_mask: u32_at(n + 284).unwrap_or(0),
        version: u32_at(n + 800).unwrap_or(0),
        guid,
    })
}

impl Notice {
    /// Quem é o ícone: o GUID, se o programa usa, ou janela + número.
    pub fn key(&self) -> String {
        if self.flags & NIF_GUID != 0 && self.guid != [0; 16] {
            self.guid.iter().map(|b| format!("{b:02x}")).collect()
        } else {
            format!("{:x}-{:x}", self.owner, self.uid)
        }
    }
}

/// Um ícone guardado, com o que a Dock precisa para mostrar e clicar.
#[derive(Clone, Debug, Default)]
pub struct Icon {
    pub key: String,
    pub owner: u32,
    pub uid: u32,
    pub callback: u32,
    pub version: u32,
    pub tip: String,
    pub png: Option<String>,
    pub hidden: bool,
}

/// Aplica um aviso à lista. `png` faz a imagem do ícone (só quando ele muda).
/// Devolve se algo que a Dock mostra mudou.
pub fn apply(icons: &mut Vec<Icon>, n: &Notice, png: impl FnOnce(u32) -> Option<String>) -> bool {
    let key = n.key();
    let at = icons.iter().position(|i| i.key == key);
    match n.message {
        NIM_ADD | NIM_MODIFY => {
            let i = match at {
                Some(i) => i,
                None => {
                    icons.push(Icon { key, owner: n.owner, uid: n.uid, ..Default::default() });
                    icons.len() - 1
                }
            };
            let it = &mut icons[i];
            it.owner = n.owner;
            it.uid = n.uid;
            if n.flags & NIF_MESSAGE != 0 {
                it.callback = n.callback;
            }
            if n.flags & NIF_ICON != 0 {
                it.png = png(n.icon);
            }
            if n.flags & NIF_TIP != 0 {
                it.tip = n.tip.chars().take(127).collect();
            }
            if n.flags & NIF_STATE != 0 && n.state_mask & NIS_HIDDEN != 0 {
                it.hidden = n.state & NIS_HIDDEN != 0;
            }
            true
        }
        NIM_DELETE => at.map(|i| icons.remove(i)).is_some(),
        NIM_SETVERSION => {
            if let Some(i) = at {
                icons[i].version = n.version;
            }
            false
        }
        _ => false,
    }
}

/// O que vai para a Dock: os ícones à vista, na ordem em que apareceram.
pub fn json(icons: &[Icon]) -> String {
    let list: Vec<Value> = icons
        .iter()
        .filter(|i| !i.hidden)
        .filter_map(|i| Some(serde_json::json!({ "id": i.key, "tip": i.tip, "png": i.png.as_ref()? })))
        .collect();
    Value::Array(list).to_string()
}

#[cfg(windows)]
pub use imp::{Tray, explorer_tray};

#[cfg(windows)]
mod imp {
    use super::{Icon, apply, json, parse};
    use std::sync::Mutex;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId},
        UI::WindowsAndMessaging::*,
    };

    struct State {
        icons: Vec<Icon>,
        explorer: isize,
        send: Box<dyn Fn(String) + Send>,
        flushing: bool,
    }

    /// Uma bandeja por vez: a função da janela precisa achar o estado sem ponteiro.
    static STATE: Mutex<Option<State>> = Mutex::new(None);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// A barra de tarefas do Windows (a do Explorer, não a nossa).
    pub fn explorer_tray() -> isize {
        unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> i32 {
            let mut buf = [0u16; 32];
            // SAFETY: buffer do tamanho informado; `out` aponta para o isize de quem chamou.
            unsafe {
                let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
                if String::from_utf16_lossy(&buf[..n]) != "Shell_TrayWnd" {
                    return 1;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid == GetCurrentProcessId() {
                    return 1;
                }
                *(out as *mut isize) = hwnd as isize;
            }
            0
        }
        let mut found: isize = 0;
        // SAFETY: a função só escreve em `found`, que vive até o fim da chamada.
        unsafe { EnumWindows(Some(each), &mut found as *mut isize as LPARAM) };
        found
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: mensagens da nossa própria janela; `lp` da WM_COPYDATA aponta
        // para um COPYDATASTRUCT válido durante a chamada.
        unsafe {
            match msg {
                WM_COPYDATA => {
                    let cds = &*(lp as *const COPYDATASTRUCT);
                    if cds.dwData == 1 && !cds.lpData.is_null() {
                        let data = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
                        if let Some(n) = parse(data)
                            && let Ok(mut g) = STATE.lock()
                            && let Some(st) = g.as_mut()
                        {
                            let changed = apply(&mut st.icons, &n, |h| {
                                let icon = h as i32 as isize as HICON;
                                crate::dock::hicon_png(icon).map(|p| crate::dock::base64(&p))
                            });
                            // Junta as mudanças seguidas (ícone animado) numa só ida à Dock.
                            if changed && !st.flushing {
                                st.flushing = true;
                                SetTimer(hwnd, 2, 250, None);
                            }
                        }
                    }
                    forward(wp, lp)
                }
                WM_TIMER => {
                    if wp == 1 {
                        // Fica na frente das outras "Shell_TrayWnd": é a primeira que os programas acham.
                        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    } else {
                        KillTimer(hwnd, 2);
                        if let Ok(mut g) = STATE.lock()
                            && let Some(st) = g.as_mut()
                        {
                            st.flushing = false;
                            (st.send)(json(&st.icons));
                        }
                    }
                    0
                }
                WM_CLOSE => {
                    DestroyWindow(hwnd);
                    0
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }

    /// Repassa o aviso, igual, à bandeja do Windows e devolve a resposta dela.
    unsafe fn forward(wp: WPARAM, lp: LPARAM) -> LRESULT {
        let mut explorer = STATE.lock().ok().and_then(|g| g.as_ref().map(|s| s.explorer)).unwrap_or(0);
        // SAFETY: só consulta e envia mensagem a uma janela de outro processo.
        unsafe {
            if explorer == 0 || IsWindow(explorer as HWND) == 0 {
                explorer = explorer_tray();
                if let Ok(mut g) = STATE.lock()
                    && let Some(st) = g.as_mut()
                {
                    st.explorer = explorer;
                }
            }
            if explorer == 0 {
                return 0;
            }
            let mut result = 0usize;
            SendMessageTimeoutW(explorer as HWND, WM_COPYDATA, wp, lp, SMTO_ABORTIFHUNG, 3000, &mut result);
            result as LRESULT
        }
    }

    pub struct Tray {
        hwnd: isize,
    }

    impl Tray {
        /// Liga a bandeja; `send` recebe a lista (JSON) a cada mudança.
        pub fn start(send: impl Fn(String) + Send + 'static) -> Option<Tray> {
            let explorer = explorer_tray();
            if explorer == 0 {
                return None;
            }
            *STATE.lock().ok()? = Some(State { icons: Vec::new(), explorer, send: Box::new(send), flushing: false });
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let class = wide("Shell_TrayWnd");
                // SAFETY: classe e janela nossas; o laço de mensagens vive nesta thread.
                unsafe {
                    let inst = GetModuleHandleW(std::ptr::null());
                    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
                    RegisterClassW(&wc);
                    let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
                    let _ = tx.send(hwnd as isize);
                    if hwnd.is_null() {
                        return;
                    }
                    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    SetTimer(hwnd, 1, 2000, None);
                    // Pede aos programas que mandem os ícones de novo (como quando o Explorer reinicia).
                    let created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
                    PostMessageW(HWND_BROADCAST, created, 0, 0);
                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    UnregisterClassW(class.as_ptr(), inst);
                }
                if let Ok(mut g) = STATE.lock() {
                    *g = None;
                }
            });
            let hwnd = rx.recv_timeout(std::time::Duration::from_secs(3)).ok().filter(|&h| h != 0)?;
            Some(Tray { hwnd })
        }

        /// Clica num ícone como na bandeja: `l` esquerdo, `r` direito, `d` duplo.
        pub fn click(&self, id: &str, kind: &str) {
            let Some(icon) = STATE.lock().ok().and_then(|g| g.as_ref().and_then(|s| s.icons.iter().find(|i| i.key == id).cloned())) else { return };
            if icon.callback == 0 {
                return;
            }
            const NIN_SELECT: u32 = WM_USER;
            const WM_CONTEXTMENU: u32 = 0x007B;
            let events: &[u32] = match kind {
                "r" => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
                "d" => &[WM_LBUTTONDBLCLK],
                _ => &[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT],
            };
            // SAFETY: mensagens postadas (sem esperar) à janela do programa dono do ícone.
            unsafe {
                // O programa costuma trazer a própria janela ou menu para a frente.
                AllowSetForegroundWindow(u32::MAX);
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let owner = icon.owner as i32 as isize as HWND;
                for &e in events {
                    // Sem versão 4, o menu de contexto vem do botão direito solto.
                    if icon.version < 4 && (e == WM_CONTEXTMENU || e == NIN_SELECT) {
                        continue;
                    }
                    let (wp, lp) = if icon.version >= 4 {
                        (((p.x as u32 & 0xffff) | ((p.y as u32 & 0xffff) << 16)) as WPARAM, ((e & 0xffff) | ((icon.uid & 0xffff) << 16)) as LPARAM)
                    } else {
                        (icon.uid as WPARAM, e as LPARAM)
                    };
                    PostMessageW(owner, icon.callback, wp, lp);
                }
            }
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            // SAFETY: fecha a nossa janela; a thread dela termina sozinha.
            unsafe { PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0) };
        }
    }
}

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn start(_send: impl Fn(String) + Send + 'static) -> Option<Tray> {
        None
    }
    pub fn click(&self, _id: &str, _kind: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um aviso sintético no formato da WM_COPYDATA.
    fn notice(message: u32, owner: u32, uid: u32, flags: u32, tip: &str, state: u32) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        b[0..4].copy_from_slice(&0x3475_3423u32.to_le_bytes());
        b[4..8].copy_from_slice(&message.to_le_bytes());
        let n = 8;
        b[n..n + 4].copy_from_slice(&956u32.to_le_bytes());
        b[n + 4..n + 8].copy_from_slice(&owner.to_le_bytes());
        b[n + 8..n + 12].copy_from_slice(&uid.to_le_bytes());
        b[n + 12..n + 16].copy_from_slice(&flags.to_le_bytes());
        b[n + 16..n + 20].copy_from_slice(&0x8001u32.to_le_bytes());
        b[n + 20..n + 24].copy_from_slice(&0x1234u32.to_le_bytes());
        for (i, c) in tip.encode_utf16().enumerate() {
            b[n + 24 + 2 * i..n + 26 + 2 * i].copy_from_slice(&c.to_le_bytes());
        }
        b[n + 280..n + 284].copy_from_slice(&state.to_le_bytes());
        b[n + 284..n + 288].copy_from_slice(&NIS_HIDDEN.to_le_bytes());
        b
    }

    #[test]
    fn le_o_aviso() {
        let n = parse(&notice(NIM_ADD, 0x10, 7, NIF_MESSAGE | NIF_ICON | NIF_TIP, "Atualizações", 0)).unwrap();
        assert_eq!((n.message, n.owner, n.uid, n.callback, n.icon), (NIM_ADD, 0x10, 7, 0x8001, 0x1234));
        assert_eq!(n.tip, "Atualizações");
        assert_eq!(n.key(), "10-7");
        assert!(parse(b"nada disso").is_none());
        assert!(parse(&[0u8; 4]).is_none());
    }

    #[test]
    fn lista_acompanha_os_avisos() {
        let mut icons = Vec::new();
        let png = |_| Some("AAAA".to_string());
        let add = parse(&notice(NIM_ADD, 1, 1, NIF_MESSAGE | NIF_ICON | NIF_TIP, "Um", 0)).unwrap();
        assert!(apply(&mut icons, &add, png));
        let add2 = parse(&notice(NIM_ADD, 2, 1, NIF_ICON | NIF_TIP, "Dois", 0)).unwrap();
        apply(&mut icons, &add2, png);
        let tip = parse(&notice(NIM_MODIFY, 1, 1, NIF_TIP, "Um de novo", 0)).unwrap();
        apply(&mut icons, &tip, |_| panic!("ícone não mudou"));
        assert_eq!(icons[0].tip, "Um de novo");
        assert_eq!(icons[0].callback, 0x8001);
        let hide = parse(&notice(NIM_MODIFY, 2, 1, NIF_STATE, "", NIS_HIDDEN)).unwrap();
        apply(&mut icons, &hide, png);
        let shown: Vec<Value> = serde_json::from_str(&json(&icons)).unwrap();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0]["tip"], "Um de novo");
        let del = parse(&notice(NIM_DELETE, 1, 1, 0, "", 0)).unwrap();
        assert!(apply(&mut icons, &del, png));
        assert_eq!(icons.len(), 1);
    }

    #[test]
    fn widget_na_dock() {
        assert!(wanted(&serde_json::json!({"widgets": ["relogio", "bandeja"]})));
        assert!(wanted(&serde_json::json!({"widgets": [["clima", "bandeja"]]})));
        assert!(!wanted(&serde_json::json!({"widgets": ["relogio"]})));
    }
}
