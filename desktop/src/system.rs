//! O que a Dock precisa saber do sistema: janelas abertas (para o pontinho
//! embaixo do app e para trazer a janela em vez de abrir outra), processador,
//! memória, rede, bateria, Lixeira e Downloads. Só nomes de programas e contagens:
//! nada do conteúdo das janelas.

use serde::Serialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

/// Uma janela de app aberta, como a barra de tarefas mostraria.
#[derive(Clone, Debug)]
pub struct Win {
    /// Caminho do executável, em minúsculas (para comparar).
    pub exe: String,
    /// Caminho como o sistema escreve (para abrir e tirar o ícone).
    pub path: String,
    pub hwnd: isize,
    pub front: bool,
    /// O monitor onde ela está (minimizada, onde estava).
    pub monitor: isize,
    /// Onde ela está na tela, em pixels físicos (x0, y0, x1, y1); zeros se minimizada.
    pub rect: [i32; 4],
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub wins: Vec<Win>,
    /// Nome bonito de cada executável aberto ("Calculadora", não "calc").
    pub names: HashMap<String, String>,
    pub cpu: Option<f64>,
    pub mem: Option<f64>,
    pub battery: Option<Battery>,
    pub trash: u64,
    /// Arquivos que chegaram em Downloads desde a última olhada.
    pub downloads: usize,
    /// Bytes por segundo recebidos e enviados (só com o widget Rede na Dock).
    pub net: Option<(f64, f64)>,
    /// Layout do teclado em uso, como "pt-BR" (só com o widget Layout na Dock).
    pub kbd: Option<String>,
    /// Um app de outro está em tela cheia (vídeo, jogo): a ilha se esconde.
    pub full: bool,
}

/// Mede de tempos em tempos. Guarda o que precisa entre uma medida e outra.
#[derive(Default)]
pub struct Sampler {
    cpu_last: Option<(u64, u64)>,
    names: HashMap<String, String>,
    /// A última janela de outro app que esteve na frente: clicar na Dock a põe
    /// na frente por um instante, e o app que estava lá continua sendo "o da frente".
    last_front: isize,
    /// Executável de cada processo com janela, para não abrir o processo a cada medida.
    exes: HashMap<u32, String>,
    /// Lixeira, Downloads e bateria mudam devagar e custam mais (a Lixeira percorre
    /// todas as unidades): medidos a cada `SLOW` medidas, ou quando Downloads foi visto.
    slow: Option<(Option<Battery>, u64, usize, u64)>,
    count: u32,
    /// A Lixeira só é contada de novo (uns 100 ms de processador no Windows) quando
    /// as pastas dela mudam, ou a cada `TRASH_AGAIN` por garantia.
    trash_seen: Option<(u128, Instant)>,
    /// O último processador medido e quando: ele só vai à Dock a cada 5 s.
    cpu_pct: Option<f64>,
    cpu_at: Option<Instant>,
    /// A última medida foi com a Dock escondida: a próxima à vista refaz as lentas.
    was_hidden: bool,
    /// Downloads só é percorrida de novo quando a pasta muda ou a hora vista muda.
    downloads_seen: Option<(u128, u64, usize)>,
    net_last: Option<(u64, u64, Instant)>,
    kbd_last: Option<String>,
}

/// De quantas em quantas medidas (de 1,5 s) olhar Lixeira, Downloads e bateria.
const SLOW: u32 = 6;
/// A Lixeira é recontada, mesmo sem mudar, só de tanto em tanto.
const TRASH_AGAIN: std::time::Duration = std::time::Duration::from_secs(600);
/// O processador vai à Dock a cada 5 s (`cpu_shown` no app); medir mais que isso é à toa.
const CPU_EVERY: std::time::Duration = std::time::Duration::from_millis(4500);

impl Sampler {
    /// `want_net`: medir a rede (o widget Rede está na Dock); `want_kbd`: ler o
    /// layout do teclado (o widget Layout está na Dock). `hidden`: nenhuma Dock à
    /// vista; só vale o que o app usa sem ela (janelas, tela cheia) e o resto
    /// fica como estava até ela voltar.
    pub fn sample(&mut self, downloads_seen: u64, want_net: bool, want_kbd: bool, hidden: bool) -> Sample {
        let mut wins = windows(&mut self.exes);
        if let Some(w) = wins.iter().find(|w| w.front) {
            self.last_front = w.hwnd;
        } else if foreground_is_mine() {
            for w in wins.iter_mut().filter(|w| w.hwnd == self.last_front) {
                w.front = true;
            }
        }
        for w in &wins {
            if !self.names.contains_key(&w.exe) {
                self.names.insert(w.exe.clone(), app_name(&w.path));
            }
        }
        let names = wins.iter().filter_map(|w| self.names.get(&w.exe).map(|n| (w.exe.clone(), n.clone()))).collect();
        // Entre uma medida e outra vale a média do intervalo todo, então medir de
        // 5 em 5 s (e nada com a Dock escondida) não perde nada.
        if !hidden && self.cpu_at.is_none_or(|t| t.elapsed() >= CPU_EVERY) {
            self.cpu_at = Some(Instant::now());
            self.cpu_pct = cpu_times().and_then(|(idle, total)| {
                let pct = self.cpu_last.and_then(|(i0, t0)| {
                    let (di, dt) = (idle.saturating_sub(i0), total.saturating_sub(t0));
                    (dt > 0).then(|| 100.0 * (1.0 - di as f64 / dt as f64))
                });
                self.cpu_last = Some((idle, total));
                pct
            });
        }
        let stale = !hidden && (self.was_hidden || self.count.is_multiple_of(SLOW) || self.slow.as_ref().is_none_or(|s| s.3 != downloads_seen));
        self.was_hidden = hidden;
        self.count = self.count.wrapping_add(1);
        if stale {
            let trash = self.trash();
            let downloads = self.downloads(downloads_seen);
            self.slow = Some((battery(), trash, downloads, downloads_seen));
        }
        let (battery, trash, downloads, _) = self.slow.clone().unwrap_or_default();
        let net = if want_net && !hidden { net_bytes().and_then(|(rx, tx)| self.net_rate(rx, tx, Instant::now())) } else { self.net_last = None; None };
        // No Windows a leitura é uma chamada barata; no Linux é um programa,
        // então só nas medidas lentas. Com a Dock na frente vale o último.
        if !want_kbd {
            self.kbd_last = None;
        } else if !hidden && (cfg!(windows) || stale || self.kbd_last.is_none()) && !foreground_is_mine() {
            self.kbd_last = keyboard_layout().or(self.kbd_last.take());
        }
        Sample { wins, names, cpu: self.cpu_pct, mem: memory(), battery, trash, downloads, net, kbd: self.kbd_last.clone(), full: front_full() }
    }

    fn trash(&mut self) -> u64 {
        let stamp = trash_stamp();
        let fresh = self.trash_seen.is_some_and(|(s, at)| stamp.is_some_and(|n| n == s) && at.elapsed() < TRASH_AGAIN);
        match (fresh, self.slow.as_ref()) {
            (true, Some(slow)) => slow.1,
            _ => {
                let n = trash_count();
                self.trash_seen = stamp.map(|s| (s, Instant::now()));
                n
            }
        }
    }

    fn downloads(&mut self, seen: u64) -> usize {
        let Some(dir) = downloads_dir() else { return 0 };
        let stamp = dir_stamp(&dir);
        if let Some((s, at, n)) = self.downloads_seen {
            if s == stamp && at == seen && stamp != 0 {
                return n;
            }
        }
        let n = count_newer(&dir, seen);
        self.downloads_seen = Some((stamp, seen, n));
        n
    }

    /// Velocidade desde a última medida, a partir dos totais da placa.
    fn net_rate(&mut self, rx: u64, tx: u64, now: Instant) -> Option<(f64, f64)> {
        let r = self.net_last.and_then(|(r0, t0, at)| {
            let dt = now.duration_since(at).as_secs_f64();
            (dt > 0.2).then(|| (rx.saturating_sub(r0) as f64 / dt, tx.saturating_sub(t0) as f64 / dt))
        });
        self.net_last = Some((rx, tx, now));
        r
    }
}

/// Nome do app a partir do executável: "msedge.exe" → "Msedge" quando não há
/// descrição melhor no próprio arquivo.
pub fn app_name(path: &str) -> String {
    if let Some(d) = file_description(path) {
        return d;
    }
    let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => stem,
    }
}

// MARK: Processador, memória e bateria no Linux (lido de /proc e /sys)

/// Tempo ocioso e total desde o boot, em unidades do sistema.
#[cfg(not(windows))]
fn cpu_times() -> Option<(u64, u64)> {
    parse_proc_stat(&fs::read_to_string("/proc/stat").ok()?)
}

#[cfg_attr(windows, allow(dead_code))]
pub fn parse_proc_stat(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let v: Vec<u64> = line.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 4 {
        return None;
    }
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    Some((idle, v.iter().take(8).sum()))
}

#[cfg(not(windows))]
fn memory() -> Option<f64> {
    parse_meminfo(&fs::read_to_string("/proc/meminfo").ok()?)
}

#[cfg_attr(windows, allow(dead_code))]
pub fn parse_meminfo(text: &str) -> Option<f64> {
    let get = |k: &str| text.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f64>().ok());
    let (total, avail) = (get("MemTotal:")?, get("MemAvailable:")?);
    (total > 0.0).then(|| 100.0 * (1.0 - avail / total))
}

/// Bytes recebidos e enviados desde o boot, somando as placas (sem a de loopback).
#[cfg(not(windows))]
fn net_bytes() -> Option<(u64, u64)> {
    parse_net_dev(&fs::read_to_string("/proc/net/dev").ok()?)
}

#[cfg_attr(windows, allow(dead_code))]
pub fn parse_net_dev(text: &str) -> Option<(u64, u64)> {
    let mut found = false;
    let (mut rx, mut tx) = (0u64, 0u64);
    for line in text.lines() {
        let Some((name, rest)) = line.split_once(':') else { continue };
        if name.trim() == "lo" {
            continue;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() >= 9 {
            rx += v[0];
            tx += v[8];
            found = true;
        }
    }
    found.then_some((rx, tx))
}

#[cfg(not(windows))]
fn battery() -> Option<Battery> {
    let dir = fs::read_dir("/sys/class/power_supply").ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("BAT")))?;
    let percent = fs::read_to_string(dir.join("capacity")).ok()?.trim().parse::<u8>().ok()?.min(100);
    let status = fs::read_to_string(dir.join("status")).unwrap_or_default();
    Some(Battery { percent, charging: matches!(status.trim(), "Charging" | "Full") })
}

#[cfg(not(windows))]
fn windows(exes: &mut HashMap<u32, String>) -> Vec<Win> {
    #[cfg(target_os = "linux")]
    return crate::linux::windows(exes);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = exes;
        Vec::new()
    }
}

#[cfg(not(windows))]
fn file_description(_path: &str) -> Option<String> {
    None
}

// MARK: Windows

#[cfg(windows)]
mod win {
    use super::{Battery, Win};
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME, HWND, LPARAM},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
        },
        System::{
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
        UI::WindowsAndMessaging::{
            EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowTextLengthW,
            GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
        },
    };

    pub fn cpu_times() -> Option<(u64, u64)> {
        let ft = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        // SAFETY: três FILETIME zerados que a API preenche.
        unsafe {
            let (mut idle, mut kernel, mut user) = (zeroed::<FILETIME>(), zeroed::<FILETIME>(), zeroed::<FILETIME>());
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
                return None;
            }
            // O tempo de kernel já inclui o ocioso.
            Some((ft(idle), ft(kernel) + ft(user)))
        }
    }

    pub fn memory() -> Option<f64> {
        // SAFETY: estrutura com dwLength preenchido, como a API pede.
        unsafe {
            let mut m: MEMORYSTATUSEX = zeroed();
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut m) != 0).then_some(m.dwMemoryLoad as f64)
        }
    }

    /// Totais das placas de rede de verdade e ligadas: sem loopback e sem os
    /// filtros do Windows, que repetem a mesma placa.
    pub fn net_bytes() -> Option<(u64, u64)> {
        use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
        // SAFETY: a API aloca a tabela e diz quantas linhas tem; ela é solta com FreeMibTable.
        unsafe {
            let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut t) != 0 || t.is_null() {
                return None;
            }
            let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
            let (mut rx, mut tx) = (0u64, 0u64);
            for r in rows {
                let flags = r.InterfaceAndOperStatusFlags._bitfield;
                if flags & 1 != 0 && flags & 2 == 0 && r.OperStatus == 1 && r.Type != 24 {
                    rx += r.InOctets;
                    tx += r.OutOctets;
                }
            }
            FreeMibTable(t as *const _);
            Some((rx, tx))
        }
    }

    pub fn battery() -> Option<Battery> {
        // SAFETY: estrutura zerada que a API preenche.
        unsafe {
            let mut s: SYSTEM_POWER_STATUS = zeroed();
            if GetSystemPowerStatus(&mut s) == 0 || s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
                return None;
            }
            Some(Battery { percent: s.BatteryLifePercent, charging: s.ACLineStatus == 1 })
        }
    }

    fn class(hwnd: HWND) -> String {
        let mut buf = [0u16; 64];
        // SAFETY: buffer com tamanho informado.
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }

    fn exe_of(pid: u32) -> Option<String> {
        // SAFETY: handle aberto com o mínimo de acesso e fechado antes de sair.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    fn pid(hwnd: HWND) -> u32 {
        let mut pid = 0u32;
        // SAFETY: hwnd vem do EnumWindows.
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        pid
    }

    /// Apps da Loja rodam dentro do ApplicationFrameHost; o app de verdade é
    /// o processo da janela filha.
    fn uwp_child(hwnd: HWND, host: u32) -> Option<u32> {
        struct Find {
            host: u32,
            found: u32,
        }
        unsafe extern "system" fn each(child: HWND, l: LPARAM) -> i32 {
            let f = unsafe { &mut *(l as *mut Find) };
            let p = pid(child);
            if p != f.host && p != 0 {
                f.found = p;
                return 0;
            }
            1
        }
        let mut f = Find { host, found: 0 };
        // SAFETY: o ponteiro de `f` vive durante toda a enumeração.
        unsafe { EnumChildWindows(hwnd, Some(each), &mut f as *mut Find as LPARAM) };
        (f.found != 0).then_some(f.found)
    }

    /// `exes` lembra o executável de cada processo; quem não tem mais janela sai dele.
    pub fn windows(exes: &mut std::collections::HashMap<u32, String>) -> Vec<Win> {
        unsafe extern "system" fn each(hwnd: HWND, l: LPARAM) -> i32 {
            let out = unsafe { &mut *(l as *mut Vec<HWND>) };
            out.push(hwnd);
            1
        }
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: o vetor vive durante toda a enumeração.
        unsafe { EnumWindows(Some(each), &mut all as *mut Vec<HWND> as LPARAM) };
        let me = std::process::id();
        // SAFETY: sem argumentos.
        let front = unsafe { GetForegroundWindow() };
        let mut out = Vec::new();
        let mut alive = std::collections::HashSet::new();
        for hwnd in all {
            // Como a barra de tarefas: visível, sem dono, não é janela de ferramenta,
            // tem título e não está escondida pelo sistema (outra área de trabalho).
            // SAFETY: hwnd vem do EnumWindows; chamadas só de leitura.
            let listed = unsafe {
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, 4);
                IsWindowVisible(hwnd) != 0
                    && GetWindow(hwnd, GW_OWNER).is_null()
                    && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
                    && GetWindowTextLengthW(hwnd) > 0
                    && cloaked == 0
            };
            if !listed || matches!(class(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                continue;
            }
            let mut p = pid(hwnd);
            if p == me {
                continue;
            }
            let mut exe = |p: u32| {
                alive.insert(p);
                if let Some(e) = exes.get(&p) {
                    return Some(e.clone());
                }
                let e = exe_of(p)?;
                exes.insert(p, e.clone());
                Some(e)
            };
            let Some(mut path) = exe(p) else { continue };
            if let Some(c) = path.to_lowercase().ends_with("applicationframehost.exe").then(|| uwp_child(hwnd, p)).flatten() {
                p = c;
                if let Some(real) = exe(p) {
                    path = real;
                }
            }
            // SAFETY: hwnd vem do EnumWindows; se já fechou, vale o monitor mais próximo.
            let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) } as isize;
            // A moldura que se vê (sem a borda invisível da sombra); minimizada não ocupa lugar.
            // SAFETY: hwnd vem do EnumWindows; o RECT tem o tamanho informado.
            let rect = unsafe {
                let mut r: windows_sys::Win32::Foundation::RECT = zeroed();
                if IsIconic(hwnd) == 0 && DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as _, size_of::<windows_sys::Win32::Foundation::RECT>() as u32) == 0 {
                    [r.left, r.top, r.right, r.bottom]
                } else {
                    [0; 4]
                }
            };
            out.push(Win { exe: path.to_lowercase(), path, hwnd: hwnd as isize, front: hwnd == front, monitor, rect });
        }
        // Processo que fechou sai da lista: o número dele pode voltar com outro programa.
        exes.retain(|p, _| alive.contains(p));
        out
    }

    /// A descrição do programa no próprio executável ("Calculadora do Windows").
    pub fn file_description(path: &str) -> Option<String> {
        use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: buffers com os tamanhos que a própria API devolve; os ponteiros
        // de VerQueryValueW apontam para dentro de `data`, que vive até o fim.
        unsafe {
            let size = GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut());
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
                return None;
            }
            let q: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
            let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
            let lang = if VerQueryValueW(data.as_ptr().cast(), q.as_ptr(), &mut ptr, &mut len) != 0 && len >= 4 {
                let p = ptr as *const u16;
                format!("{:04x}{:04x}", *p, *p.add(1))
            } else {
                "040904b0".into()
            };
            let q: Vec<u16> = format!("\\StringFileInfo\\{lang}\\FileDescription\0").encode_utf16().collect();
            if VerQueryValueW(data.as_ptr().cast(), q.as_ptr(), &mut ptr, &mut len) == 0 || len == 0 {
                return None;
            }
            let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
            let text = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
            (!text.is_empty()).then_some(text)
        }
    }

    /// Clique num app aberto: se ele já está na frente, minimiza (como a barra
    /// de tarefas); se não, traz a janela mais recente.
    pub fn focus(hwnds: &[isize], was_front: bool) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, ShowWindow};
        // SAFETY: hwnds vieram do EnumWindows há pouco; se a janela já fechou, as
        // chamadas só falham.
        unsafe {
            let front = GetForegroundWindow() as isize;
            if was_front || hwnds.contains(&front) {
                for h in hwnds {
                    ShowWindow(*h as HWND, SW_MINIMIZE);
                }
                return;
            }
            let Some(&h) = hwnds.first() else { return };
            if IsIconic(h as HWND) != 0 {
                ShowWindow(h as HWND, SW_RESTORE);
            }
            SetForegroundWindow(h as HWND);
        }
    }

    /// Pede a cada janela para fechar. Falso se o Windows barrou o pedido (app aberto
    /// como administrador não aceita mensagens de um programa comum).
    pub fn close(hwnds: &[isize]) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetLastActivePopup, IsIconic, IsWindow, PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_CLOSE};
        let mut sent = hwnds.is_empty();
        for h in hwnds {
            // SAFETY: pedir para fechar; o app decide (e pode perguntar se salva).
            sent |= unsafe { PostMessageW(*h as HWND, WM_CLOSE, 0, 0) } != 0;
        }
        // Quem pergunta antes de fechar ("Fechar todas as abas?") pergunta dentro da
        // janela; minimizada, ninguém veria. Daqui a pouco, se ela ainda está lá com
        // uma pergunta aberta, ela vem para a frente.
        let left = hwnds.to_vec();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(900));
            for h in left {
                // SAFETY: janelas que podem ter fechado: IsWindow confere antes.
                unsafe {
                    let w = h as HWND;
                    if IsWindow(w) == 0 {
                        continue;
                    }
                    let ask = GetLastActivePopup(w);
                    if !ask.is_null() && ask != w {
                        if IsIconic(w) != 0 {
                            ShowWindow(w, SW_RESTORE);
                        }
                        SetForegroundWindow(ask);
                    }
                }
            }
        });
        sent
    }

    /// Aperta uma combinação de teclas do sistema (Win, Win+A, mídia…).
    pub fn keys(vks: &[u16]) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, keybd_event};
        // SAFETY: só simula teclas; solta na ordem inversa.
        unsafe {
            for vk in vks {
                keybd_event(*vk as u8, 0, 0, 0);
            }
            for vk in vks.iter().rev() {
                keybd_event(*vk as u8, 0, KEYEVENTF_KEYUP, 0);
            }
        }
    }

    /// Traz uma janela para a frente e devolve a que estava lá (nada, se já era ela).
    pub fn bring_front(hwnd: isize) -> Option<isize> {
        use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
        // SAFETY: se a janela já fechou, a chamada só falha.
        unsafe {
            let front = GetForegroundWindow() as isize;
            if front == hwnd {
                return None;
            }
            SetForegroundWindow(hwnd as HWND);
            (front != 0).then_some(front)
        }
    }

    /// Idioma do layout do teclado da janela da frente.
    pub fn keyboard_layout() -> Option<String> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
        // SAFETY: só leitura; sem janela na frente, o layout padrão.
        let hkl = unsafe {
            let front = GetForegroundWindow();
            let tid = if front.is_null() { 0 } else { GetWindowThreadProcessId(front, std::ptr::null_mut()) };
            GetKeyboardLayout(tid)
        };
        (!hkl.is_null()).then(|| super::lang_tag((hkl as usize & 0xFFFF) as u16))
    }

    /// A janela da frente (de outro app) ocupa o monitor inteiro sem estar
    /// maximizada: vídeo, jogo, apresentação.
    pub fn front_full() -> bool {
        use windows_sys::Win32::{
            Foundation::RECT,
            Graphics::Gdi::{GetMonitorInfoW, MONITORINFO},
            UI::WindowsAndMessaging::{GetWindowRect, IsZoomed},
        };
        // SAFETY: só leitura de janela, classe e monitor.
        unsafe {
            let h = GetForegroundWindow();
            if h.is_null() || pid(h) == std::process::id() || IsZoomed(h) != 0 {
                return false;
            }
            let mut cls = [0u16; 64];
            let n = GetClassNameW(h, cls.as_mut_ptr(), 64).max(0) as usize;
            if matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                return false;
            }
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetWindowRect(h, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
                return false;
            }
            let m = mi.rcMonitor;
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        }
    }

    pub fn foreground_is_mine() -> bool {
        // SAFETY: só leitura.
        let front = unsafe { GetForegroundWindow() };
        !front.is_null() && pid(front) == std::process::id()
    }

    /// Há quantos segundos ninguém mexe no mouse nem no teclado.
    pub fn idle_secs() -> Option<f64> {
        use windows_sys::Win32::{
            System::SystemInformation::GetTickCount,
            UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        };
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: estrutura com cbSize preenchido; a conta dá a volta junto com o contador.
        unsafe { (GetLastInputInfo(&mut i) != 0).then(|| GetTickCount().wrapping_sub(i.dwTime) as f64 / 1000.0) }
    }

    pub fn minimized(h: isize) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;
        // SAFETY: só leitura; janela que já fechou dá falso.
        unsafe { IsIconic(h as HWND) != 0 }
    }

    pub fn show(h: isize, restore: bool) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_RESTORE, SW_SHOWMINNOACTIVE, ShowWindow};
        // SAFETY: janela que já fechou só faz a chamada falhar.
        unsafe { ShowWindow(h as HWND, if restore { SW_RESTORE } else { SW_SHOWMINNOACTIVE }) };
    }

    pub fn trash_count() -> u64 {
        use windows_sys::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
        // SAFETY: estrutura com cbSize, raiz nula = todas as unidades.
        unsafe {
            let mut info: SHQUERYRBINFO = zeroed();
            info.cbSize = size_of::<SHQUERYRBINFO>() as u32;
            if SHQueryRecycleBinW(std::ptr::null(), &mut info) != 0 {
                return 0;
            }
            info.i64NumItems.max(0) as u64
        }
    }

    /// Esvazia com a confirmação do próprio Windows.
    pub fn empty_trash() {
        use windows_sys::Win32::UI::Shell::SHEmptyRecycleBinW;
        // SAFETY: sem flags: o Windows pergunta antes de apagar.
        unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), 0) };
    }

    pub fn open(path: &str, args: Option<&str>) {
        run("open", path, args);
    }

    /// `verb`: "open" ou "runas" (o Windows pede a confirmação de administrador).
    pub fn run(verb: &str, path: &str, args: Option<&str>) {
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (op, file) = (w(verb), w(path));
        let params = args.map(w);
        // SAFETY: strings terminadas em zero que vivem durante a chamada.
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                params.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
    }
}

#[cfg(windows)]
use win::{battery, cpu_times, file_description, keyboard_layout, memory, net_bytes, windows};

/// No Linux: o primeiro layout do X (setxkbmap) ou do GNOME (gsettings).
#[cfg(not(windows))]
fn keyboard_layout() -> Option<String> {
    let run = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    run("setxkbmap", &["-query"]).and_then(|t| parse_setxkbmap(&t)).or_else(|| run("gsettings", &["get", "org.gnome.desktop.input-sources", "sources"]).and_then(|t| parse_gsettings_sources(&t)))
}

/// "layout:     br,us" → "br".
pub fn parse_setxkbmap(text: &str) -> Option<String> {
    let line = text.lines().find_map(|l| l.trim().strip_prefix("layout:"))?;
    let first = line.trim().split(',').next()?.trim();
    (!first.is_empty() && first.len() <= 12 && first.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then(|| first.to_string())
}

/// "[('xkb', 'br'), ('xkb', 'us')]" → "br" (com variante: "us+intl" → "us").
pub fn parse_gsettings_sources(text: &str) -> Option<String> {
    let start = text.find("('xkb', '")? + "('xkb', '".len();
    let rest = &text[start..];
    let code = rest[..rest.find('\'')?].split('+').next()?;
    (!code.is_empty() && code.len() <= 12 && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then(|| code.to_string())
}

/// Identificador de idioma do Windows (LANGID) em etiqueta curta: 0x0416 → "pt-BR".
pub fn lang_tag(id: u16) -> String {
    let (primary, sub) = (id & 0x3FF, id >> 10);
    let lang = match primary {
        0x01 => "ar", 0x04 => "zh", 0x05 => "cs", 0x06 => "da", 0x07 => "de", 0x08 => "el", 0x09 => "en", 0x0A => "es", 0x0B => "fi",
        0x0C => "fr", 0x0D => "he", 0x0E => "hu", 0x10 => "it", 0x11 => "ja", 0x12 => "ko", 0x13 => "nl", 0x14 => "nb", 0x15 => "pl",
        0x16 => "pt", 0x19 => "ru", 0x1D => "sv", 0x1F => "tr", 0x22 => "uk", 0x2A => "vi", 0x39 => "hi",
        _ => return format!("{id:04X}"),
    };
    let region = match (primary, sub) {
        (0x16, 1) => "BR", (0x16, 2) => "PT", (0x09, 1) => "US", (0x09, 2) => "GB", (0x09, 3) => "AU", (0x09, 4) => "CA",
        (0x0A, 2) => "MX", (0x0A, 3) | (0x0A, 1) => "ES", (0x0A, 11) => "AR", (0x0C, 1) => "FR", (0x0C, 3) => "CA",
        (0x07, 1) => "DE", (0x07, 2) => "CH", (0x04, 1) => "TW", (0x04, 2) => "CN",
        _ => "",
    };
    if region.is_empty() { lang.to_string() } else { format!("{lang}-{region}") }
}
#[cfg(not(windows))]
fn foreground_is_mine() -> bool {
    #[cfg(target_os = "linux")]
    return crate::linux::front_is_mine();
    #[cfg(not(target_os = "linux"))]
    false
}

fn front_full() -> bool {
    #[cfg(windows)]
    return win::front_full();
    #[cfg(target_os = "linux")]
    return crate::linux::front_full();
    #[cfg(not(any(windows, target_os = "linux")))]
    false
}

/// Traz o app para a frente (ou minimiza, se já está). No Linux, pelo
/// gerenciador de janelas (X11).
pub fn focus(hwnds: &[isize], was_front: bool) {
    #[cfg(windows)]
    win::focus(hwnds, was_front);
    #[cfg(target_os = "linux")]
    crate::linux::focus(hwnds, was_front);
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (hwnds, was_front);
}

/// Falso se o Windows não deixou pedir (app de administrador).
pub fn close(hwnds: &[isize]) -> bool {
    #[cfg(windows)]
    return win::close(hwnds);
    #[cfg(target_os = "linux")]
    return crate::linux::close(hwnds);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = hwnds;
        true
    }
}

/// Teclas que a Dock aperta pelo usuário: o Iniciar, os Ajustes rápidos, a
/// central de notificações e os controles de mídia (que valem para qualquer
/// player, sem ler o que está tocando).
pub fn press(what: &str) {
    #[cfg(windows)]
    {
        const WIN: u16 = 0x5B;
        let vks: &[u16] = match what {
            "start" => &[WIN],
            "quick" => &[WIN, 0x41],
            "calendar" => &[WIN, 0x4E],
            // Histórico da área de transferência e emojis: os do próprio
            // Windows, que guardam (ou não) conforme os ajustes dele.
            "clipboard" => &[WIN, 0x56],
            "emoji" => &[WIN, 0xBE],
            "tray" => &[WIN, 0x42],
            // Recorte de tela do próprio Windows (Win+Shift+S).
            "shot" => &[WIN, 0x10, 0x53],
            // Troca o layout do teclado (Win+Espaço).
            "kbd" => &[WIN, 0x20],
            // Projetar em outra tela (Win+P).
            "project" => &[WIN, 0x50],
            "play" => &[0xB3],
            "next" => &[0xB0],
            "prev" => &[0xB1],
            _ => return,
        };
        win::keys(vks);
    }
    // Fora do Windows, a captura é a ferramenta de recorte que estiver instalada.
    #[cfg(not(windows))]
    if what == "shot" {
        let tools: [(&str, &[&str]); 4] = [("gnome-screenshot", &["-i"]), ("spectacle", &["-r"]), ("flameshot", &["gui"]), ("xfce4-screenshooter", &["-r"])];
        for (cmd, args) in tools {
            if std::process::Command::new(cmd).args(args).spawn().is_ok() {
                return;
            }
        }
    }
}

/// Os ajustes de rede do sistema.
pub fn open_network() {
    #[cfg(windows)]
    open_path("ms-settings:network-status");
    #[cfg(not(windows))]
    {
        let ok = std::process::Command::new("gnome-control-center").arg("network").spawn().is_ok();
        if !ok {
            let _ = std::process::Command::new("nm-connection-editor").spawn();
        }
    }
}

/// Um site dos favoritos, no navegador: só endereços http(s) simples.
pub fn open_url(url: &str) -> bool {
    let ok = (url.starts_with("https://") || url.starts_with("http://")) && url.len() <= 500 && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"');
    if ok {
        open_path(url);
    }
    ok
}

/// Janelas que acompanham o ambiente: ao sair de um, as janelas dos apps dele
/// (que não estão no próximo) descem; ao voltar, sobem as que tinham descido.
#[derive(Default)]
pub struct Follow {
    parked: HashMap<usize, Vec<isize>>,
}

impl Follow {
    /// `leaving`/`entering`: executáveis (minúsculos) de cada ambiente.
    pub fn switch(&mut self, from: usize, to: usize, leaving: &[String], entering: &[String], wins: &[Win]) {
        if from == to {
            return;
        }
        let park: Vec<isize> = wins.iter().filter(|w| leaving.contains(&w.exe) && !entering.contains(&w.exe) && !minimized(w.hwnd)).map(|w| w.hwnd).collect();
        for h in &park {
            show(*h, false);
        }
        self.parked.insert(from, park);
        let alive: Vec<isize> = wins.iter().map(|w| w.hwnd).collect();
        for h in self.parked.remove(&to).unwrap_or_default() {
            if alive.contains(&h) && minimized(h) {
                show(h, true);
            }
        }
    }
}

#[cfg(windows)]
pub use win::{bring_front, foreground_is_mine, idle_secs, minimized};
#[cfg(windows)]
use win::show;
#[cfg(target_os = "linux")]
pub use crate::linux::minimized;
#[cfg(target_os = "linux")]
use crate::linux::show;
/// A janela está minimizada (fora do Windows e do Linux, nunca).
#[cfg(not(any(windows, target_os = "linux")))]
pub fn minimized(_: isize) -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
fn show(_: isize, _: bool) {}

// MARK: Lixeira

fn trash_count() -> u64 {
    #[cfg(windows)]
    return win::trash_count();
    #[cfg(not(windows))]
    home().map(|h| fs::read_dir(h.join(".local/share/Trash/files")).map(|d| d.count() as u64).unwrap_or(0)).unwrap_or(0)
}

pub fn open_trash() {
    #[cfg(windows)]
    win::open("explorer.exe", Some("shell:RecycleBinFolder"));
    #[cfg(not(windows))]
    open_path("trash:///");
}

pub fn empty_trash() {
    #[cfg(windows)]
    win::empty_trash();
    // No Linux, quem esvazia é o gerenciador de arquivos, que pergunta antes.
    #[cfg(not(windows))]
    open_trash();
}

// MARK: Arquivos

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn downloads_dir() -> Option<PathBuf> {
    home().map(|h| h.join("Downloads"))
}

/// Onde as capturas de tela caem: Imagens\Capturas de Tela do Windows (Win+PrtSc,
/// Ferramenta de Captura) ou a pasta do GNOME; a primeira que existir.
pub fn shots_dir() -> Option<PathBuf> {
    let h = home()?;
    ["Pictures/Screenshots", "Imagens/Capturas de tela", "Pictures/Capturas de tela", "Imagens/Screenshots"].iter().map(|p| h.join(p)).find(|p| p.is_dir())
}

/// As capturas mais novas (só imagens).
pub fn recent_shots(n: usize) -> Vec<Entry> {
    let Some(dir) = shots_dir() else { return Vec::new() };
    recent(&dir, 40)
        .into_iter()
        .filter(|e| !e.dir && [".png", ".jpg", ".jpeg", ".webp", ".bmp"].iter().any(|x| e.name.to_lowercase().ends_with(x)))
        .take(n)
        .collect()
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub dir: bool,
}

fn mtime(p: &Path) -> u64 {
    fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

/// Arquivos que contam: sem ocultos, sem desktop.ini, sem download pela metade.
pub(crate) fn listed(name: &str) -> bool {
    let lower = name.to_lowercase();
    !(name.starts_with('.') || lower == "desktop.ini" || [".crdownload", ".part", ".tmp", ".download"].iter().any(|x| lower.ends_with(x)))
}

/// Os mais recentes de uma pasta, sem arquivos ocultos nem downloads pela metade.
pub fn recent(dir: &Path, n: usize) -> Vec<Entry> {
    let mut all: Vec<(u64, Entry)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !listed(&name) {
                return None;
            }
            let p = e.path();
            Some((mtime(&p), Entry { name, path: p.to_string_lossy().into_owned(), dir: p.is_dir() }))
        })
        .collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.0));
    all.into_iter().take(n).map(|(_, e)| e).collect()
}

/// Quando uma pasta mudou por último (nanossegundos), 0 se não der para saber.
/// Criar, apagar ou renomear algo dentro dela muda essa hora.
fn dir_stamp(dir: &Path) -> u128 {
    fs::metadata(dir).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0)
}

/// Uma marca que muda quando a Lixeira muda: no Windows, a hora das pastas
/// `$Recycle.Bin` de cada disco fixo. `None`: sem jeito barato de saber.
fn trash_stamp() -> Option<u128> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        const DRIVE_FIXED: u32 = 3;
        // SAFETY: só leitura.
        let mask = unsafe { GetLogicalDrives() };
        let mut stamp: u128 = 0;
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let root = format!("{}:\\", (b'A' + i as u8) as char);
            let wide: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
            // SAFETY: caminho terminado em zero.
            if unsafe { GetDriveTypeW(wide.as_ptr()) } != DRIVE_FIXED {
                continue;
            }
            let bin = PathBuf::from(format!("{root}$Recycle.Bin"));
            stamp = stamp.wrapping_add(dir_stamp(&bin));
            for e in fs::read_dir(&bin).into_iter().flatten().flatten() {
                stamp = stamp.wrapping_mul(31).wrapping_add(dir_stamp(&e.path()));
            }
        }
        Some(stamp)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn count_newer(dir: &Path, seen: u64) -> usize {
    fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| listed(&e.file_name().to_string_lossy()) && mtime(&e.path()) > seen).count()
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Abre um arquivo, pasta ou endereço com o programa padrão.
pub fn open_path(path: &str) {
    #[cfg(windows)]
    win::open(path, None);
    #[cfg(not(windows))]
    {
        // Os menus da Dock pedem ajustes e o Explorador com os nomes do Windows.
        #[cfg(target_os = "linux")]
        if crate::linux::settings(path) {
            return;
        }
        let path = if path.eq_ignore_ascii_case("explorer.exe") { home().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default() } else { path.to_string() };
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

/// Abre como administrador; quem autoriza é a pessoa, na tela do próprio Windows.
pub fn open_admin(path: &str) {
    #[cfg(windows)]
    win::run("runas", &path.replace('/', "\\"), None);
    #[cfg(not(windows))]
    let _ = path;
}

/// Mostra o arquivo selecionado na pasta dele.
pub fn reveal(path: &str) {
    #[cfg(windows)]
    win::open("explorer.exe", Some(&format!("/select,\"{}\"", path.replace('/', "\\"))));
    #[cfg(not(windows))]
    if let Some(parent) = Path::new(path).parent() {
        open_path(&parent.to_string_lossy());
    }
}

/// Uma janela nova de um programa (Shift+clique ou botão do meio).
/// Roda um programa com argumentos (as ações da Jump List).
pub fn launch_with(path: &str, args: &str) {
    #[cfg(windows)]
    win::open(path, Some(args).filter(|a| !a.is_empty()));
    #[cfg(not(windows))]
    let _ = std::process::Command::new(path).args(args.split_whitespace()).spawn();
}

/// O AppUserModelID que a janela diz ter (o nome do app para a barra de
/// tarefas), quando o app escolheu um: "Microsoft.Windows.Explorer", "MSEdge".
pub fn window_app_id(hwnd: isize) -> Option<String> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows_sys::core::GUID;
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SHGetPropertyStoreForWindow(hwnd: *mut c_void, riid: *const GUID, ppv: *mut *mut c_void) -> i32;
        }
        #[repr(C)]
        struct Key {
            fmtid: GUID,
            pid: u32,
        }
        const STORE: GUID = GUID::from_u128(0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99);
        let key = Key { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
        let mut p = std::ptr::null_mut();
        // SAFETY: `p` recebe um IPropertyStore, solto pelo `Com`.
        if unsafe { SHGetPropertyStoreForWindow(hwnd as _, &STORE, &mut p) } < 0 {
            return None;
        }
        let store = crate::com::Com::own(p)?;
        // PROPVARIANT: tipo em 2 bytes, 6 reservados, depois o valor (24 bytes no x64).
        let mut value = [0u64; 3];
        // SAFETY: GetValue é o 6º método do IPropertyStore; `value` tem o tamanho de um PROPVARIANT.
        let ok = unsafe {
            let get: unsafe extern "system" fn(*mut c_void, *const Key, *mut [u64; 3]) -> i32 = store.method(5);
            get(store.raw(), &key, &mut value)
        } >= 0;
        // VT_LPWSTR: o texto é do alocador do COM, que `take_text` libera.
        let text = (ok && value[0] as u16 == 31).then(|| crate::com::take_text(value[1] as *mut u16)).filter(|s| !s.is_empty());
        return text;
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        None
    }
}

/// Texto "@arquivo,-id" ou "@{pacote?ms-resource://…}": o que ele quer dizer no idioma do Windows.
pub fn indirect(text: &str) -> String {
    #[cfg(windows)]
    if text.starts_with('@') {
        let src: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let mut buf = vec![0u16; 512];
        // SAFETY: origem terminada em zero e buffer do tamanho informado.
        if unsafe { windows_sys::Win32::UI::Shell::SHLoadIndirectString(src.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut()) } >= 0 {
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            if n > 0 {
                return String::from_utf16_lossy(&buf[..n]);
            }
        }
    }
    text.to_string()
}

pub fn launch_new(path: &str) {
    #[cfg(windows)]
    win::open(path, None);
    #[cfg(not(windows))]
    crate::dock::launch(path);
}

// MARK: GitHub (pelo gh, sem token guardado aqui)

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Pr {
    pub title: String,
    pub repo: String,
    pub url: String,
}

/// PRs abertos seus e os que esperam sua revisão, pelo GitHub CLI já logado.
pub fn github() -> serde_json::Value {
    let search = |q: &str| -> Result<Vec<Pr>, String> {
        let mut cmd = std::process::Command::new("gh");
        cmd.args(["api", "-X", "GET", "search/issues", "-f", &format!("q={q}"), "-f", "per_page=20"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().map_err(|_| crate::lang::tr("Instale o GitHub CLI (gh) e rode gh auth login.").to_string())?;
        if !out.status.success() {
            return Err(crate::lang::tr("Rode gh auth login para entrar no GitHub.").into());
        }
        Ok(parse_prs(&String::from_utf8_lossy(&out.stdout)))
    };
    match (search("is:pr is:open author:@me archived:false"), search("is:pr is:open review-requested:@me archived:false")) {
        (Ok(mine), Ok(review)) => serde_json::json!({"ok": true, "mine": mine, "review": review, "contrib": contributions()}),
        (Err(e), _) | (_, Err(e)) => serde_json::json!({"ok": false, "reason": e}),
    }
}

/// Calendário de contribuições do último ano (o gráfico verde do perfil).
fn contributions() -> Option<serde_json::Value> {
    let mut cmd = std::process::Command::new("gh");
    cmd.args(["api", "graphql", "-f", "query={viewer{contributionsCollection{contributionCalendar{totalContributions weeks{contributionDays{contributionCount date}}}}}}"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    parse_contrib(&String::from_utf8_lossy(&out.stdout))
}

/// Só o que o desenho precisa: total, a data do primeiro dia e a contagem de
/// cada dia, em ordem (domingo a sábado, semana a semana).
pub fn parse_contrib(json: &str) -> Option<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let cal = &v["data"]["viewer"]["contributionsCollection"]["contributionCalendar"];
    let days: Vec<&serde_json::Value> = cal["weeks"].as_array()?.iter().filter_map(|w| w["contributionDays"].as_array()).flatten().collect();
    let first = days.first()?["date"].as_str()?.to_string();
    let counts: Vec<u64> = days.iter().map(|d| d["contributionCount"].as_u64().unwrap_or(0)).collect();
    Some(serde_json::json!({"total": cal["totalContributions"].as_u64().unwrap_or(0), "start": first, "days": counts}))
}

pub fn parse_prs(json: &str) -> Vec<Pr> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    v["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|i| {
                    let repo = i["repository_url"].as_str()?.rsplitn(3, '/').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/");
                    Some(Pr { title: i["title"].as_str()?.to_string(), repo, url: i["html_url"].as_str()?.to_string() })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Endereço iCal aceitável: https (ou webcal, que é https), sem espaços nem
/// caracteres de controle. Devolve já como https.
pub fn ics_url(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("webcal://"))?;
    if rest.is_empty() || url.len() > 2000 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(format!("https://{rest}"))
}

/// Baixa a agenda (.ics) do endereço secreto que a pessoa colou, com o curl
/// que vem no Windows 10+. O texto vai para a página da Dock, que lê os eventos.
pub fn agenda(url: &str) -> serde_json::Value {
    let Some(url) = ics_url(url) else {
        return serde_json::json!({"ok": false, "reason": "Cole o endereço iCal (começa com https:// ou webcal://)."});
    };
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-sSL", "--fail", "--max-time", "20", "--max-filesize", "5000000", "--proto", "=https", "--url", &url]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Err(_) => serde_json::json!({"ok": false, "reason": crate::lang::tr("Não achei o curl neste computador.")}),
        Ok(o) if !o.status.success() => serde_json::json!({"ok": false, "reason": crate::lang::tr("Não consegui baixar a agenda. Confira o endereço.")}),
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            if text.contains("BEGIN:VCALENDAR") {
                serde_json::json!({"ok": true, "ics": text})
            } else {
                serde_json::json!({"ok": false, "reason": crate::lang::tr("Esse endereço não é de uma agenda iCal.")})
            }
        }
    }
}

/// Copia texto curto (uma cor) quando a página não consegue.
pub fn copy(text: &str) {
    use std::io::Write;
    let cmd = if cfg!(windows) { "clip" } else { "xclip" };
    let mut c = std::process::Command::new(cmd);
    if !cfg!(windows) {
        c.args(["-selection", "clipboard"]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    if let Ok(mut child) = c.stdin(std::process::Stdio::piped()).spawn() {
        if let Some(mut i) = child.stdin.take() {
            let _ = i.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contribuicoes_do_github() {
        let j = r#"{"data":{"viewer":{"contributionsCollection":{"contributionCalendar":{"totalContributions":7,"weeks":[{"contributionDays":[{"contributionCount":0,"date":"2025-12-14"},{"contributionCount":3,"date":"2025-12-15"}]},{"contributionDays":[{"contributionCount":4,"date":"2025-12-21"}]}]}}}}}"#;
        assert_eq!(parse_contrib(j), Some(serde_json::json!({"total": 7, "start": "2025-12-14", "days": [0, 3, 4]})));
        assert_eq!(parse_contrib(r#"{"errors":[{"message":"x"}]}"#), None);
    }

    #[test]
    fn layout_do_teclado() {
        assert_eq!(lang_tag(0x0416), "pt-BR");
        assert_eq!(lang_tag(0x0816), "pt-PT");
        assert_eq!(lang_tag(0x0409), "en-US");
        assert_eq!(lang_tag(0x0411), "ja");
        assert_eq!(lang_tag(0x0477), "0477");
        assert_eq!(parse_setxkbmap("rules:      evdev\nmodel:      pc105\nlayout:     br,us\nvariant:    abnt2,\n").as_deref(), Some("br"));
        assert_eq!(parse_setxkbmap("rules: evdev\n"), None);
        assert_eq!(parse_gsettings_sources("[('xkb', 'us+intl'), ('xkb', 'br')]\n").as_deref(), Some("us"));
        assert_eq!(parse_gsettings_sources("@a(ss) []"), None);
    }

    #[test]
    fn processador_pelo_proc_stat() {
        let t = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4\n";
        assert_eq!(parse_proc_stat(t), Some((850, 1000)));
        assert_eq!(parse_proc_stat("intr 1 2"), None);
    }

    #[test]
    fn memoria_pelo_meminfo() {
        let t = "MemTotal:       16000000 kB\nMemFree:  1000 kB\nMemAvailable:    4000000 kB\n";
        assert_eq!(parse_meminfo(t), Some(75.0));
        assert_eq!(parse_meminfo("MemTotal: 0 kB\nMemAvailable: 0 kB"), None);
    }

    #[test]
    fn rede_pelo_proc_net_dev() {
        let t = "Inter-|   Receive\n face |bytes packets errs drop fifo frame compressed multicast|bytes\n    lo: 900 9 0 0 0 0 0 0 900 9 0 0 0 0 0 0\n  eth0: 1000 10 0 0 0 0 0 0 400 4 0 0 0 0 0 0\n wlan0: 24 1 0 0 0 0 0 0 6 1 0 0 0 0 0 0\n";
        assert_eq!(parse_net_dev(t), Some((1024, 406)));
        assert_eq!(parse_net_dev("Inter-|\n    lo: 1 1 0 0 0 0 0 0 1 1 0 0 0 0 0 0\n"), None);
    }

    #[test]
    fn velocidade_da_rede_entre_medidas() {
        let mut s = Sampler::default();
        let t0 = Instant::now();
        assert_eq!(s.net_rate(1000, 500, t0), None);
        assert_eq!(s.net_rate(11000, 1500, t0 + std::time::Duration::from_secs(5)), Some((2000.0, 200.0)));
        // Contador que voltou (placa reiniciada) não vira número gigante.
        assert_eq!(s.net_rate(10, 10, t0 + std::time::Duration::from_secs(10)), Some((0.0, 0.0)));
    }

    #[test]
    fn downloads_recentes_sem_pela_metade() {
        let dir = std::env::temp_dir().join(format!("oficina-dl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("pasta")).unwrap();
        for n in ["a.pdf", "b.png", ".oculto", "c.zip.crdownload", "desktop.ini"] {
            fs::write(dir.join(n), b"x").unwrap();
        }
        let r = recent(&dir, 10);
        let mut names: Vec<_> = r.iter().map(|e| e.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["a.pdf", "b.png", "pasta"]);
        assert!(r.iter().find(|e| e.name == "pasta").unwrap().dir);
        assert_eq!(count_newer(&dir, 0), 3);
        assert_eq!(count_newer(&dir, now() + 60), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pasta_muda_quando_chega_arquivo() {
        // A Lixeira e Downloads só são percorridas de novo quando essa marca muda.
        let dir = std::env::temp_dir().join(format!("oficina-marca-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let before = dir_stamp(&dir);
        assert_ne!(before, 0);
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(dir.join("novo.pdf"), b"x").unwrap();
        assert_ne!(dir_stamp(&dir), before);
        assert_eq!(dir_stamp(&dir.join("nao-existe")), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nome_do_app_pelo_arquivo() {
        assert_eq!(app_name("/usr/bin/firefox"), "Firefox");
    }

    #[test]
    fn endereco_da_agenda() {
        assert_eq!(ics_url("webcal://calendar.example.com/a.ics").as_deref(), Some("https://calendar.example.com/a.ics"));
        assert_eq!(ics_url(" https://x.example/b.ics ").as_deref(), Some("https://x.example/b.ics"));
        assert!(ics_url("http://x.example/b.ics").is_none());
        assert!(ics_url("file:///etc/passwd").is_none());
        assert!(ics_url("https://x.example/a b").is_none());
        assert!(ics_url("https://").is_none());
    }

    #[test]
    fn prs_da_busca() {
        let j = r#"{"items":[{"title":"Dock nova","html_url":"https://github.com/a/b/pull/1","repository_url":"https://api.github.com/repos/a/b"},{"title":"sem url"}]}"#;
        assert_eq!(parse_prs(j), vec![Pr { title: "Dock nova".into(), repo: "a/b".into(), url: "https://github.com/a/b/pull/1".into() }]);
        assert!(parse_prs("lixo").is_empty());
    }
}
