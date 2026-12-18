//! A tecla Windows sozinha abre o menu da Faísca no lugar do menu Iniciar.
//!
//! Um gancho de teclado numa thread só dele. O gancho vê todas as teclas, mas
//! só pergunta uma coisa: a tecla Windows desceu e subiu sem outra no meio? O
//! que se digita não é guardado nem sai daqui. Com outra tecla no meio
//! (Win+E, Win+L…), tudo segue para o Windows como sempre.
//!
//! Para o Windows não abrir o menu dele, a soltura é trocada por um atalho
//! nosso (Win + uma tecla que não existe em teclado nenhum). Por ser atalho
//! registrado, ele também dá à Oficina o direito de vir para a frente, e dá
//! para digitar a busca na hora.

/// Acompanha a tecla Windows e diz quando ela foi um toque sozinho.
#[derive(Default)]
pub struct Tap {
    alone: bool,
}

impl Tap {
    /// Uma tecla desceu ou subiu. `fresh`: não é a repetição de uma tecla
    /// segurada; `mods`: Ctrl, Alt ou Shift já estavam embaixo.
    /// Verdadeiro quando a tecla Windows acaba de ser solta sozinha.
    pub fn key(&mut self, win: bool, down: bool, fresh: bool, mods: bool) -> bool {
        match (win, down) {
            (true, true) => {
                if fresh {
                    self.alone = !mods;
                }
                false
            }
            (true, false) => std::mem::take(&mut self.alone),
            (false, true) => {
                self.alone = false;
                false
            }
            (false, false) => false,
        }
    }
}

/// A tecla Windows abre o menu da Faísca? Só com a Dock à vista e os menus dela.
pub fn wanted(visible: bool, look: &serde_json::Value) -> bool {
    visible && look.get("menus").and_then(|m| m.as_str()) != Some("windows")
}

/// O atalho "Perguntar sobre esta janela": Win+Shift+F (F de Faísca). Abre o
/// Iniciar já na pergunta, com a janela da frente junto.
pub fn ask_key() -> global_hotkey::hotkey::HotKey {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyF)
}

/// O atalho fica registrado? Só se a pessoa ligou (vem desligado) e com o
/// Iniciar da Faísca no lugar do Windows.
pub fn ask_wanted(visible: bool, look: &serde_json::Value) -> bool {
    wanted(visible, look) && look.get("askkey").and_then(|v| v.as_bool()) == Some(true)
}

pub use win::WinKey;

mod win {
    use super::Tap;
    use std::cell::RefCell;
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOD_NOREPEAT, MOD_WIN, RegisterHotKey, SendInput, UnregisterHotKey,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, KBDLLHOOKSTRUCT, LLKHF_UP, MSG, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_HOTKEY, WM_QUIT,
    };

    /// Código sem tecla: só existe dentro do nosso atalho.
    const GHOST: u16 = 0xE8;
    /// Marca as teclas que nós mesmos mandamos, para não contá-las.
    const OURS: usize = 0x0F_A1_5C_A0;

    thread_local! {
        static TAP: RefCell<Tap> = RefCell::default();
    }

    fn held(vk: u16) -> bool {
        // SAFETY: só leitura.
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Troca a soltura da tecla Windows por "atalho nosso, e aí solta".
    fn release_as_hotkey(win: u16) -> bool {
        let key = |vk: u16, flags: u32| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: OURS } },
        };
        let all = [key(GHOST, 0), key(GHOST, KEYEVENTF_KEYUP), key(win, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY)];
        // SAFETY: três eventos completos, com o tamanho certo.
        unsafe { SendInput(all.len() as u32, all.as_ptr(), std::mem::size_of::<INPUT>() as i32) == all.len() as u32 }
    }

    unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code >= 0 {
            // SAFETY: com código >= 0, o Windows garante a estrutura.
            let k = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
            if k.dwExtraInfo != OURS {
                let vk = k.vkCode as u16;
                let win = vk == VK_LWIN || vk == VK_RWIN;
                let down = k.flags & LLKHF_UP == 0;
                // O estado ainda é o de antes desta tecla: já embaixo é repetição.
                let fresh = win && down && !held(vk);
                let mods = fresh && [VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(held);
                let tapped = TAP.with(|t| t.try_borrow_mut().is_ok_and(|mut t| t.key(win, down, fresh, mods)));
                if tapped && release_as_hotkey(vk) {
                    return 1;
                }
            }
        }
        // SAFETY: passa adiante o que recebeu.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
    }

    pub struct WinKey {
        thread: u32,
    }

    impl WinKey {
        /// `open` roda a cada toque sozinho na tecla Windows.
        pub fn start(open: impl Fn() + Send + 'static) -> Option<WinKey> {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                // SAFETY: o atalho e o gancho são desta thread, que os solta ao sair.
                unsafe {
                    // Sem o atalho, melhor deixar a tecla com o Windows.
                    if RegisterHotKey(std::ptr::null_mut(), 1, MOD_WIN | MOD_NOREPEAT, GHOST as u32) == 0 {
                        return;
                    }
                    let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0);
                    if !h.is_null() {
                        // Toda tecla do computador espera esta thread responder.
                        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                        let _ = tx.send(GetCurrentThreadId());
                        let mut msg: MSG = std::mem::zeroed();
                        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                            if msg.message == WM_HOTKEY {
                                open();
                            }
                        }
                        UnhookWindowsHookEx(h);
                    }
                    UnregisterHotKey(std::ptr::null_mut(), 1);
                }
            });
            let thread = rx.recv_timeout(std::time::Duration::from_secs(3)).ok()?;
            Some(WinKey { thread })
        }
    }

    impl Drop for WinKey {
        fn drop(&mut self) {
            // SAFETY: só pede para a nossa thread terminar.
            unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: bool = true;
    const OTHER: bool = false;

    #[test]
    fn so_o_toque_sozinho_abre_o_menu() {
        let mut t = Tap::default();
        // Toque, e toque segurado (a tecla repete).
        assert!(!t.key(WIN, true, true, false));
        assert!(t.key(WIN, false, false, false));
        t.key(WIN, true, true, false);
        t.key(WIN, true, false, false);
        assert!(t.key(WIN, false, false, false));
        // Win+E, com o E solto antes ou depois.
        t.key(WIN, true, true, false);
        t.key(OTHER, true, false, false);
        t.key(OTHER, false, false, false);
        assert!(!t.key(WIN, false, false, false));
        t.key(WIN, true, true, false);
        t.key(OTHER, true, false, false);
        t.key(WIN, true, false, false);
        assert!(!t.key(WIN, false, false, false));
        // Ctrl já embaixo: é atalho, não toque.
        t.key(WIN, true, true, true);
        assert!(!t.key(WIN, false, false, false));
        // Depois de Win+L a soltura some na tela de bloqueio: o próximo toque vale.
        t.key(WIN, true, true, false);
        t.key(OTHER, true, false, false);
        t.key(WIN, true, true, false);
        assert!(t.key(WIN, false, false, false));
    }

    #[test]
    fn solta_uma_tecla_que_sobrou_de_outro_atalho() {
        let mut t = Tap::default();
        t.key(WIN, true, true, false);
        // Só subir (o dedo que saiu de outra tecla) não é atalho.
        t.key(OTHER, false, false, false);
        assert!(t.key(WIN, false, false, false));
    }

    #[test]
    fn atalho_de_pergunta_vem_desligado() {
        assert!(!ask_wanted(true, &serde_json::Value::Null));
        assert!(!ask_wanted(true, &serde_json::json!({"askkey": false})));
        assert!(ask_wanted(true, &serde_json::json!({"askkey": true})));
        // Sem a Dock ou com os menus do Windows, o atalho sai junto.
        assert!(!ask_wanted(false, &serde_json::json!({"askkey": true})));
        assert!(!ask_wanted(true, &serde_json::json!({"askkey": true, "menus": "windows"})));
        assert_ne!(ask_key().id(), global_hotkey::hotkey::HotKey::new(None, global_hotkey::hotkey::Code::KeyF).id());
    }

    #[test]
    fn segue_a_escolha_de_menus() {
        let look = serde_json::json!({"menus": "windows"});
        assert!(!wanted(true, &look));
        assert!(!wanted(false, &serde_json::Value::Null));
        assert_eq!(wanted(true, &serde_json::Value::Null), true);
    }
}
