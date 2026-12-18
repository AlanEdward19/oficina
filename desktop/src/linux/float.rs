//! As janelas da Oficina que não são janelas de app: a Dock, a Faísca e a ilha.
//! Ficam fora da barra de tarefas e do Alt+Tab e aparecem em toda área de
//! trabalho. A ilha ainda vai como painel (`_NET_WM_WINDOW_TYPE_DOCK` no X11):
//! o gerenciador a deixa por cima, sem moldura nem sombra, e não a põe na lista.
//! No Wayland puro esses pedidos não valem; por isso a Oficina prefere o
//! XWayland (`early_env`).

use gtk::prelude::*;
use tao::platform::unix::WindowExtUnix;

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    /// A pílula dos agentes, no topo.
    Ilha,
    /// A Dock e a janela da Faísca.
    Bar,
}

/// Chame antes de a janela aparecer: o tipo é lido quando ela é mostrada.
pub fn float(win: &tao::window::Window, role: Role) {
    let w = win.gtk_window();
    w.set_skip_taskbar_hint(true);
    w.set_skip_pager_hint(true);
    w.stick();
    if role == Role::Ilha {
        w.set_type_hint(gtk::gdk::WindowTypeHint::Dock);
        // Aparecer não tira o foco de quem está digitando.
        w.set_focus_on_map(false);
    }
}
