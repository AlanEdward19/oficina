//! O Linux com a mesma Dock, ilha e menus do Windows.
//!
//! - `x11`: janelas abertas, a da frente, tela cheia e área útil (EWMH).
//! - `float`: a Dock, a Faísca e a ilha fora da barra de tarefas; a ilha como painel.
//! - `desk`: recentes, volume, energia, ajustes e ícones para os menus próprios.
//! - `pure`: as contas e leituras de texto, testadas em todo sistema.
//!
//! O `main.rs` só chama daqui: cada coisa do Linux mora neste módulo.

// Também fora do Linux: o `.desktop` da Dock e os testes usam.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod pure;
#[cfg(target_os = "linux")]
mod desk;
#[cfg(target_os = "linux")]
mod float;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
pub use {desk::*, float::*, x11::*};

/// Antes de qualquer thread e do GTK: numa sessão Wayland com XWayland, a
/// Oficina roda pelo X11, onde a Dock e a ilha escolhem o lugar e ficam por
/// cima. `OFICINA_WAYLAND=1` deixa no Wayland puro.
#[cfg(target_os = "linux")]
pub fn early_env() {
    let has = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if pure::prefer_x11(has("WAYLAND_DISPLAY"), has("DISPLAY"), has("GDK_BACKEND"), std::env::var_os("OFICINA_WAYLAND").is_some_and(|v| v == "1")) {
        // SAFETY: chamado no começo do `main`, antes de existir outra thread.
        unsafe { std::env::set_var("GDK_BACKEND", "x11") };
    }
}

/// A área útil de um monitor (pixels físicos), descontando os painéis do
/// ambiente; sem essa informação, uma faixa de 48 pt embaixo.
#[cfg(target_os = "linux")]
pub fn monitor_area(origin: (i32, i32), size: (u32, u32), scale: f64) -> pure::Rect {
    pure::work_area((origin.0 as f64, origin.1 as f64, size.0 as f64, size.1 as f64), work(), 48.0 * scale)
}
