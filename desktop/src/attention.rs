//! Apps que pedem atenção: o ícone pula, como na Dock do macOS.
//!
//! No Windows, quem pede atenção chama `FlashWindowEx`, e o Windows avisa as
//! janelas registradas como "do shell" (`RegisterShellHookWindow`) com
//! `HSHELL_FLASH`. Uma thread com uma janela que nunca aparece espera esse aviso
//! parada no `GetMessage`: nada é conferido de tempos em tempos. A marca sai
//! quando a janela vem para a frente ou fecha.
//!
//! No Linux (X11) o pedido é o estado `_NET_WM_STATE_DEMANDS_ATTENTION` ou a dica
//! de urgência do `WM_HINTS`, lidos junto com a lista de janelas: veja `demands`.

use std::collections::HashSet;

/// O que um aviso do shell significa para a marca de atenção.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Shell {
    /// A janela piscou na barra (pede atenção).
    Flash,
    /// A janela veio para a frente ou fechou: a marca sai.
    Calm,
}

/// `HSHELL_FLASH` é `HSHELL_REDRAW` com o bit alto; `HSHELL_REDRAW` sozinho é
/// só o título que mudou e não conta.
pub fn shell_event(code: usize) -> Option<Shell> {
    const DESTROYED: usize = 2;
    const ACTIVATED: usize = 4;
    const RUDE_ACTIVATED: usize = 0x8004;
    const FLASH: usize = 0x8006;
    match code {
        FLASH => Some(Shell::Flash),
        ACTIVATED | RUDE_ACTIVATED | DESTROYED => Some(Shell::Calm),
        _ => None,
    }
}

/// As janelas que pedem atenção agora.
#[derive(Default, Debug)]
pub struct Marks {
    set: HashSet<isize>,
}

impl Marks {
    /// Verdadeiro se mudou (a página precisa saber).
    pub fn apply(&mut self, hwnd: isize, ev: Shell) -> bool {
        match ev {
            Shell::Flash => self.set.insert(hwnd),
            Shell::Calm => self.set.remove(&hwnd),
        }
    }
    /// Janela na frente não pede mais nada; janela que sumiu sai da lista.
    /// Verdadeiro se mudou.
    pub fn settle(&mut self, front: Option<isize>, alive: &dyn Fn(isize) -> bool) -> bool {
        let before = self.set.len();
        self.set.retain(|h| Some(*h) != front && alive(*h));
        before != self.set.len()
    }
    pub fn has(&self, hwnd: isize) -> bool {
        self.set.contains(&hwnd)
    }
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }
}

/// Linux: a janela pede atenção pelo estado EWMH ou pela urgência do ICCCM
/// (bit 8 de `WM_HINTS.flags`). `states` são os nomes dos átomos de `_NET_WM_STATE`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn demands(states: &[&str], hint_flags: Option<u32>) -> bool {
    const URGENCY: u32 = 1 << 8;
    states.contains(&"_NET_WM_STATE_DEMANDS_ATTENTION") || hint_flags.is_some_and(|f| f & URGENCY != 0)
}

pub type Shared = std::sync::Arc<std::sync::Mutex<Marks>>;

/// Liga o ouvido. `changed` roda (na thread dele) quando a lista muda.
#[cfg(windows)]
pub fn listen(marks: Shared, changed: impl Fn() + Send + 'static) {
    win::listen(marks, Box::new(changed));
}

#[cfg(not(windows))]
pub fn listen(_marks: Shared, _changed: impl Fn() + Send + 'static) {}

#[cfg(windows)]
mod win {
    use super::{Shared, shell_event};
    use std::cell::RefCell;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, RegisterShellHookWindow, RegisterWindowMessageW, TranslateMessage, WNDCLASSW, WS_EX_TOOLWINDOW,
        WS_POPUP,
    };

    struct Ear {
        msg: u32,
        marks: Shared,
        changed: Box<dyn Fn() + Send>,
    }

    thread_local! {
        static EAR: RefCell<Option<Ear>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let heard = EAR.with(|e| {
            let e = e.borrow();
            let Some(e) = e.as_ref().filter(|e| e.msg == msg) else { return false };
            if let Some(ev) = shell_event(wp)
                && e.marks.lock().is_ok_and(|mut m| m.apply(lp, ev))
            {
                (e.changed)();
            }
            true
        });
        if heard {
            return 0;
        }
        // SAFETY: o resto segue o caminho normal.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    pub fn listen(marks: Shared, changed: Box<dyn Fn() + Send>) {
        std::thread::spawn(move || {
            let class: Vec<u16> = "OficinaAtencao\0".encode_utf16().collect();
            let name: Vec<u16> = "SHELLHOOK\0".encode_utf16().collect();
            // SAFETY: a classe e a janela são desta thread, que fica no laço de mensagens até o app sair.
            unsafe {
                let inst = GetModuleHandleW(std::ptr::null());
                let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
                RegisterClassW(&wc);
                // Janela comum que nunca aparece: as só de mensagens não recebem os avisos do shell.
                let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
                if hwnd.is_null() {
                    return;
                }
                let msg = RegisterWindowMessageW(name.as_ptr());
                EAR.with(|e| *e.borrow_mut() = Some(Ear { msg, marks, changed }));
                if RegisterShellHookWindow(hwnd) == 0 {
                    return;
                }
                let mut m: MSG = std::mem::zeroed();
                while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_o_flash_marca() {
        assert_eq!(shell_event(0x8006), Some(Shell::Flash));
        // Título que mudou não é pedido de atenção.
        assert_eq!(shell_event(6), None);
        assert_eq!(shell_event(4), Some(Shell::Calm));
        assert_eq!(shell_event(0x8004), Some(Shell::Calm));
        assert_eq!(shell_event(2), Some(Shell::Calm));
        assert_eq!(shell_event(1), None);
    }

    #[test]
    fn marca_sai_na_frente_ou_ao_fechar() {
        let mut m = Marks::default();
        assert!(m.apply(10, Shell::Flash));
        // Piscar de novo não é novidade.
        assert!(!m.apply(10, Shell::Flash));
        assert!(m.apply(20, Shell::Flash));
        assert!(!m.settle(None, &|_| true));
        assert!(m.settle(Some(10), &|_| true));
        assert!(!m.has(10) && m.has(20));
        assert!(m.settle(None, &|h| h != 20));
        assert!(m.is_empty());
        assert!(!m.apply(30, Shell::Calm));
    }

    #[test]
    fn linux_estado_ou_urgencia() {
        assert!(demands(&["_NET_WM_STATE_DEMANDS_ATTENTION"], None));
        assert!(demands(&[], Some(0x100)));
        assert!(!demands(&["_NET_WM_STATE_HIDDEN"], Some(0x3)));
    }
}
