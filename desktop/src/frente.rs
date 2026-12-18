//! A janela da frente, para "Perguntar à Faísca sobre esta janela".
//!
//! Nada é lido antes de o Iniciar abrir. Ao abrir: o nome do app (o mesmo da
//! Dock) e o título da janela que estava na frente. O texto selecionado só é
//! lido quando a linha de pergunta aparece, pela UI Automation, somente
//! leitura: nunca um Ctrl+C mandado ao outro app. A leitura tem tempo-limite
//! curto e nunca segura o Iniciar.
//!
//! Campos de senha nunca são lidos. Janela de administrador, que a Oficina não
//! pode ler, dá só o nome do app. A área de transferência só é lida quando a
//! pessoa toca em "Usar o que copiei"; antes disso, só se anota a hora da última
//! cópia, nunca o conteúdo. Nada sai daqui sem a pessoa enviar a pergunta.

use std::time::Duration;

/// Quanto do texto selecionado ou copiado vai à página. O núcleo ainda corta o
/// bloco inteiro em 4 KB.
pub const MAX_CHARS: usize = 4000;
/// Uma cópia conta como recente por este tempo.
pub const FRESH: Duration = Duration::from_secs(30);
/// A leitura da seleção nunca demora mais que isto.
pub const TIMEOUT: Duration = Duration::from_millis(150);

/// A janela que estava na frente quando o Iniciar abriu.
#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    pub hwnd: isize,
    /// O nome que a Dock mostra ("Excel", "Calculadora").
    pub app: String,
    pub title: String,
    /// Janela de administrador: a Oficina não lê nada dela além do nome do app.
    pub blind: bool,
}

impl Front {
    /// O que o Iniciar mostra ao abrir. `copied`: houve cópia nos últimos 30 s.
    pub fn json(&self, copied: bool) -> serde_json::Value {
        let title = if self.blind { String::new() } else { cut(&self.title, 200) };
        serde_json::json!({"app": cut(&self.app, 80), "title": title, "blind": self.blind, "copied": copied})
    }
}

/// O que a leitura da seleção achou.
#[derive(Debug, PartialEq)]
pub enum Sel {
    /// Nada selecionado, nada legível ou passou do tempo.
    None,
    /// Campo de senha ou protegido: nada foi lido.
    Protected,
    Text(String),
}

impl Sel {
    /// Campo de senha vence: o texto, se veio, é jogado fora sem ser olhado.
    pub fn from_read(password: bool, text: Option<String>) -> Sel {
        if password {
            return Sel::Protected;
        }
        match text.map(|t| cut(&t, MAX_CHARS)) {
            Some(t) if !t.is_empty() => Sel::Text(t),
            _ => Sel::None,
        }
    }

    /// Para a página. `source`: "selecao" ou "copia".
    pub fn json(&self, source: &str) -> serde_json::Value {
        match self {
            Sel::Text(t) => serde_json::json!({"text": t, "source": source}),
            Sel::Protected => serde_json::json!({"protected": true}),
            Sel::None => serde_json::json!({}),
        }
    }
}

/// Tira caracteres de controle (menos quebra de linha e tab), apara e corta em
/// `max` caracteres, terminando em "…".
pub fn cut(s: &str, max: usize) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    let t = clean.trim();
    if t.chars().count() <= max {
        return t.to_string();
    }
    let mut out: String = t.chars().take(max.saturating_sub(1)).collect();
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

/// A cópia de `copied_ms` ainda é recente em `now_ms`? Zero: nenhuma cópia.
pub fn fresh(copied_ms: u64, now_ms: u64) -> bool {
    copied_ms != 0 && now_ms >= copied_ms && now_ms - copied_ms <= FRESH.as_millis() as u64
}

#[cfg(windows)]
pub use win::{blind, copied_recently, foreground, read_clipboard, root, selection, title, watch_clipboard};

#[cfg(windows)]
mod win {
    use super::{MAX_CHARS, Sel, TIMEOUT};
    use crate::com::{Com, wide};
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, SysFreeString, SysStringLen, WPARAM};
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows_sys::Win32::System::DataExchange::{
        AddClipboardFormatListener, CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GA_ROOTOWNER, GUITHREADINFO, GetAncestor, GetForegroundWindow, GetGUIThreadInfo, GetWindowTextW, GetWindowThreadProcessId, HWND_MESSAGE, IsChild,
        RegisterClassW, WM_CLIPBOARDUPDATE, WNDCLASSW,
    };
    use windows_sys::core::GUID;

    const CUIAUTOMATION8: GUID = GUID::from_u128(0xe22ad333_b25f_460c_83d0_0581107395c9);
    const CUIAUTOMATION: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
    const IID_UIA: GUID = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
    const IID_UIA2: GUID = GUID::from_u128(0x34723aff_0c9d_49d0_9896_7ab52df8cd8a);
    const IID_TEXT: GUID = GUID::from_u128(0x32eba289_3583_42c9_9c59_3b6d9a1e9b6a);
    const TEXT_PATTERN: i32 = 10014;
    const CF_UNICODETEXT: u32 = 13;

    /// A janela de cima (diálogo aberto conta como a janela dona dele).
    pub fn root(hwnd: isize) -> isize {
        // SAFETY: só leitura; janela que fechou devolve nulo.
        let r = unsafe { GetAncestor(hwnd as HWND, GA_ROOTOWNER) };
        if r.is_null() { hwnd } else { r as isize }
    }

    pub fn foreground() -> isize {
        // SAFETY: só leitura.
        unsafe { GetForegroundWindow() as isize }
    }

    pub fn title(hwnd: isize) -> String {
        let mut buf = [0u16; 512];
        // SAFETY: o tamanho informado é o do buffer.
        let n = unsafe { GetWindowTextW(hwnd as HWND, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }

    /// O processo roda como administrador (e a Oficina não)? Sem conseguir saber,
    /// conta como sim: melhor não ler.
    pub fn blind(hwnd: isize) -> bool {
        let mut pid = 0u32;
        // SAFETY: só leitura.
        unsafe { GetWindowThreadProcessId(hwnd as HWND, &mut pid) };
        // SAFETY: GetCurrentProcess é um pseudo-identificador, que não se fecha.
        let me = elevated(unsafe { GetCurrentProcess() }).unwrap_or(false);
        if me {
            return false;
        }
        // SAFETY: só consulta; o identificador é fechado logo abaixo.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return true;
        }
        let it = elevated(h);
        // SAFETY: aberto acima.
        unsafe { CloseHandle(h) };
        it.unwrap_or(true)
    }

    fn elevated(process: HANDLE) -> Option<bool> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: o token só é consultado e fechado em seguida; a estrutura tem o tamanho certo.
        unsafe {
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut n = 0u32;
            let ok = GetTokenInformation(token, TokenElevation, &mut e as *mut _ as *mut c_void, size_of::<TOKEN_ELEVATION>() as u32, &mut n) != 0;
            CloseHandle(token);
            ok.then_some(e.TokenIsElevated != 0)
        }
    }

    /// O texto selecionado na janela, ou nada se passar de `TIMEOUT`. Uma leitura
    /// por vez: com uma ainda presa no outro app, a próxima nem começa.
    pub fn selection(hwnd: isize) -> Sel {
        static BUSY: AtomicBool = AtomicBool::new(false);
        if BUSY.swap(true, Ordering::AcqRel) {
            return Sel::None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let s = read(hwnd, TIMEOUT);
            BUSY.store(false, Ordering::Release);
            let _ = tx.send(s);
        });
        rx.recv_timeout(TIMEOUT).unwrap_or(Sel::None)
    }

    /// O controle com o foco dentro da janela (o Windows lembra dele mesmo com a
    /// janela atrás do Iniciar).
    fn focus_in(hwnd: isize) -> Option<isize> {
        // SAFETY: estrutura com cbSize preenchido; só leitura.
        unsafe {
            let tid = GetWindowThreadProcessId(hwnd as HWND, std::ptr::null_mut());
            let mut gi: GUITHREADINFO = std::mem::zeroed();
            gi.cbSize = size_of::<GUITHREADINFO>() as u32;
            if tid == 0 || GetGUIThreadInfo(tid, &mut gi) == 0 || gi.hwndFocus.is_null() {
                return None;
            }
            let f = gi.hwndFocus;
            (f as isize == hwnd || IsChild(hwnd as HWND, f) != 0).then_some(f as isize)
        }
    }

    /// `wait`: quanto a UI Automation espera o outro app responder.
    fn read(hwnd: isize, wait: std::time::Duration) -> Sel {
        // SAFETY: COM desta thread, solto no fim; os objetos COM são soltos antes, dentro de `element`.
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
            let s = element(focus_in(hwnd).unwrap_or(hwnd), wait).unwrap_or(Sel::None);
            CoUninitialize();
            s
        }
    }

    /// Pergunta ao elemento da janela pelo texto selecionado.
    ///
    /// # Safety
    /// COM ligado na thread. Os números são as posições dos métodos em
    /// IUIAutomation(2), IUIAutomationElement, IUIAutomationTextPattern,
    /// IUIAutomationTextRangeArray e IUIAutomationTextRange.
    unsafe fn element(hwnd: isize, wait: std::time::Duration) -> Option<Sel> {
        // SAFETY: ver acima.
        unsafe {
            let uia = match Com::create(CUIAUTOMATION8, IID_UIA2) {
                Some(u) => {
                    // Nada de esperar o outro app pelos 20 s de sempre.
                    let set: unsafe extern "system" fn(*mut c_void, u32) -> i32 = u.method(61);
                    set(u.raw(), wait.as_millis() as u32);
                    let set: unsafe extern "system" fn(*mut c_void, u32) -> i32 = u.method(63);
                    set(u.raw(), wait.as_millis() as u32);
                    u
                }
                None => Com::create(CUIAUTOMATION, IID_UIA)?,
            };
            let from_handle: unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> i32 = uia.method(6);
            let mut p = std::ptr::null_mut();
            if from_handle(uia.raw(), hwnd as HWND, &mut p) < 0 {
                return None;
            }
            let el = Com::own(p)?;
            if password(&el) {
                return Some(Sel::Protected);
            }
            let pattern_as: unsafe extern "system" fn(*mut c_void, i32, *const GUID, *mut *mut c_void) -> i32 = el.method(14);
            let mut p = std::ptr::null_mut();
            if pattern_as(el.raw(), TEXT_PATTERN, &IID_TEXT, &mut p) < 0 {
                return Some(Sel::None);
            }
            let text = Com::own(p)?;
            let get_sel: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 = text.method(5);
            let mut p = std::ptr::null_mut();
            if get_sel(text.raw(), &mut p) < 0 {
                return Some(Sel::None);
            }
            let ranges = Com::own(p)?;
            let len: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = ranges.method(3);
            let mut n = 0;
            len(ranges.raw(), &mut n);
            let mut out = String::new();
            for i in 0..n.clamp(0, 8) {
                let get: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32 = ranges.method(4);
                let mut p = std::ptr::null_mut();
                if get(ranges.raw(), i, &mut p) < 0 {
                    continue;
                }
                let Some(range) = Com::own(p) else { continue };
                // Seleção dentro de um campo de senha (numa página, por exemplo): nada.
                let enclosing: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 = range.method(11);
                let mut p = std::ptr::null_mut();
                if enclosing(range.raw(), &mut p) >= 0 && Com::own(p).is_some_and(|e| password(&e)) {
                    return Some(Sel::Protected);
                }
                let get_text: unsafe extern "system" fn(*mut c_void, i32, *mut *const u16) -> i32 = range.method(12);
                let mut b: *const u16 = std::ptr::null();
                if get_text(range.raw(), MAX_CHARS as i32, &mut b) >= 0 && !b.is_null() {
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(b, SysStringLen(b) as usize));
                    SysFreeString(b);
                    if !out.is_empty() && !s.trim().is_empty() {
                        out.push('\n');
                    }
                    out.push_str(&s);
                }
                if out.chars().count() >= MAX_CHARS {
                    break;
                }
            }
            Some(Sel::from_read(false, Some(out)))
        }
    }

    /// Campo de senha? Na dúvida (a pergunta falhou), sim.
    ///
    /// # Safety
    /// `el` é um IUIAutomationElement; get_CurrentIsPassword é o método 35.
    unsafe fn password(el: &Com) -> bool {
        // SAFETY: ver acima.
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = el.method(35);
            let mut v = 0;
            f(el.raw(), &mut v) < 0 || v != 0
        }
    }

    // MARK: Área de transferência

    /// Hora (ms desde que o app abriu, mais um) da última cópia de texto comum. Zero: nenhuma.
    static COPIED: AtomicU64 = AtomicU64::new(0);

    fn now_ms() -> u64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
    }

    /// Gerenciadores de senha marcam o que copiam para ninguém olhar.
    fn sensitive() -> bool {
        ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"].iter().any(|f| {
            let w = wide(f);
            // SAFETY: só registra o nome do formato (ou devolve o já registrado) e pergunta se existe.
            unsafe {
                let id = RegisterClipboardFormatW(w.as_ptr());
                id != 0 && IsClipboardFormatAvailable(id) != 0
            }
        })
    }

    unsafe extern "system" fn on_copy(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_CLIPBOARDUPDATE {
            // SAFETY: só pergunta quais formatos existem; o conteúdo não é aberto.
            let text = unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } != 0;
            COPIED.store(if text && !sensitive() { now_ms() } else { 0 }, Ordering::Relaxed);
            return 0;
        }
        // SAFETY: o resto segue o caminho de sempre.
        unsafe { DefWindowProcW(h, msg, wp, lp) }
    }

    /// Passa a anotar a hora de cada cópia (só a hora). Uma janela invisível na
    /// thread que chama, que já roda o laço de mensagens: nenhuma thread a mais.
    pub fn watch_clipboard() {
        static ON: AtomicBool = AtomicBool::new(false);
        if ON.swap(true, Ordering::AcqRel) {
            return;
        }
        let class = wide("OficinaCopia");
        // SAFETY: classe e janela desta thread, que vivem até o app fechar.
        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(on_copy);
            wc.hInstance = inst;
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let h = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null());
            if !h.is_null() {
                AddClipboardFormatListener(h);
            }
        }
    }

    pub fn copied_recently() -> bool {
        super::fresh(COPIED.load(Ordering::Relaxed), now_ms())
    }

    /// O texto copiado: só quando a pessoa toca em "Usar o que copiei".
    pub fn read_clipboard() -> Option<String> {
        // SAFETY: a área é aberta e fechada aqui; o texto é copiado com o bloco
        // travado e lido no máximo até o tamanho dele.
        unsafe {
            let mut open = false;
            for _ in 0..5 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    open = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if !open {
                return None;
            }
            let text = (|| {
                if sensitive() {
                    return None;
                }
                let h = GetClipboardData(CF_UNICODETEXT);
                if h.is_null() {
                    return None;
                }
                let p = GlobalLock(h) as *const u16;
                if p.is_null() {
                    return None;
                }
                let most = (GlobalSize(h) / 2).min(MAX_CHARS * 2 + 2);
                let mut n = 0;
                while n < most && *p.add(n) != 0 {
                    n += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                GlobalUnlock(h);
                Some(s)
            })();
            CloseClipboard();
            text
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DestroyWindow, DispatchMessageW, ES_PASSWORD, MSG, PM_REMOVE, PeekMessageW, SendMessageW, TranslateMessage, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };

        /// Uma caixa de texto de verdade, com tudo selecionado; lida pela UI Automation
        /// enquanto esta thread atende as mensagens dela.
        fn read_edit(style: u32, text: &str) -> Sel {
            // Uma caixa por vez: duas leituras em paralelo no mesmo processo se atrapalham no tempo-limite.
            static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            const EM_SETSEL: u32 = 0x00B1;
            let edit = wide("EDIT");
            let body = wide(text);
            // SAFETY: janelas desta thread, destruídas no fim.
            unsafe {
                let top = CreateWindowExW(0, wide("STATIC").as_ptr(), std::ptr::null(), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null());
                let field = CreateWindowExW(0, edit.as_ptr(), body.as_ptr(), WS_CHILD | WS_VISIBLE | style, 0, 0, 280, 40, top, std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null());
                assert!(!field.is_null());
                SendMessageW(field, EM_SETSEL, 0, -1);
                let h = field as isize;
                // Na CI a UI Automation carrega a frio: mais folga que os 150 ms do app.
                let worker = std::thread::spawn(move || read(h, std::time::Duration::from_secs(3)));
                let deadline = Instant::now() + std::time::Duration::from_secs(10);
                while !worker.is_finished() && Instant::now() < deadline {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                let s = if worker.is_finished() { worker.join().unwrap() } else { Sel::None };
                DestroyWindow(field);
                DestroyWindow(top);
                s
            }
        }

        #[test]
        fn campo_de_senha_nunca_e_lido() {
            assert_eq!(read_edit(ES_PASSWORD as u32, "segredo-de-teste"), Sel::Protected);
        }

        #[test]
        fn le_a_selecao_de_uma_caixa_comum() {
            // Sem UI Automation (Windows sem a parte de acessibilidade), não há o que ler.
            match read_edit(0, "texto de teste") {
                Sel::Text(t) => assert_eq!(t, "texto de teste"),
                other => assert_eq!(other, Sel::None),
            }
        }

        #[test]
        fn janela_do_proprio_app_nao_e_de_administrador() {
            let class = wide("STATIC");
            // SAFETY: janela desta thread, destruída no fim.
            unsafe {
                let h = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 10, 10, std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null());
                assert!(!blind(h as isize));
                assert_eq!(root(h as isize), h as isize);
                DestroyWindow(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corta_e_limpa_o_texto() {
        assert_eq!(cut("  oi\u{0007}\r\n tudo\tbem  ", 50), "oi\n tudo\tbem");
        let long = "a".repeat(5000);
        let c = cut(&long, MAX_CHARS);
        assert_eq!(c.chars().count(), MAX_CHARS);
        assert!(c.ends_with('…'));
        // Corta por caractere, não por byte: acento não quebra.
        assert_eq!(cut("ação ação", 5), "ação…");
    }

    #[test]
    fn senha_vence_o_texto() {
        assert_eq!(Sel::from_read(true, Some("segredo".into())), Sel::Protected);
        assert_eq!(Sel::from_read(false, Some("  ".into())), Sel::None);
        assert_eq!(Sel::from_read(false, None), Sel::None);
        assert_eq!(Sel::from_read(false, Some("olá".into())), Sel::Text("olá".into()));
        assert_eq!(Sel::Protected.json("selecao"), serde_json::json!({"protected": true}));
        assert_eq!(Sel::None.json("selecao"), serde_json::json!({}));
        assert_eq!(Sel::Text("x".into()).json("copia"), serde_json::json!({"text": "x", "source": "copia"}));
    }

    #[test]
    fn monta_o_contexto_da_janela() {
        let f = Front { hwnd: 1, app: "Excel".into(), title: "Pasta1 - Excel".into(), blind: false };
        assert_eq!(f.json(true), serde_json::json!({"app": "Excel", "title": "Pasta1 - Excel", "blind": false, "copied": true}));
        // De administrador: só o nome do app.
        let admin = Front { blind: true, title: "C:\\Windows\\system32\\cmd.exe".into(), ..f };
        assert_eq!(admin.json(false), serde_json::json!({"app": "Excel", "title": "", "blind": true, "copied": false}));
    }

    #[test]
    fn copia_recente_vale_por_trinta_segundos() {
        assert!(!fresh(0, 5_000));
        assert!(fresh(1_000, 1_000));
        assert!(fresh(1_000, 31_000));
        assert!(!fresh(1_000, 31_001));
        assert!(!fresh(9_000, 1_000));
    }
}
