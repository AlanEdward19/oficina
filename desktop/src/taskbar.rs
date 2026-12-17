//! As opções da barra de tarefas do Windows que a Dock segue: em que monitores
//! aparecer e em qual deles mostrar cada janela aberta. E o aviso, na hora, de
//! que elas (ou o papel de parede) mudaram, sem ficar perguntando.

/// Em que Docks uma janela aberta aparece.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Place {
    /// Em todas.
    #[default]
    All,
    /// Na do monitor principal e na de onde ela está.
    MainAndHere,
    /// Só na de onde ela está.
    Here,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefs {
    /// Barra em todos os monitores (não só no principal).
    pub all_screens: bool,
    pub windows: Place,
    /// O Windows pode lembrar dos arquivos abertos há pouco.
    pub recent: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { all_screens: true, windows: Place::All, recent: true }
    }
}

impl Prefs {
    /// O que vale: a escolha feita nos Ajustes da Dock ou, sem ela, a do Windows.
    pub fn with_look(mut self, look: &serde_json::Value) -> Prefs {
        match look.get("screens").and_then(|v| v.as_str()) {
            Some("todos") => self.all_screens = true,
            Some("principal") => self.all_screens = false,
            _ => {}
        }
        match look.get("windows_on").and_then(|v| v.as_str()) {
            Some("todas") => self.windows = Place::All,
            Some("principal") => self.windows = Place::MainAndHere,
            Some("onde") => self.windows = Place::Here,
            _ => {}
        }
        self
    }

    /// Para a página mostrar o que "Como no Windows" quer dizer agora.
    pub fn json(&self, screens: usize) -> String {
        let windows = match self.windows {
            Place::All => "todas",
            Place::MainAndHere => "principal",
            Place::Here => "onde",
        };
        serde_json::json!({"screens": if self.all_screens { "todos" } else { "principal" }, "windows_on": windows, "monitors": screens}).to_string()
    }
}

/// A janela aparece nesta Dock? `docks`: quantas estão à vista. Com uma só,
/// ela mostra tudo: não há outra onde procurar.
pub fn shows(place: Place, docks: usize, main: bool, here: bool) -> bool {
    docks < 2 || here || place == Place::All || (place == Place::MainAndHere && main)
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::com::wide;
    use windows_sys::Win32::{
        Foundation::{INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
        Storage::FileSystem::{FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindFirstChangeNotificationW, FindNextChangeNotification},
        System::{
            Registry::{HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_DWORD, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW},
            Threading::{CreateEventW, INFINITE, WaitForMultipleObjects},
        },
    };

    const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

    fn dword(name: &str) -> Option<u32> {
        let (key, name) = (wide(ADVANCED), wide(name));
        let (mut v, mut n) = (0u32, 4u32);
        // SAFETY: o buffer é o de um DWORD e a API recusa outro tipo.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut v as *mut u32 as _, &mut n) };
        (r == 0).then_some(v)
    }

    pub fn read() -> Prefs {
        Prefs {
            all_screens: dword("MMTaskbarEnabled") != Some(0),
            windows: match dword("MMTaskbarMode") {
                Some(1) => Place::MainAndHere,
                Some(2) => Place::Here,
                _ => Place::All,
            },
            recent: dword("Start_TrackDocs") != Some(0),
        }
    }

    /// Chama `changed` quando a barra de tarefas ou o papel de parede mudam. A
    /// thread dorme no sistema até lá: não custa nada parada.
    pub fn watch(changed: impl Fn() -> bool + Send + 'static) {
        std::thread::spawn(move || {
            let mut keys: Vec<(HKEY, _)> = Vec::new();
            let mut waits = Vec::new();
            for path in [ADVANCED, r"Control Panel\Desktop", r"Control Panel\Colors", r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers"] {
                let p = wide(path);
                let mut key: HKEY = std::ptr::null_mut();
                // SAFETY: caminho terminado em zero; chave e evento vivem até o processo acabar.
                unsafe {
                    if RegOpenKeyExW(HKEY_CURRENT_USER, p.as_ptr(), 0, KEY_NOTIFY, &mut key) != 0 {
                        continue;
                    }
                    let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
                    if event.is_null() || RegNotifyChangeKeyValue(key, 1, REG_NOTIFY_CHANGE_LAST_SET, event, 1) != 0 {
                        continue;
                    }
                    keys.push((key, event));
                    waits.push(event);
                }
            }
            // O rodízio de fotos troca a cópia nesta pasta sem mexer no registro.
            if let Some(dir) = std::env::var_os("APPDATA") {
                let dir = wide(&format!(r"{}\Microsoft\Windows\Themes", dir.to_string_lossy()));
                // SAFETY: como acima.
                let h = unsafe { FindFirstChangeNotificationW(dir.as_ptr(), 0, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME) };
                if h != INVALID_HANDLE_VALUE {
                    waits.push(h);
                }
            }
            if waits.is_empty() {
                return;
            }
            loop {
                // SAFETY: todos os identificadores da lista são válidos.
                let r = unsafe { WaitForMultipleObjects(waits.len() as u32, waits.as_ptr(), 0, INFINITE) };
                let i = r.wrapping_sub(WAIT_OBJECT_0) as usize;
                if i >= waits.len() {
                    return;
                }
                // O Windows grava várias coisas de uma vez: espera assentar. O
                // aviso é pedido de novo antes de ler, para não perder nenhum.
                std::thread::sleep(std::time::Duration::from_millis(250));
                // SAFETY: os mesmos identificadores de antes.
                unsafe {
                    match keys.get(i) {
                        Some((key, event)) => {
                            if RegNotifyChangeKeyValue(*key, 1, REG_NOTIFY_CHANGE_LAST_SET, *event, 1) != 0 {
                                return;
                            }
                        }
                        None => {
                            FindNextChangeNotification(waits[i]);
                        }
                    }
                }
                if !changed() {
                    return;
                }
            }
        });
    }
}

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
pub fn read() -> Prefs {
    Prefs::default()
}
#[cfg(not(windows))]
pub fn watch(_changed: impl Fn() -> bool + Send + 'static) {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn janela_so_onde_esta() {
        // Dock principal e janela no outro monitor.
        assert!(shows(Place::All, 2, true, false));
        assert!(shows(Place::MainAndHere, 2, true, false));
        assert!(!shows(Place::Here, 2, true, false));
        // Dock do outro monitor e janela no principal.
        assert!(!shows(Place::MainAndHere, 2, false, false));
        assert!(shows(Place::Here, 2, false, true));
        // Uma Dock só mostra tudo.
        assert!(shows(Place::Here, 1, true, false));
    }

    #[test]
    fn ajuste_da_dock_vale_mais_que_o_do_windows() {
        let win = Prefs { all_screens: false, windows: Place::Here, recent: true };
        assert_eq!(win.with_look(&json!({})), win);
        assert_eq!(win.with_look(&json!({"screens": null, "windows_on": null})), win);
        let p = win.with_look(&json!({"screens": "todos", "windows_on": "principal"}));
        assert!(p.all_screens && p.windows == Place::MainAndHere);
    }
}
