//! As janelas abertas no X11, pelo EWMH: `_NET_CLIENT_LIST` (quem a barra de
//! tarefas mostraria), `_NET_ACTIVE_WINDOW` (quem está na frente) e
//! `_NET_WORKAREA` (a tela menos os painéis). Só nomes de programas: nada do
//! conteúdo nem dos títulos das janelas.
//!
//! Fala com o servidor pelo `x11rb` (o mesmo do `global-hotkey`): os erros
//! voltam como valor, sem o tratador global do Xlib, que encerraria o app se
//! uma janela fechasse no meio de uma pergunta. No Wayland a Oficina roda pelo
//! XWayland (`early_env`) e aqui aparecem só os apps que também rodam por ele.

use super::pure;
use crate::system::Win;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, EventMask, Window},
    },
    rust_connection::RustConnection,
};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_CLIENT_LIST,
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_STATE,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WORKAREA,
        _NET_CLOSE_WINDOW,
        WM_CHANGE_STATE,
    }
}

struct X {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
}

impl X {
    fn open() -> Option<X> {
        std::env::var_os("DISPLAY")?;
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        Some(X { conn, root, atoms })
    }

    fn prop(&self, win: Window, prop: u32, kind: AtomEnum) -> Vec<u32> {
        self.conn
            .get_property(false, win, prop, kind, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    /// Manda um pedido ao gerenciador de janelas, como um painel faria.
    fn ask(&self, win: Window, kind: u32, data: [u32; 5]) {
        let ev = ClientMessageEvent::new(32, win, kind, data);
        let _ = self.conn.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev);
        let _ = self.conn.flush();
    }
}

/// Os números de uma resposta de propriedade (vazio se a janela já fechou).
fn v32(c: Option<x11rb::cookie::Cookie<'_, RustConnection, x11rb::protocol::xproto::GetPropertyReply>>) -> Vec<u32> {
    c.and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default()
}

/// Uma conexão só, aberta na primeira vez; sem X11, nada.
fn x() -> Option<&'static Mutex<X>> {
    static CONN: OnceLock<Option<Mutex<X>>> = OnceLock::new();
    CONN.get_or_init(|| X::open().map(Mutex::new)).as_ref()
}

/// O que a última olhada viu além das janelas: a da frente é nossa, a da
/// frente está em tela cheia.
static FRONT: Mutex<(bool, bool)> = Mutex::new((false, false));
/// A área útil publicada pelo gerenciador (`_NET_WORKAREA`).
static WORK: Mutex<Option<Option<pure::Rect>>> = Mutex::new(None);
/// Os monitores (posição e tamanho físicos), para saber onde cada janela está.
static MONITORS: Mutex<Vec<(i32, i32, u32, u32)>> = Mutex::new(Vec::new());

pub fn set_monitors(list: Vec<(i32, i32, u32, u32)>) {
    if let Ok(mut m) = MONITORS.lock() {
        *m = list;
    }
}

/// As janelas de apps abertas, como a barra de tarefas mostraria. `exes`
/// guarda o executável de cada processo entre uma medida e outra.
pub fn windows(exes: &mut HashMap<u32, String>) -> Vec<Win> {
    let Some(x) = x() else { return Vec::new() };
    let Ok(x) = x.lock() else { return Vec::new() };
    let a = &x.atoms;
    let list = x.prop(x.root, a._NET_CLIENT_LIST, AtomEnum::WINDOW);
    let active = x.prop(x.root, a._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).first().copied().unwrap_or(0);
    // Todas as perguntas de uma vez e depois as respostas: uma ida e volta só.
    let c = &x.conn;
    let mut asks = Vec::with_capacity(list.len());
    for &w in &list {
        asks.push((
            w,
            c.get_property(false, w, a._NET_WM_PID, AtomEnum::CARDINAL, 0, 1).ok(),
            c.get_property(false, w, a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, 0, 32).ok(),
            c.get_property(false, w, a._NET_WM_STATE, AtomEnum::ATOM, 0, 32).ok(),
            c.translate_coordinates(w, x.root, 0, 0).ok(),
            c.get_geometry(w).ok(),
        ));
    }
    let monitors = MONITORS.lock().map(|m| m.clone()).unwrap_or_default();
    let me = std::process::id();
    let (mut mine, mut full) = (false, false);
    let mut out = Vec::new();
    let mut pids = std::collections::HashSet::new();
    for (w, pid, kind, state, at, size) in asks {
        let (pid, kind, state) = (v32(pid).first().copied(), v32(kind), v32(state));
        let at = at.and_then(|c| c.reply().ok());
        let size = size.and_then(|c| c.reply().ok());
        if w == active {
            mine = pid == Some(me);
            full = !mine && state.contains(&a._NET_WM_STATE_FULLSCREEN);
        }
        let Some(pid) = pid.filter(|&p| p != me && p != 0) else { continue };
        if !pure::listed(&kind, &state, a._NET_WM_WINDOW_TYPE_NORMAL, a._NET_WM_STATE_SKIP_TASKBAR) {
            continue;
        }
        pids.insert(pid);
        let path = match exes.get(&pid) {
            Some(p) => p.clone(),
            None => {
                let Ok(p) = std::fs::read_link(format!("/proc/{pid}/exe")) else { continue };
                let p = p.to_string_lossy().trim_end_matches(" (deleted)").to_string();
                exes.insert(pid, p.clone());
                p
            }
        };
        let (cx, cy, rect) = match (at, size) {
            (Some(at), Some(s)) => {
                let (x, y) = (at.dst_x as i32, at.dst_y as i32);
                let rect = if state.contains(&a._NET_WM_STATE_HIDDEN) { [0; 4] } else { [x, y, x + s.width as i32, y + s.height as i32] };
                (x + s.width as i32 / 2, y + s.height as i32 / 2, rect)
            }
            _ => (0, 0, [0; 4]),
        };
        out.push(Win { exe: path.to_lowercase(), path, hwnd: w as isize, front: w == active, monitor: pure::monitor_of(cx, cy, &monitors), rect });
    }
    // Processos que já fecharam não ficam guardados.
    exes.retain(|k, _| pids.contains(k));
    if let Ok(mut f) = FRONT.lock() {
        *f = (mine, full);
    }
    out
}

/// A janela da frente é da Oficina (pela última olhada).
pub fn front_is_mine() -> bool {
    FRONT.lock().map(|f| f.0).unwrap_or(false)
}

/// Um app de outro está em tela cheia na frente (vídeo, jogo).
pub fn front_full() -> bool {
    FRONT.lock().map(|f| f.1).unwrap_or(false)
}

/// A área útil da tela, como o gerenciador publica; a primeira vez pergunta,
/// depois o vigia (`watch`) atualiza.
pub fn work() -> Option<pure::Rect> {
    let mut w = WORK.lock().ok()?;
    if w.is_none() {
        *w = Some(read_work());
    }
    (*w).flatten()
}

fn read_work() -> Option<pure::Rect> {
    let x = x()?.lock().ok()?;
    let v = x.prop(x.root, x.atoms._NET_WORKAREA, AtomEnum::CARDINAL);
    (v.len() >= 4 && v[2] > 0 && v[3] > 0).then(|| (v[0] as f64, v[1] as f64, v[2] as f64, v[3] as f64))
}

/// Traz as janelas para a frente, ou as minimiza se o app já estava na frente.
pub fn focus(wins: &[isize], was_front: bool) {
    let Some(x) = x() else { return };
    let Ok(x) = x.lock() else { return };
    // A primeira fica por cima: é pedida por último.
    for &w in wins.iter().rev() {
        if was_front {
            x.ask(w as Window, x.atoms.WM_CHANGE_STATE, [3, 0, 0, 0, 0]);
        } else {
            // Origem 2: um painel pedindo, que o gerenciador atende.
            x.ask(w as Window, x.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]);
        }
    }
}

/// Pede ao app que feche as janelas (ele pode perguntar antes).
pub fn close(wins: &[isize]) -> bool {
    let Some(x) = x() else { return false };
    let Ok(x) = x.lock() else { return false };
    for &w in wins {
        x.ask(w as Window, x.atoms._NET_CLOSE_WINDOW, [0, 2, 0, 0, 0]);
    }
    true
}

/// Minimizada (escondida pelo gerenciador)?
pub fn minimized(w: isize) -> bool {
    let Some(x) = x() else { return false };
    let Ok(x) = x.lock() else { return false };
    x.prop(w as Window, x.atoms._NET_WM_STATE, AtomEnum::ATOM).contains(&x.atoms._NET_WM_STATE_HIDDEN)
}

/// Desce (minimiza) ou sobe a janela de um app (trocar de ambiente).
pub fn show(w: isize, on: bool) {
    focus(&[w], !on);
}

/// Um fio parado esperando o servidor avisar: abriu ou fechou janela, trocou
/// quem está na frente (`changed(false)`) ou mudou a área útil (`changed(true)`).
/// Sem nada acontecendo, não gasta nada; nada é conferido de tempos em tempos.
pub fn watch(changed: impl Fn(bool) + Send + 'static) {
    std::thread::spawn(move || {
        let Some(x) = X::open() else { return };
        let mask = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        if x.conn.change_window_attributes(x.root, &mask).is_err() || x.conn.flush().is_err() {
            return;
        }
        let a = &x.atoms;
        while let Ok(ev) = x.conn.wait_for_event() {
            let Event::PropertyNotify(e) = ev else { continue };
            if e.window != x.root {
                continue;
            }
            if e.atom == a._NET_WORKAREA {
                let v = x.prop(x.root, a._NET_WORKAREA, AtomEnum::CARDINAL);
                let area = (v.len() >= 4 && v[2] > 0 && v[3] > 0).then(|| (v[0] as f64, v[1] as f64, v[2] as f64, v[3] as f64));
                if let Ok(mut w) = WORK.lock() {
                    *w = Some(area);
                }
                changed(true);
            } else if e.atom == a._NET_CLIENT_LIST || e.atom == a._NET_ACTIVE_WINDOW {
                changed(false);
            }
        }
    });
}
