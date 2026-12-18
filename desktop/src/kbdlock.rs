//! "Travar o teclado": por alguns segundos nenhuma tecla chega aos apps (para
//! limpar o teclado ou deixar uma criança mexer). O mouse continua valendo e
//! destrava antes. Só no Windows: um gancho WH_KEYBOARD_LL engole as teclas
//! (Ctrl+Alt+Del é do sistema e sempre passa). Nada roda com o teclado livre.

use std::sync::atomic::{AtomicU32, Ordering};

/// A linha que segura o gancho: 0 = livre, `STARTING` = subindo.
static THREAD: AtomicU32 = AtomicU32::new(0);
const STARTING: u32 = u32::MAX;

/// Quanto tempo trava, dentro de limites seguros (5 s a 2 min).
pub fn secs(asked: &str) -> u64 {
    asked.trim().parse::<u64>().unwrap_or(30).clamp(5, 120)
}

pub fn locked() -> bool {
    THREAD.load(Ordering::SeqCst) != 0
}

/// Trava por `secs` segundos; `done` roda quando destravar. Falso se já está travado.
#[cfg(windows)]
pub fn lock(secs: u64, done: impl FnOnce() + Send + 'static) -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if THREAD.compare_exchange(0, STARTING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return false;
    }
    std::thread::spawn(move || unsafe {
        let mut msg: MSG = std::mem::zeroed();
        // Cria a fila da linha antes de dizer quem ela é: o "destravar" chega nela.
        PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(swallow), GetModuleHandleW(std::ptr::null()), 0);
        if !hook.is_null() {
            SetTimer(std::ptr::null_mut(), 0, (secs * 1000) as u32, None);
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_TIMER {
                    break;
                }
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(hook);
        }
        THREAD.store(0, Ordering::SeqCst);
        done();
    });
    true
}

#[cfg(not(windows))]
pub fn lock(_secs: u64, _done: impl FnOnce() + Send + 'static) -> bool {
    false
}

/// Destrava já.
pub fn unlock() {
    let t = THREAD.load(Ordering::SeqCst);
    #[cfg(windows)]
    if t != 0 && t != STARTING {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(t, windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT, 0, 0) };
    }
    #[cfg(not(windows))]
    let _ = t;
}

#[cfg(windows)]
unsafe extern "system" fn swallow(code: i32, w: windows_sys::Win32::Foundation::WPARAM, l: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, HC_ACTION};
    if code == HC_ACTION as i32 {
        return 1;
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tempo_seguro() {
        assert_eq!(secs("30"), 30);
        assert_eq!(secs("1"), 5);
        assert_eq!(secs("9999"), 120);
        assert_eq!(secs("x"), 30);
        assert!(!locked());
    }
}
