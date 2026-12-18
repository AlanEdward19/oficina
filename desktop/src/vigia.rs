//! O que a Dock acompanha no Windows por eventos (`SetWinEventHook`), sem
//! perguntar de tempos em tempos: parado, nada roda.
//!
//! - Uma sobreposição de captura de outro app aparece ou some (`captura`).
//! - Depois de um clique na bandeja: o menu do app abre e fecha, outra janela
//!   vem para a frente. Só nesse intervalo esses avisos vão para o laço.
//!
//! Os avisos chegam na thread que ligou os ganchos (a do laço de eventos), que
//! já tem fila de mensagens.

use crate::captura;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicIsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::*,
    },
};

/// O que mudou, para o laço de eventos.
#[derive(Debug, Clone, Copy)]
pub enum Sinal {
    /// Uma sobreposição de captura cobriu esta área da tela (pixels físicos), ou sumiu.
    Captura(Option<captura::Rect>),
    /// Abriu (com o processo) ou fechou um menu.
    Menu(bool, u32),
    /// Outra janela veio para a frente: o processo e se é uma janela com título.
    Frente { pid: u32, window: bool },
}

static SINK: Mutex<Option<Box<dyn Fn(Sinal) + Send>>> = Mutex::new(None);
/// Acompanhando um clique da bandeja: menus e janela da frente interessam.
static TRAY: AtomicBool = AtomicBool::new(false);
/// A sobreposição aberta agora (0: nenhuma) e o gancho que espera ela sumir.
static OVERLAY: AtomicIsize = AtomicIsize::new(0);
static OVERLAY_HOOK: AtomicIsize = AtomicIsize::new(0);

fn tell(s: Sinal) {
    if let Ok(g) = SINK.lock()
        && let Some(f) = g.as_ref()
    {
        f(s);
    }
}

/// Liga os ganchos. Chame na thread do laço de eventos, uma vez.
pub fn start(send: impl Fn(Sinal) + Send + 'static) {
    let Ok(mut g) = SINK.lock() else { return };
    if g.is_some() {
        return;
    }
    *g = Some(Box::new(send));
    drop(g);
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    // SAFETY: ganchos fora do processo, avisados nesta thread pela fila de mensagens.
    unsafe {
        // Janela da frente e menus (3 a 7): acontecem no ritmo da pessoa.
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MENUPOPUPEND, std::ptr::null_mut(), Some(event), 0, 0, flags);
        // Janela que aparece: a sobreposição pode surgir sem pegar o foco.
        SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, std::ptr::null_mut(), Some(event), 0, 0, flags);
    }
}

/// Liga ou desliga o acompanhamento de um clique da bandeja.
pub fn follow_tray(on: bool) {
    TRAY.store(on, Ordering::Relaxed);
}

/// A sobreposição de captura ainda está à vista? (Para conferir de carona no
/// laço, caso o aviso de que ela sumiu se perca.)
pub fn overlay_alive() -> bool {
    let h = OVERLAY.load(Ordering::Relaxed);
    // SAFETY: só leitura; uma janela que fechou devolve falso.
    h != 0 && unsafe { IsWindow(h as HWND) != 0 && IsWindowVisible(h as HWND) != 0 }
}

/// A sobreposição sumiu: esquece e avisa.
pub fn overlay_gone() {
    if OVERLAY.swap(0, Ordering::Relaxed) == 0 {
        return;
    }
    let hook = OVERLAY_HOOK.swap(0, Ordering::Relaxed);
    if hook != 0 {
        // SAFETY: gancho nosso, ligado em `overlay_check`.
        unsafe { UnhookWinEvent(hook as HWINEVENTHOOK) };
    }
    tell(Sinal::Captura(None));
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: só leitura; janela fechada dá 0.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn exe_of(pid: u32) -> String {
    // SAFETY: handle com o mínimo de acesso, fechado antes de sair.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok != 0 { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() }
    }
}

/// Uma janela de primeiro nível apareceu ou veio para a frente: é uma
/// sobreposição de captura? `shown`: veio de "apareceu", que só interessa se
/// ela fica sempre no topo (é o caso comum, e o mais barato de descartar).
unsafe fn overlay_check(hwnd: HWND, shown: bool) {
    // SAFETY: só leituras de janela, monitor e processo; tudo falha sem dano se ela fechou.
    unsafe {
        if GetAncestor(hwnd, GA_ROOT) != hwnd {
            return;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if shown && ex & captura::WS_EX_TOPMOST == 0 {
            return;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetWindowRect(hwnd, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return;
        }
        let (rect, m) = ((r.left, r.top, r.right, r.bottom), mi.rcMonitor);
        let monitor = (m.left, m.top, m.right, m.bottom);
        if !captura::shape(style, ex, rect, monitor) {
            return;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(hwnd, cls.as_mut_ptr(), 64).max(0) as usize;
        let pid = pid_of(hwnd);
        if !captura::overlay(&String::from_utf16_lossy(&cls[..n]), &exe_of(pid), style, ex, rect, monitor) {
            return;
        }
        let before = OVERLAY.swap(hwnd as isize, Ordering::Relaxed);
        if before == hwnd as isize {
            return;
        }
        let old = OVERLAY_HOOK.swap(0, Ordering::Relaxed);
        if old != 0 {
            UnhookWinEvent(old as HWINEVENTHOOK);
        }
        // Só deste processo: esconder e fechar janelas (0x8001 a 0x8003).
        let hook = SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, std::ptr::null_mut(), Some(event), pid, 0, WINEVENT_OUTOFCONTEXT);
        OVERLAY_HOOK.store(hook as isize, Ordering::Relaxed);
        tell(Sinal::Captura(Some(rect)));
    }
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, ev: u32, hwnd: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if hwnd.is_null() {
        return;
    }
    let whole = obj == OBJID_WINDOW && child == CHILDID_SELF as i32;
    // SAFETY: só leituras de janelas que o sistema acabou de avisar.
    unsafe {
        match ev {
            EVENT_SYSTEM_FOREGROUND => {
                let ov = OVERLAY.load(Ordering::Relaxed);
                if ov != 0 && ov != hwnd as isize && !overlay_alive() {
                    overlay_gone();
                }
                overlay_check(hwnd, false);
                if TRAY.load(Ordering::Relaxed) {
                    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                    let window = IsWindowVisible(hwnd) != 0 && style & captura::WS_CAPTION == captura::WS_CAPTION;
                    tell(Sinal::Frente { pid: pid_of(hwnd), window });
                }
            }
            EVENT_SYSTEM_MENUPOPUPSTART if TRAY.load(Ordering::Relaxed) => tell(Sinal::Menu(true, pid_of(hwnd))),
            EVENT_SYSTEM_MENUPOPUPEND if TRAY.load(Ordering::Relaxed) => tell(Sinal::Menu(false, 0)),
            EVENT_OBJECT_SHOW if whole => overlay_check(hwnd, true),
            EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY if whole && hwnd as isize == OVERLAY.load(Ordering::Relaxed) => overlay_gone(),
            _ => {}
        }
    }
}
