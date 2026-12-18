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

/// Muda o tamanho da janela, inclusive para menor. O GTK prende a janela não
/// redimensionável no tamanho que ela já teve (mínimo = máximo nas dicas ao
/// gerenciador de janelas): crescer pega, encolher não, e a barra passava da
/// borda da tela. Aqui a janela é redimensionável só para o GTK, com mínimo e
/// máximo no tamanho pedido: a pessoa continua sem conseguir puxar a borda.
pub fn fit(win: &tao::window::Window, size: impl Into<tao::dpi::Size>) {
    let (w, h): (i32, i32) = size.into().to_logical::<f64>(win.scale_factor()).cast::<i32>().into();
    let g = win.gtk_window();
    // Mesmo tamanho: nada a fazer. Refazer as dicas faria o GTK medir e pintar
    // a página de novo.
    if g.is_resizable() && g.size() == (w, h) {
        return;
    }
    let hints = gtk::gdk::Geometry::new(w, h, w, h, 0, 0, 0, 0, 0.0, 0.0, gtk::gdk::Gravity::NorthWest);
    g.set_resizable(true);
    g.set_geometry_hints(None::<&gtk::Window>, Some(&hints), gtk::gdk::WindowHints::MIN_SIZE | gtk::gdk::WindowHints::MAX_SIZE);
    g.resize(w, h);
}
