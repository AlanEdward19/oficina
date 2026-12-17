//! O espaço que as janelas maximizadas ocupam. Com a Dock no lugar da barra de
//! tarefas, o Windows continua guardando a faixa dela, vazia. Como no Mac: com a
//! Dock que se esconde, a tela toda é das janelas; com a Dock fixa, elas param nela.

use crate::Edge;

/// (esquerda, cima, direita, baixo), em pixels físicos.
pub type Area = [i32; 4];

/// O que sobra da tela para as janelas. `bar`: a Dock fixa, ou nada se ela se esconde.
pub fn free(screen: Area, bar: Option<Area>, edge: Edge) -> Area {
    let mut a = screen;
    let Some(b) = bar else { return a };
    // Do outro lado da barra fica a mesma folga que ela tem até a borda.
    match edge {
        Edge::Bottom => a[3] = b[1] - (screen[3] - b[3]).max(0),
        Edge::Top => a[1] = b[3] + (b[1] - screen[1]).max(0),
        Edge::Left => a[0] = b[2] + (b[0] - screen[0]).max(0),
        Edge::Right => a[2] = b[0] - (screen[2] - b[2]).max(0),
    }
    // Uma medida estranha não pode espremer as janelas: vale a tela toda.
    let (w, h) = (screen[2] - screen[0], screen[3] - screen[1]);
    let inside = a[0] >= screen[0] && a[1] >= screen[1] && a[2] <= screen[2] && a[3] <= screen[3];
    if inside && a[2] - a[0] >= w / 2 && a[3] - a[1] >= h / 2 { a } else { screen }
}

/// Para onde vai uma janela encostada nas bordas do espaço antigo: só os lados que
/// encostavam acompanham (a maximizada passa uns pixels da borda; metade da tela, não).
pub fn follow(win: Area, old: Area, new: Area) -> Area {
    std::array::from_fn(|i| if (win[i] - old[i]).abs() <= 16 { win[i] + new[i] - old[i] } else { win[i] })
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        sync::Mutex,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Threading::GetCurrentProcessId,
        },
        UI::WindowsAndMessaging::*,
    };

    /// O último pedido e quando: se outro programa desfizer sem parar, não vira briga.
    static LAST: Mutex<Option<(Instant, Vec<(Area, Area)>)>> = Mutex::new(None);

    fn area(r: RECT) -> Area {
        [r.left, r.top, r.right, r.bottom]
    }

    /// Cada monitor e o espaço das janelas nele agora.
    fn now() -> Vec<(Area, Area)> {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> i32 {
            // SAFETY: `out` aponta para a lista de quem chamou, viva até o fim da chamada.
            unsafe {
                let mut i: MONITORINFO = std::mem::zeroed();
                i.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(m, &mut i) != 0 {
                    (*(out as *mut Vec<(Area, Area)>)).push((area(i.rcMonitor), area(i.rcWork)));
                }
            }
            1
        }
        let mut list: Vec<(Area, Area)> = Vec::new();
        // SAFETY: a função só escreve em `list`.
        unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut list as *mut _ as LPARAM) };
        list
    }

    /// Deixa as janelas maximizadas ocuparem `want` (por monitor: tela e espaço).
    pub fn fit(want: &[(Area, Area)]) {
        let have = now();
        let pending: Vec<_> = want.iter().filter_map(|(s, w)| have.iter().find(|(hs, hw)| hs == s && hw != w).map(|(_, hw)| (*hw, *w))).collect();
        if pending.is_empty() {
            return;
        }
        let Ok(mut last) = LAST.lock() else { return };
        if last.as_ref().is_some_and(|(t, w)| t.elapsed() < Duration::from_secs(2) && w == want) {
            return;
        }
        *last = Some((Instant::now(), want.to_vec()));
        for (old, new) in pending {
            let r = RECT { left: new[0], top: new[1], right: new[2], bottom: new[3] };
            // Sem avisar (último 0): com o aviso, o Explorer refaz a conta com a barra dele.
            // SAFETY: o retângulo vive até o fim da chamada.
            if unsafe { SystemParametersInfoW(SPI_SETWORKAREA, 0, &r as *const _ as _, 0) } != 0 {
                move_windows(old, new);
            }
        }
    }

    /// Devolve o espaço da barra de tarefas (a Oficina vai sair ou a Dock foi desligada).
    pub fn release() {
        // Nada foi mudado: nada a devolver. `try_lock` porque também roda numa queda.
        if LAST.try_lock().ok().and_then(|mut l| l.take()).is_none() {
            return;
        }
        let before = now();
        let Some((_, work)) = before.first() else { return };
        let r = RECT { left: work[0], top: work[1], right: work[2], bottom: work[3] };
        // O aviso basta: ao recebê-lo, o Explorer calcula o espaço de novo, de cada tela.
        // SAFETY: como em `fit`.
        unsafe { SystemParametersInfoW(SPI_SETWORKAREA, 0, &r as *const _ as _, SPIF_SENDCHANGE) };
        let until = Instant::now() + Duration::from_millis(600);
        while now() == before && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let after = now();
        for (screen, old) in &before {
            if let Some((_, new)) = after.iter().find(|(s, n)| s == screen && n != old) {
                move_windows(*old, *new);
            }
        }
    }

    /// As janelas maximizadas ou encaixadas (metade da tela) não acompanham sozinhas.
    fn move_windows(old: Area, new: Area) {
        unsafe extern "system" fn each(h: HWND, out: LPARAM) -> i32 {
            // SAFETY: `out` aponta para a lista de quem chamou.
            unsafe { (*(out as *mut Vec<HWND>)).push(h) };
            1
        }
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: só consulta janelas; uma que fechou no meio faz a chamada falhar, e é pulada.
        unsafe {
            EnumWindows(Some(each), &mut all as *mut _ as LPARAM);
            // Só existe do Windows 10 1903 em diante.
            let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
            let arranged = GetProcAddress(GetModuleHandleW(user32.as_ptr()), c"IsWindowArranged".as_ptr() as _)
                .map(|f| std::mem::transmute::<_, unsafe extern "system" fn(HWND) -> i32>(f));
            for h in all {
                let (mut pid, mut r) = (0, std::mem::zeroed::<RECT>());
                GetWindowThreadProcessId(h, &mut pid);
                if pid == GetCurrentProcessId() || IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
                    continue;
                }
                if IsZoomed(h) == 0 && !arranged.is_some_and(|f| f(h) != 0) {
                    continue;
                }
                if GetWindowRect(h, &mut r) == 0 {
                    continue;
                }
                // Só as deste monitor.
                let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                if cx < old[0] || cx >= old[2] || cy < old[1] || cy >= old[3] {
                    continue;
                }
                let (was, to) = (area(r), follow(area(r), old, new));
                if to != was {
                    SetWindowPos(h, std::ptr::null_mut(), to[0], to[1], to[2] - to[0], to[3] - to[1], SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS);
                }
            }
        }
    }
}

#[cfg(windows)]
pub use win::{fit, release};

#[cfg(test)]
mod tests {
    use super::*;

    const TELA: Area = [0, 0, 5120, 1440];

    #[test]
    fn dock_que_se_esconde_libera_a_tela_toda() {
        assert_eq!(free(TELA, None, Edge::Bottom), TELA);
    }

    #[test]
    fn dock_fixa_guarda_so_o_lugar_dela() {
        assert_eq!(free(TELA, Some([2000, 1350, 3000, 1430]), Edge::Bottom), [0, 0, 5120, 1340]);
        assert_eq!(free(TELA, Some([2000, 10, 3000, 90]), Edge::Top), [0, 100, 5120, 1440]);
        assert_eq!(free(TELA, Some([10, 200, 90, 1200]), Edge::Left), [100, 0, 5120, 1440]);
        // Num monitor à esquerda do principal.
        assert_eq!(free([-1920, 0, 0, 1080], Some([-90, 200, -10, 900]), Edge::Right), [-1920, 0, -100, 1080]);
        // Medida sem sentido: a tela toda.
        assert_eq!(free(TELA, Some([0, 100, 10, 120]), Edge::Bottom), TELA);
    }

    #[test]
    fn janela_acompanha_so_do_lado_que_encosta() {
        let antes = [0, 0, 5120, 1392];
        // Maximizada.
        assert_eq!(follow([-8, -8, 5128, 1400], antes, TELA), [-8, -8, 5128, 1448]);
        // Metade esquerda.
        assert_eq!(follow([-7, 0, 2567, 1399], antes, TELA), [-7, 0, 2567, 1447]);
        // Quarto de cima: não encosta embaixo.
        assert_eq!(follow([-7, 0, 2567, 703], antes, TELA), [-7, 0, 2567, 703]);
    }
}
