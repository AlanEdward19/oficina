//! A Faísca no Windows e no Linux.
//!
//! Ao abrir, procura a Faísca no Wi-Fi (broadcast UDP "oficina?").
//! - Achou outra Oficina (o Mac): este computador vira um corpo da mesma
//!   Faísca. O pet aparece aqui quando ela vem para cá; a conversa vai para a
//!   mente dela, lá no Mac. Uma Faísca só.
//! - Não achou: este computador é a casa dela, com o próprio `oficinad`.
//!
//! As telas são páginas servidas pelo core (`/ui/…`), abertas em janelas
//! nativas: o pet numa janela transparente sempre no topo, a conversa numa
//! janela comum e um ícone na bandeja.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod dock;
mod media;
mod packs;
mod peek;
mod system;
mod tray;
mod walk;
mod wall;

use std::{
    fs,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs, UdpSocket},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, Event, MouseButton, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Window, WindowBuilder},
};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use tray_icon::{
    Icon, MouseButton as TrayButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use wry::{WebView, WebViewBuilder};

const MAIN_PORT: u16 = 7878;
const DEVICE_PORT: u16 = 7879;

// MARK: Onde a Faísca está

/// Como este computador participa.
#[derive(Clone)]
enum Mode {
    /// A mente mora aqui.
    Home { token: String },
    /// Corpo da Faísca de outro computador.
    Body { host: String, port: u16, token: String, home: String },
}

impl Mode {
    fn base(&self) -> String {
        match self {
            Mode::Home { .. } => format!("http://127.0.0.1:{MAIN_PORT}"),
            Mode::Body { host, port, .. } => format!("http://{host}:{port}"),
        }
    }

    fn script(&self) -> String {
        let (mode, token, home) = match self {
            Mode::Home { token } => ("casa", token.clone(), String::new()),
            Mode::Body { token, home, .. } => ("corpo", token.clone(), home.clone()),
        };
        format!("window.OFICINA = {};", serde_json::json!({"mode": mode, "token": token, "home": home}))
    }

    fn label(&self) -> String {
        match self {
            Mode::Home { .. } => "Faísca neste computador".into(),
            Mode::Body { home, .. } => format!("Conectado à Faísca do {home}"),
        }
    }
}

/// Põe o WebView na janela. No Linux ele entra na caixa GTK da janela: assim
/// funciona em X11 e Wayland, e também com a janela ainda escondida.
trait Attach<'a> {
    fn attach(self, win: &'a tao::window::Window) -> wry::Result<WebView>;
}
impl<'a> Attach<'a> for WebViewBuilder<'a> {
    fn attach(self, win: &'a tao::window::Window) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            if let Some(vbox) = win.default_vbox() {
                return self.build_gtk(vbox);
            }
        }
        self.build(win)
    }
}

/// Escondida, a página pede ao WebView2 que gaste pouca memória; ao voltar, o normal.
/// (WebView2 114 ou mais novo; nos outros sistemas não faz nada.)
#[cfg_attr(not(windows), allow(unused_variables))]
fn rest_view(view: &WebView, rest: bool) {
    #[cfg(windows)]
    {
        use wry::{MemoryUsageLevel, WebViewExtWindows};
        let _ = view.set_memory_usage_level(if rest { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal });
    }
}

/// Onde o WebView2 guarda os dados das páginas. No Windows fica fixo em
/// %LOCALAPPDATA%\Oficina\WebView2: sem isso ele cria `Oficina.exe.WebView2` ao
/// lado do executável, o que falha numa pasta só de leitura e recomeça do zero
/// a cada lugar novo do app. As janelas usam a mesma pasta e, assim, um só
/// processo do navegador.
fn web_context() -> wry::WebContext {
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(data_dir);
        wry::WebContext::new(Some(base.join("Oficina").join("WebView2")))
    }
    #[cfg(not(windows))]
    {
        wry::WebContext::new(None)
    }
}

fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
    } else {
        // Vazia vale como não definida (assim diz a especificação XDG).
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"))
    };
    base.join(if cfg!(windows) { "Oficina" } else { "oficina" })
}

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Notebook".into())
}

/// Identidade deste computador como corpo, guardada na primeira vez.
fn device_id() -> String {
    let path = data_dir().join("dispositivo");
    if let Ok(id) = fs::read_to_string(&path) {
        if id.trim().len() >= 6 {
            return id.trim().to_string();
        }
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let id = format!("pc-{:x}{:x}", nanos, std::process::id());
    let _ = fs::create_dir_all(data_dir());
    let _ = fs::write(&path, &id);
    id
}

/// Grita "oficina?" na rede; responde quem tem a mente da Faísca.
fn discover() -> Option<(String, u16, String)> {
    let me = hostname();
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.set_broadcast(true).ok()?;
    sock.set_read_timeout(Some(Duration::from_millis(400))).ok()?;
    let until = Instant::now() + Duration::from_millis(2000);
    let _ = sock.send_to(b"oficina?", ("255.255.255.255", DEVICE_PORT));
    let mut buf = [0u8; 128];
    while Instant::now() < until {
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let reply = String::from_utf8_lossy(&buf[..n]).to_string();
        let mut parts = reply.splitn(3, ':');
        if parts.next() != Some("oficina") {
            continue;
        }
        let port = parts.next().and_then(|p| p.parse().ok()).unwrap_or(DEVICE_PORT);
        let name = parts.next().unwrap_or("Mac").to_string();
        // A própria Oficina deste computador não conta.
        if name.eq_ignore_ascii_case(&me) || from.ip().is_loopback() {
            continue;
        }
        return Some((from.ip().to_string(), port, name));
    }
    None
}

/// HTTP mínimo (sem dependências): só o que o app precisa.
fn http(host: &str, port: u16, method: &str, path: &str, body: Option<&str>) -> Option<(u16, String)> {
    let addr = (host, port).to_socket_addrs().ok()?.next()?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let body = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    let code = out.split_whitespace().nth(1)?.parse().ok()?;
    let body = out.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    Some((code, body))
}

/// A Faísca do Mac aceita este computador como corpo (sem pareamento).
fn join(host: &str, port: u16, home: &str) -> Option<Mode> {
    let me = hostname();
    let req = serde_json::json!({"device": device_id(), "name": me, "room": me, "kind": "pc"}).to_string();
    let (code, body) = http(host, port, "POST", "/v1/body/hello", Some(&req))?;
    if code != 200 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    Some(Mode::Body { host: host.into(), port, token: v["token"].as_str()?.to_string(), home: home.into() })
}

/// O `oficinad` que este app ligou, para desligar junto ao sair.
static CORE: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

/// Sem outra Oficina na rede: liga o `oficinad` deste computador.
fn start_home() -> Option<Mode> {
    let healthy = || http("127.0.0.1", MAIN_PORT, "GET", "/v1/health", None).is_some_and(|(c, _)| c == 200);
    if !healthy() {
        let exe = std::env::current_exe().ok()?.with_file_name(if cfg!(windows) { "oficinad.exe" } else { "oficinad" });
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // sem janela de console
        }
        let child = cmd.spawn().ok()?;
        if let Ok(mut c) = CORE.lock() {
            *c = Some(child);
        }
        let until = Instant::now() + Duration::from_secs(8);
        while !healthy() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    let token = fs::read_to_string(data_dir().join("token")).ok()?.trim().to_string();
    Some(Mode::Home { token })
}

fn find_faisca() -> Option<Mode> {
    discover().and_then(|(host, port, name)| join(&host, port, &name)).or_else(start_home)
}

/// "Sair da Oficina": a barra de tarefas volta e, em casa, o `oficinad` desliga
/// guardando tudo (o pedido `/v1/quit`); se não responder, é encerrado.
fn shutdown(mode: &Mode) {
    #[cfg(windows)]
    set_taskbar_visible(true);
    if let Mode::Home { token } = mode {
        let _ = http_auth("127.0.0.1", MAIN_PORT, "/v1/quit", token);
        let until = Instant::now() + Duration::from_secs(3);
        let alive = || http("127.0.0.1", MAIN_PORT, "GET", "/v1/health", None).is_some();
        while alive() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    if let Some(mut c) = CORE.lock().ok().and_then(|mut c| c.take()) {
        if c.try_wait().ok().flatten().is_none() {
            let _ = c.kill();
        }
        let _ = c.wait();
    }
}

/// Uma Oficina só por sessão do Windows. Abrir de novo (pelo Menu Iniciar, por
/// exemplo) só traz a conversa da que já está aberta. `--reiniciar` espera a
/// anterior fechar ("Procurar a Faísca na rede de novo").
#[cfg(windows)]
mod instance {
    use windows_sys::Win32::Foundation::{HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// `true`: esta é a Oficina. `false`: já há outra, que foi avisada.
    pub fn claim(wait_ms: u32) -> bool {
        // SAFETY: nomes terminados em zero; os handles ficam abertos até o
        // processo acabar, de propósito (o mutex marca a instância).
        unsafe {
            let m = CreateMutexW(std::ptr::null(), 0, wide(r"Local\OficinaFaisca").as_ptr());
            if m.is_null() {
                return true;
            }
            let r = WaitForSingleObject(m, wait_ms);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                return true;
            }
            let e = CreateEventW(std::ptr::null(), 0, 0, wide(r"Local\OficinaFaiscaAbrir").as_ptr());
            if !e.is_null() {
                SetEvent(e);
            }
            false
        }
    }

    /// Chama `f` cada vez que outra cópia for aberta.
    pub fn on_second(f: impl Fn() + Send + 'static) {
        on_event(r"Local\OficinaFaiscaAbrir", f);
    }

    /// Chama `f` quando o instalador pede para a Oficina fechar (atualizar ou desinstalar).
    pub fn on_quit(f: impl Fn() + Send + 'static) {
        on_event(r"Local\OficinaFaiscaSair", f);
    }

    fn on_event(name: &str, f: impl Fn() + Send + 'static) {
        // SAFETY: evento com nome; a thread espera nele para sempre.
        let e = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(name).as_ptr()) } as usize;
        if e == 0 {
            return;
        }
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(e as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                f();
            }
        });
    }
}

/// Começar com o sistema: no Windows, uma entrada em
/// HKCU\Software\Microsoft\Windows\CurrentVersion\Run; no Linux, um
/// `oficina.desktop` em ~/.config/autostart.
mod autostart {
    #[cfg(windows)]
    const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn enabled() -> bool {
        #[cfg(windows)]
        {
            reg(&["query", RUN, "/v", "Oficina"])
        }
        #[cfg(not(windows))]
        {
            file().is_some_and(|f| f.exists())
        }
    }

    pub fn set(on: bool) {
        let Ok(exe) = std::env::current_exe() else { return };
        #[cfg(windows)]
        {
            if on {
                let _ = reg(&["add", RUN, "/v", "Oficina", "/t", "REG_SZ", "/d", &format!("\"{}\"", exe.display()), "/f"]);
            } else {
                let _ = reg(&["delete", RUN, "/v", "Oficina", "/f"]);
            }
        }
        #[cfg(not(windows))]
        {
            let Some(f) = file() else { return };
            if on {
                let _ = std::fs::create_dir_all(f.parent().unwrap_or(&f));
                let _ = std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=Oficina\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n", exe.display()));
            } else {
                let _ = std::fs::remove_file(&f);
            }
        }
    }

    #[cfg(windows)]
    fn reg(args: &[&str]) -> bool {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("reg")
            .args(args)
            .creation_flags(0x0800_0000)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(not(windows))]
    fn file() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart/oficina.desktop"))
    }
}

// MARK: Janelas

enum UserEvent {
    Pet(String),
    /// Mensagem da Dock de um monitor (índice em `docks`).
    Dock(usize, String),
    /// Ícone pronto: caminho do app e PNG em base64.
    DockIcon(String, String),
    /// Lista de apps instalados, em JSON, para o "+" da Dock de um monitor.
    DockApps(usize, String),
    /// Arquivos recentes de Downloads, em JSON, para a pilha da Dock de um monitor.
    DockStack(usize, String),
    /// PRs do GitHub, em JSON, para o widget de todas as Docks.
    DockGithub(String),
    /// A agenda baixada (ou o motivo de não ter vindo), para todas as Docks.
    DockAgenda(String),
    /// Amostra nova do papel de parede (PNG em base64), para o vidro das Docks.
    DockWall(String),
    /// Ícones de um pacote, em JSON, para todas as Docks.
    DockPack(String),
    /// O que está tocando (JSON já conferido), para o widget de mídia.
    Media(String),
    /// Ícones da bandeja do Windows (JSON), para o widget Bandeja.
    Tray(String),
    /// Medida nova do sistema: janelas abertas, processador, bateria…
    Live(Box<system::Sample>),
    /// Um atalho global foi apertado.
    Hotkey(u32),
    Menu(tray_icon::menu::MenuId),
    /// Clique (esquerdo) no ícone da bandeja.
    TrayClick,
    /// Alguém abriu a Oficina de novo: traz a conversa.
    Again,
    /// O instalador pediu para fechar.
    Quit,
    /// Hora de procurar uma build nova (só nas builds publicadas).
    CheckUpdate,
}

/// O número da build, posto pelo fluxo que publica as builds da main. Sem ele
/// (compilado em casa) o app não procura atualização.
const BUILD: Option<&str> = option_env!("OFICINA_BUILD");

/// "N endereço" vindo da página: só aceita downloads da página de builds da Oficina.
fn update_link(msg: &str) -> Option<(u32, String)> {
    let (n, url) = msg.split_once(' ')?;
    let n: u32 = n.parse().ok()?;
    let ok = url.starts_with("https://github.com/AlanEdward19/oficina/releases/") && url.len() <= 300 && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\');
    ok.then(|| (n, url.to_string()))
}

/// Ícone da bandeja: uma gota laranja, desenhada aqui (sem arquivo).
fn tray_icon_image() -> Icon {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 - 15.5, y as f32 - 18.0);
            // Círculo embaixo + ponta em cima: uma gota.
            let inside = fx * fx + fy * fy <= 110.0 || (y < 18 && fx.abs() <= (y as f32 - 3.0).max(0.0) * 0.7);
            if inside {
                let i = ((y * size + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[255, 158, 41, 255]);
            }
        }
    }
    Icon::from_rgba(rgba, size, size).expect("ícone")
}

/// Sem borda nem cantos arredondados: o Windows 11 aplica os dois por padrão a
/// qualquer janela de topo, mesmo sem decoração, o que vaza por trás do pet/Dock
/// transparentes (visível como uma moldura fina).
#[cfg(windows)]
fn square_corners(win: &Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_COLOR_NONE: u32 = 0xFFFFFFFE;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMSBT_NONE: u32 = 1;
    let hwnd = win.hwnd();
    // SAFETY: hwnd válido (janela recém-criada); os atributos são opcionais,
    // então ignoramos erro se a versão do Windows não os suportar.
    unsafe {
        let pref = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd as _, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as _, std::mem::size_of::<u32>() as u32);
        let color = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(hwnd as _, DWMWA_BORDER_COLOR, &color as *const _ as _, std::mem::size_of::<u32>() as u32);
        let backdrop = DWMSBT_NONE;
        let _ = DwmSetWindowAttribute(hwnd as _, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop as *const _ as _, std::mem::size_of::<u32>() as u32);

        // WS_EX_NOREDIRECTIONBITMAP (p/ o WebView2 compor de verdade, ver acima)
        // deixa um WS_BORDER de 1px que with_decorations(false) sozinho não tira.
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
            WS_BORDER, WS_DLGFRAME,
        };
        let style = GetWindowLongPtrW(hwnd as _, GWL_STYLE);
        SetWindowLongPtrW(hwnd as _, GWL_STYLE, style & !(WS_BORDER | WS_DLGFRAME) as isize);
        let _ = SetWindowPos(hwnd as _, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Área de um monitor, em pixels FÍSICOS: (x, y, largura, altura). Física e
/// não lógica de propósito — `set_outer_position` lógica usa a escala do
/// monitor onde a janela ESTÁ agora, não a do monitor alvo; com DPIs
/// diferentes entre monitores isso manda a janela pro lugar errado. No
/// Windows é a tela inteira (a barra de tarefas daquele monitor fica
/// escondida enquanto a Dock está à vista, como no Mac); no Linux, a tela
/// inteira menos uma faixa para o painel, por conta do ambiente de desktop.
fn monitor_area(m: &tao::monitor::MonitorHandle) -> (f64, f64, f64, f64) {
    let size = m.size();
    let origin = m.position();
    let panel = if cfg!(windows) { 0.0 } else { 48.0 * m.scale_factor() };
    (origin.x as f64, origin.y as f64, size.width as f64, size.height as f64 - panel)
}

/// O mouse está sobre a barra de tarefas do Windows (a principal)?
#[cfg(windows)]
fn cursor_on_taskbar() -> bool {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
    // SAFETY: só leitura de posição e retângulo. A barra é a do Explorer, não
    // a "Shell_TrayWnd" que a Oficina cria para ler a bandeja.
    unsafe {
        let bar = tray::explorer_tray() as windows_sys::Win32::Foundation::HWND;
        let (mut r, mut p) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, POINT { x: 0, y: 0 });
        if bar.is_null() || GetWindowRect(bar, &mut r) == 0 || GetCursorPos(&mut p) == 0 {
            return false;
        }
        p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
    }
}

/// Liga o leitor de mídia quando o widget entra na Dock e desliga quando sai.
fn sync_media(proc: &mut Option<std::process::Child>, look: &serde_json::Value, proxy: &tao::event_loop::EventLoopProxy<UserEvent>) {
    let want = media::wanted(look);
    if want && proc.is_none() {
        let p = proxy.clone();
        *proc = media::watch(move |json| {
            let _ = p.send_event(UserEvent::Media(json));
        });
    } else if !want && let Some(mut c) = proc.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Liga a bandeja quando o widget entra na Dock e desliga quando sai.
fn sync_tray(svc: &mut Option<tray::Tray>, look: &serde_json::Value, proxy: &tao::event_loop::EventLoopProxy<UserEvent>) {
    let want = tray::wanted(look);
    if want && svc.is_none() {
        let p = proxy.clone();
        *svc = tray::Tray::start(move |json| {
            let _ = p.send_event(UserEvent::Tray(json));
        });
    } else if !want {
        *svc = None;
    }
}

/// O HWND de uma janela nossa (0 fora do Windows).
fn hwnd_of(win: &Window) -> isize {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        win.hwnd()
    }
    #[cfg(not(windows))]
    {
        let _ = win;
        0
    }
}

/// Mostra ou esconde a barra de tarefas do Windows (todas, em todo monitor):
/// como no Mac, a Dock da Faísca é a única barra na tela.
#[cfg(windows)]
fn set_taskbar_visible(visible: bool) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, SW_HIDE, SW_SHOW, ShowWindow};

    unsafe extern "system" fn hide_secondary(hwnd: HWND, _: LPARAM) -> i32 {
        let mut buf = [0u16; 32];
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        if String::from_utf16_lossy(&buf[..n]) == "Shell_SecondaryTrayWnd" {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
        1
    }
    unsafe extern "system" fn show_secondary(hwnd: HWND, _: LPARAM) -> i32 {
        let mut buf = [0u16; 32];
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        if String::from_utf16_lossy(&buf[..n]) == "Shell_SecondaryTrayWnd" {
            unsafe { ShowWindow(hwnd, SW_SHOW) };
        }
        1
    }

    // A barra do Explorer, não a "Shell_TrayWnd" da Oficina.
    unsafe {
        let main = tray::explorer_tray() as HWND;
        ShowWindow(main, if visible { SW_SHOW } else { SW_HIDE });
        let _ = EnumWindows(Some(if visible { show_secondary } else { hide_secondary }), 0);
    }
}

/// A Dock fica no centro da área do monitor, colada embaixo, como no Mac. A
/// página mede a barra e manda o tamanho exato: a janela nunca é maior que a
/// barra (não rouba cliques) e fica centralizada em qualquer tela, até num
/// ultrawide.
/// Em que borda do monitor a Dock mora.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

fn edge_of(look: &serde_json::Value) -> Edge {
    match look.get("position").and_then(|v| v.as_str()) {
        Some("esquerda") => Edge::Left,
        Some("direita") => Edge::Right,
        Some("topo") => Edge::Top,
        _ => Edge::Bottom,
    }
}

/// Onde a janela da Dock fica: centrada na borda escolhida da área útil.
fn dock_origin(area: (f64, f64, f64, f64), pw: f64, ph: f64, edge: Edge) -> (i32, i32) {
    let (x, y, w, h) = area;
    let (px, py) = match edge {
        Edge::Bottom => (x + (w - pw) / 2.0, y + h - ph),
        Edge::Top => (x + (w - pw) / 2.0, y),
        Edge::Left => (x, y + (h - ph) / 2.0),
        Edge::Right => (x + w - pw, y + (h - ph) / 2.0),
    };
    (px.round() as i32, py.round() as i32)
}

fn place_dock(win: &Window, view: &WebView, area: (f64, f64, f64, f64), scale: f64, width: f64, height: f64, edge: Edge) {
    // `area` é física (ver monitor_area); width/height vêm em CSS px (lógico)
    // da própria página, então convertemos para física com a escala do
    // monitor ALVO antes de centralizar — `set_outer_position` lógica usa a
    // escala do monitor onde a janela está agora, que pode ser outro.
    let (px, py) = dock_origin(area, width * scale, height * scale, edge);
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
        // Sem moldura visível, mas o Windows ainda pode contar uma: soma a diferença.
        let (inner, outer) = (win.inner_size(), win.outer_size());
        let (fw, fh) = (outer.width.saturating_sub(inner.width) as i32, outer.height.saturating_sub(inner.height) as i32);
        let (w, h) = ((width * scale).round() as i32 + fw, (height * scale).round() as i32 + fh);
        if win.outer_position().is_ok_and(|p| (p.x, p.y) == (px, py)) && (outer.width as i32, outer.height as i32) == (w, h) {
            return;
        }
        // Lugar e tamanho de uma vez só: em dois passos, a barra pulava na tela.
        // SAFETY: a janela é nossa e está viva.
        unsafe { SetWindowPos(hwnd_of(win) as _, std::ptr::null_mut(), px, py, w, h, SWP_NOACTIVATE | SWP_NOZORDER) };
    }
    #[cfg(not(windows))]
    {
        win.set_inner_size(LogicalSize::new(width, height));
        win.set_outer_position(PhysicalPosition::new(px, py));
    }
    // Redimensionar a janela faz o WebView2 voltar a pintar a área nova opaca
    // (cinza): sem reaplicar o fundo transparente, essa borda aparece de novo.
    let _ = view.set_background_color((0, 0, 0, 0));
}

/// Põe a janela na frente das outras que também ficam sempre à vista.
fn raise(win: &Window) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};
        // SAFETY: a janela é nossa; nem lugar, nem tamanho, nem foco mudam.
        unsafe { SetWindowPos(hwnd_of(win) as _, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) };
    }
    #[cfg(not(windows))]
    let _ = win;
}

/// Um retângulo da página (CSS px) na tela, em pixels físicos: (x0, y0, x1, y1).
/// A janela cresce a partir da borda onde a Dock mora e do meio dela; contar
/// dali vale mesmo se o tamanho mudou depois de a página medir.
fn on_screen(d: &DockWin, r: [f64; 4], edge: Edge) -> Option<(f64, f64, f64, f64)> {
    let (_, _, page) = d.geo?;
    let (at, size, s) = (d.win.inner_position().ok()?, d.win.inner_size(), d.win.scale_factor());
    Some(rect_on_screen((at.x as f64, at.y as f64, size.width as f64, size.height as f64), page, r, s, edge))
}
fn rect_on_screen(win: (f64, f64, f64, f64), page: [f64; 4], r: [f64; 4], s: f64, edge: Edge) -> (f64, f64, f64, f64) {
    let (wx, wy, ww, wh) = win;
    let (mid_x, mid_y) = (wx + ww / 2.0 - page[2] * s / 2.0, wy + wh / 2.0 - page[3] * s / 2.0);
    let (ox, oy) = match edge {
        Edge::Bottom => (mid_x, wy + wh - page[3] * s),
        Edge::Top => (mid_x, wy),
        Edge::Left => (wx, mid_y),
        Edge::Right => (wx + ww - page[2] * s, mid_y),
    };
    (ox + r[0] * s, oy + r[1] * s, ox + (r[0] + r[2]) * s, oy + (r[1] + r[3]) * s)
}

/// Onde está o mouse em relação à Dock: (encostou na borda, sobre a Dock, perto da borda).
fn dock_pointer(d: &DockWin, edge: Edge) -> Option<(bool, bool, bool)> {
    let (win, monitor) = (&d.win, &d.monitor);
    let c = win.cursor_position().ok()?;
    let pos = win.outer_position().ok()?;
    let size = win.outer_size();
    let scale = monitor.scale_factor();
    let (mtop, mbottom) = (monitor.position().y as f64, (monitor.position().y + monitor.size().height as i32) as f64);
    let (mleft, mright) = (monitor.position().x as f64, (monitor.position().x + monitor.size().width as i32) as f64);
    let margin = 24.0 * scale;
    // A janela é bem maior que a barra (cabe um painel): vale a barra, com a
    // folga dos ícones ampliados e das dicas.
    let (bx0, by0, bx1, by1) = match d.geo.and_then(|g| on_screen(d, g.0, edge)) {
        Some((x0, y0, x1, y1)) => {
            let grow = 48.0 * scale;
            (x0 - grow, y0 - grow, x1 + grow, y1 + grow)
        }
        None => (pos.x as f64, pos.y as f64, pos.x as f64 + size.width as f64, pos.y as f64 + size.height as f64),
    };
    let (x0, x1, y0, y1) = (bx0 - margin, bx1 + margin, by0 - margin, by1 + margin);
    let over = c.x >= x0 && c.x <= x1 && c.y >= y0 && c.y <= y1;
    // Encostar na borda, mais ou menos junto da Dock, faz ela aparecer. A faixa
    // é estreita: com outro monitor colado ali, o cursor continua andando nele,
    // e sem o outro limite isso também contaria como "na borda".
    let reach = 120.0 * scale;
    let (along_x, along_y) = (c.x >= x0 - reach && c.x <= x1 + reach, c.y >= y0 - reach && c.y <= y1 + reach);
    let at = match edge {
        Edge::Bottom => c.y >= mbottom - 3.0 && c.y <= mbottom + 8.0 && c.y > mtop && along_x,
        Edge::Top => c.y <= mtop + 3.0 && c.y >= mtop - 8.0 && c.y < mbottom && along_x,
        Edge::Left => c.x <= mleft + 3.0 && c.x >= mleft - 8.0 && c.x < mright && along_y,
        Edge::Right => c.x >= mright - 3.0 && c.x <= mright + 8.0 && c.x > mleft && along_y,
    };
    // Perto: a menos de 160 px da borda, na mesma faixa. Só aí vale olhar o mouse depressa.
    let band = 160.0 * scale;
    let near = match edge {
        Edge::Bottom => c.y >= mbottom - band && along_x,
        Edge::Top => c.y <= mtop + band && along_x,
        Edge::Left => c.x <= mleft + band && along_y,
        Edge::Right => c.x >= mright - band && along_y,
    };
    Some((at, over, near))
}

/// O estado que a página da Dock desenha.
fn dock_state(d: &dock::Dock) -> String {
    let apps = d.current().map(|e| e.apps.clone()).unwrap_or_default();
    serde_json::json!({
        "envs": d.envs.iter().map(|e| serde_json::json!({"name": e.name, "color": e.color, "theme": e.theme})).collect::<Vec<_>>(),
        "active": d.active,
        "apps": apps,
        "look": d.look,
    })
    .to_string()
}

/// O que está aberto, do jeito que a página desenha: o pontinho dos apps
/// fixados (1 aberto, 2 na frente) e os abertos que não estão fixados.
fn dock_live(d: &dock::Dock, sample: &system::Sample, targets: &mut std::collections::HashMap<String, Option<String>>) -> serde_json::Value {
    let pinned = d.current().map(|e| e.apps.clone()).unwrap_or_default();
    let mut run = serde_json::Map::new();
    let mut taken = std::collections::HashSet::new();
    for a in &pinned {
        let t = targets.entry(a.path.clone()).or_insert_with(|| dock::target(&a.path)).clone();
        let Some(t) = t else { continue };
        let wins: Vec<_> = sample.wins.iter().filter(|w| w.exe == t).collect();
        if !wins.is_empty() {
            run.insert(a.path.to_lowercase(), serde_json::json!(if wins.iter().any(|w| w.front) { 2 } else { 1 }));
            taken.insert(t);
        }
    }
    let mut open: Vec<serde_json::Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for w in &sample.wins {
        if taken.contains(&w.exe) || !seen.insert(w.exe.clone()) {
            continue;
        }
        let front = sample.wins.iter().any(|x| x.exe == w.exe && x.front);
        let name = sample.names.get(&w.exe).cloned().unwrap_or_else(|| system::app_name(&w.path));
        open.push(serde_json::json!({"name": name, "path": w.path, "front": front}));
    }
    // Processador e memória mudam a cada medida: só vão à página com o widget
    // Sistema na Dock, para a página não acordar à toa a cada segundo e meio.
    // O mascote também anda conforme essas medidas.
    let sys = d.look.get("widgets").and_then(|w| w.as_array()).is_none() || has_widget(&d.look, "sistema") || d.look.get("pet").is_some_and(|p| p.is_object());
    let net = sample.net.filter(|_| has_widget(&d.look, "rede")).map(|(down, up)| serde_json::json!({"down": down.round(), "up": up.round()}));
    let kbd = sample.kbd.clone().filter(|_| has_widget(&d.look, "layout"));
    serde_json::json!({
        "run": run, "open": open,
        "cpu": sample.cpu.filter(|_| sys).map(|c| c.round()), "mem": sample.mem.filter(|_| sys).map(|m| m.round()), "net": net,
        "battery": sample.battery, "trash": sample.trash, "downloads": sample.downloads, "kbd": kbd,
    })
}

/// O widget está na Dock (sozinho ou numa pilha).
fn has_widget(look: &serde_json::Value, id: &str) -> bool {
    look.get("widgets").and_then(|w| w.as_array()).is_some_and(|ws| {
        ws.iter().any(|w| w.as_str() == Some(id) || w.as_array().is_some_and(|s| s.iter().any(|x| x.as_str() == Some(id))))
    })
}

/// As janelas de um app da Dock: pelo destino do atalho (fixado) ou pelo
/// próprio executável (aberto sem estar fixado).
fn app_windows<'a>(path: &str, sample: &'a system::Sample, targets: &mut std::collections::HashMap<String, Option<String>>) -> Vec<&'a system::Win> {
    let t = targets.entry(path.to_string()).or_insert_with(|| dock::target(path)).clone().unwrap_or_else(|| path.to_lowercase());
    sample.wins.iter().filter(|w| w.exe == t).collect()
}

/// Uma Dock por monitor: cada uma substitui a barra de tarefas do seu monitor,
/// mas compartilham o mesmo estado (ambientes, apps, ícones).
struct DockWin {
    win: Window,
    view: WebView,
    monitor: tao::monitor::MonitorHandle,
    size: (f64, f64),
    shown: bool,
    hidden: bool,
    seen: Instant,
    area: (f64, f64, f64, f64),
    /// Um painel da Dock está aberto (ajustes, menu…): não some sozinha.
    popped: bool,
    /// A barra e a casinha da Faísca, medidas pela página (CSS px, na janela).
    geo: Option<([f64; 4], [f64; 4], [f64; 4])>,
    /// Onde a janela recebe o mouse (vazio: ela toda).
    hits: Vec<[f64; 4]>,
}

/// Retângulos que a página manda, em CSS px: "x,y,w,h;x,y,w,h".
fn parse_rects(s: &str) -> Vec<[f64; 4]> {
    s.split(';')
        .filter_map(|r| {
            let v: Vec<f64> = r.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            (v.len() == 4 && v.iter().all(|n| n.is_finite() && n.abs() < 100_000.0) && v[2] > 0.0 && v[3] > 0.0).then(|| [v[0], v[1], v[2], v[3]])
        })
        .take(16)
        .collect()
}

/// Só os retângulos recebem o mouse: no resto da janela (transparente) o
/// clique passa para o que está embaixo, como se ela não estivesse ali. Sem
/// retângulos, a janela inteira volta a receber.
fn set_hit(win: &Window, rects: &[[f64; 4]]) {
    #[cfg(windows)]
    // SAFETY: a região é criada aqui e entregue ao sistema (SetWindowRgn fica
    // dona dela); as partes são apagadas depois de somadas.
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR};
        let hwnd = hwnd_of(win) as windows_sys::Win32::Foundation::HWND;
        if rects.is_empty() {
            SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            return;
        }
        let scale = win.scale_factor();
        // A região conta do canto da janela inteira; a página, do canto de dentro.
        let (ox, oy) = match (win.inner_position(), win.outer_position()) {
            (Ok(i), Ok(o)) => ((i.x - o.x) as f64, (i.y - o.y) as f64),
            _ => (0.0, 0.0),
        };
        let rgn = CreateRectRgn(0, 0, 0, 0);
        for r in rects {
            let part = CreateRectRgn(
                (ox + r[0] * scale).floor() as i32,
                (oy + r[1] * scale).floor() as i32,
                (ox + (r[0] + r[2]) * scale).ceil() as i32,
                (oy + (r[1] + r[3]) * scale).ceil() as i32,
            );
            CombineRgn(rgn, rgn, part, RGN_OR);
            DeleteObject(part as _);
        }
        SetWindowRgn(hwnd, rgn, 1);
    }
    #[cfg(not(windows))]
    let _ = (win, rects);
}

/// Mostra ou esconde uma janela recortada. O recorte só vale com a janela à
/// vista e já pintada: aplicado com ela escondida, ou antes do primeiro quadro
/// depois de aparecer, o WebView2 para de pintar. Por isso, ao aparecer, ela
/// recebe o mouse inteira até a página desenhar e mandar o recorte de novo
/// (`hitsAgain`).
fn show_win(win: &Window, view: &WebView, on: bool, hits: &[[f64; 4]]) {
    if on {
        if !win.is_visible() {
            set_hit(win, &[]);
            let _ = view.set_visible(true);
            win.set_visible(true);
            let _ = view.evaluate_script("window.hitsAgain && hitsAgain()");
        } else {
            set_hit(win, hits);
        }
    } else {
        set_hit(win, &[]);
        win.set_visible(false);
        // Escondida, a página também para: sem quadros nem relógios à toa.
        let _ = view.set_visible(false);
    }
}

/// O chão da Faísca e a porta da casinha, pela Dock onde ela mora (física).
/// Sem Dock embaixo, não há casa: ela fica no chão da tela.
fn pet_floor(d: &DockWin, edge: Edge, dock_on: bool) -> (walk::Floor, Option<f64>) {
    let (ax, ay, aw, ah) = d.area;
    let mut floor = walk::Floor { bar: None, ground: ay + ah, left: ax, right: ax + aw };
    let mut door = None;
    if dock_on && edge == Edge::Bottom {
        if let Some((bar, home)) = d.geo.and_then(|g| Some((on_screen(d, g.0, edge)?, on_screen(d, g.1, edge)?))) {
            door = Some((home.0 + home.2) / 2.0);
            if d.shown && !d.hidden {
                // Pisa um tiquinho dentro da barra, como quem senta nela.
                floor.bar = Some((bar.0, bar.2, bar.1 + 3.0 * d.win.scale_factor()));
            }
        }
    }
    (floor, door)
}

/// Põe a janela da Faísca onde ela está (pé no chão, centrada no corpo).
fn put_pet(pet: &Window, w: &walk::Walker) {
    let (Ok(i), Ok(o)) = (pet.inner_position(), pet.outer_position()) else { return };
    let size = pet.inner_size();
    let (ox, oy) = ((i.x - o.x) as f64, (i.y - o.y) as f64);
    let x = w.x - ox - size.width as f64 / 2.0;
    // O desenho termina um pouco acima da borda da janela (a sombra fica embaixo).
    let y = w.y - oy - size.height as f64 + 3.0 * w.scale;
    pet.set_outer_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

/// Onde a Faísca está, pela janela (depois de arrastada).
fn pet_spot(pet: &Window, scale: f64) -> Option<(f64, f64)> {
    let (Ok(i), Ok(o)) = (pet.inner_position(), pet.outer_position()) else { return None };
    let size = pet.inner_size();
    let (ox, oy) = ((i.x - o.x) as f64, (i.y - o.y) as f64);
    Some((o.x as f64 + ox + size.width as f64 / 2.0, o.y as f64 + oy + size.height as f64 - 3.0 * scale))
}

/// O botão esquerdo ainda está apertado (arrastando a Faísca)?
fn mouse_down() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
        // SAFETY: só lê o estado do botão.
        (unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } as u16 & 0x8000) != 0
    }
    #[cfg(not(windows))]
    false
}

/// Ícones de verdade, tirados em segundo plano para a Dock abrir na hora.
fn load_icons(apps: Vec<dock::App>, proxy: tao::event_loop::EventLoopProxy<UserEvent>) {
    if apps.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        dock::com_init();
        // Logo depois de entrar no Windows (ou com vários pedidos juntos) o Shell
        // às vezes não devolve o ícone: tenta de novo antes de ficar com a letra.
        let mut left = apps;
        for wait in [0, 400, 1500, 5000] {
            std::thread::sleep(Duration::from_millis(wait));
            left.retain(|a| match dock::icon_png(&a.path) {
                Some(png) => {
                    let _ = proxy.send_event(UserEvent::DockIcon(a.path.clone(), dock::base64(&png)));
                    false
                }
                None => true,
            });
            if left.is_empty() {
                break;
            }
        }
    });
}

fn main() {
    // No Linux, o WebKitGTK no modo de composição redesenha a janela inteira a cada
    // quadro (sem placa de vídeo, em OpenGL emulado na CPU): o mascote andando ia de
    // 2% a 20% de um núcleo. Pintando só o que mudou, a Dock fica leve. OFICINA_GPU=1
    // volta ao modo de composição.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() && std::env::var_os("OFICINA_GPU").is_none() {
        // Antes de qualquer thread: ninguém mais lê o ambiente ainda.
        unsafe { std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1") };
    }
    #[cfg(windows)]
    {
        let restarting = std::env::args().any(|a| a == "--reiniciar");
        if !instance::claim(if restarting { 10_000 } else { 0 }) {
            return;
        }
        // Se o app cair, a barra de tarefas não pode ficar escondida.
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            set_taskbar_visible(true);
            default(info);
        }));
    }
    let Some(mode) = find_faisca() else {
        eprintln!("Não achei a Faísca na rede nem consegui ligar o oficinad.");
        return;
    };
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    #[cfg(windows)]
    {
        let p = proxy.clone();
        instance::on_second(move || {
            let _ = p.send_event(UserEvent::Again);
        });
        let p = proxy.clone();
        instance::on_quit(move || {
            let _ = p.send_event(UserEvent::Quit);
        });
    }

    let mut pet_builder = WindowBuilder::new()
        .with_title("Faísca")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(200.0, 240.0));
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowBuilderExtWindows;
        // DWM blur-behind (padrão do tao p/ janela transparente) não combina com a
        // composição do WebView2: fica opaca. Com WS_EX_NOREDIRECTIONBITMAP funciona.
        pet_builder = pet_builder.with_skip_taskbar(true).with_no_redirection_bitmap(true);
    }
    let pet = pet_builder.build(&event_loop).expect("janela do pet");
    #[cfg(windows)]
    square_corners(&pet);
    // Fora da tela até ser escondida: quem escolhe onde ela aparece é o passeio.
    pet.set_outer_position(PhysicalPosition::new(-32000, -32000));

    // A conversa só existe enquanto é usada: nasce ao abrir e, em casa, some
    // um minuto depois de fechada (o histórico volta do núcleo ao abrir de novo).
    let mut chat: Option<(Window, WebView)> = None;
    let mut chat_closed: Option<Instant> = None;

    let p = proxy.clone();
    let pet_view: WebView = WebViewBuilder::new_with_web_context(&mut web_context())
        .with_transparent(true)
        .with_initialization_script(&mode.script())
        .with_url(format!("{}/ui/pet.html", mode.base()))
        .with_ipc_handler(move |req| {
            let _ = p.send_event(UserEvent::Pet(req.body().clone()));
        })
        .attach(&pet)
        .expect("pet");

    // A Dock, como no Mac: ambientes, apps fixados e a casinha da Faísca. Uma
    // por monitor, cada uma substituindo a barra de tarefas do seu monitor.
    let mut dock_data = dock::Dock::open(&data_dir());
    let mut dock_icons: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut icons_loose: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut dock_peek_until: Option<Instant> = None;
    let monitors: Vec<_> = event_loop.available_monitors().collect();
    dock::BIG_ICONS.store(monitors.iter().any(|m| m.scale_factor() > 1.25), std::sync::atomic::Ordering::Relaxed);
    let mut docks: Vec<DockWin> = monitors
        .into_iter()
        .enumerate()
        .map(|(i, monitor)| {
            let area = monitor_area(&monitor);
            let mut dock_builder = WindowBuilder::new()
                .with_title("Dock da Faísca")
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top(true)
                .with_resizable(false)
                .with_inner_size(LogicalSize::new(600.0, 150.0))
                // Aparece quando a página medir a barra, já no lugar certo.
                .with_visible(false);
            #[cfg(windows)]
            {
                use tao::platform::windows::WindowBuilderExtWindows;
                dock_builder = dock_builder.with_skip_taskbar(true).with_no_redirection_bitmap(true);
            }
            let win = dock_builder.build(&event_loop).expect("janela da Dock");
            let scale = monitor.scale_factor();
            let (pw, ph) = (600.0 * scale, 150.0 * scale);
            win.set_outer_position(PhysicalPosition::new((area.0 + (area.2 - pw) / 2.0).round() as i32, (area.1 + area.3 - ph).round() as i32));
            #[cfg(windows)]
            square_corners(&win);
            let p = proxy.clone();
            let view: WebView = WebViewBuilder::new_with_web_context(&mut web_context())
                .with_transparent(true)
                .with_initialization_script(mode.script())
                .with_url(format!("{}/ui/dock.html", mode.base()))
                .with_ipc_handler(move |req| {
                    let _ = p.send_event(UserEvent::Dock(i, req.body().clone()));
                })
                .attach(&win)
                .expect("Dock");
            DockWin { win, view, monitor, size: (600.0, 150.0), shown: false, hidden: false, seen: Instant::now(), area, popped: false, geo: None, hits: Vec::new() }
        })
        .collect();

    // A prévia das janelas, uma só para todas as Docks (só o Windows desenha
    // as miniaturas; nos outros sistemas ela nunca aparece).
    let peek_win = {
        let mut b = WindowBuilder::new()
            .with_title("")
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top(true)
            .with_focused(false)
            .with_visible(false)
            .with_background_color((32, 32, 36, 255))
            .with_inner_size(LogicalSize::new(240.0, 160.0));
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowBuilderExtWindows;
            b = b.with_skip_taskbar(true);
        }
        b.build(&event_loop).expect("prévia das janelas")
    };
    let peek_hwnd = hwnd_of(&peek_win);
    peek::prepare(peek_hwnd);
    let mut peek = peek::Peek::default();
    let mut peek_hide: Option<Instant> = None;
    let mut peek_at = (0.0, 0.0);
    // A bandeja do Windows fica na barra de tarefas, que a Dock esconde: o
    // widget Bandeja traz a barra de volta por um tempo.
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut tray_until: Option<Instant> = None;
    let mut media_proc: Option<std::process::Child> = None;
    let mut media_last = String::new();
    sync_media(&mut media_proc, &dock_data.look, &proxy);
    let mut tray_svc: Option<tray::Tray> = None;
    let mut tray_last = String::new();
    let (mut wall_last, mut wall_at, mut wall_stamp) = (String::new(), None::<Instant>, wall::Stamp::default());
    sync_tray(&mut tray_svc, &dock_data.look, &proxy);

    // O sistema medido fora do laço de eventos (a cada segundo e meio no
    // Windows, 5 s no resto): janelas abertas, processador, memória, bateria,
    // Lixeira e Downloads novos.
    let downloads_seen = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(dock_data.downloads_seen));
    // A rede só é medida com o widget Rede na Dock.
    let want_net = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(has_widget(&dock_data.look, "rede")));
    let want_kbd = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(has_widget(&dock_data.look, "layout")));
    // Quanto medir: com a Dock à vista, a cada 1,5 s; escondida (auto-ocultar), a
    // cada 6 s; desligada, a cada 20 s (só o mascote e os avisos da Faísca).
    // Ao reaparecer, a medida vem na hora (`unpark`).
    let pace = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(if dock_data.visible { 0 } else { 2 }));
    let sampler_thread = {
        let p = proxy.clone();
        let seen = downloads_seen.clone();
        let net = want_net.clone();
        let kbd = want_kbd.clone();
        let pace = pace.clone();
        std::thread::spawn(move || {
            let mut sampler = system::Sampler::default();
            loop {
                let s = sampler.sample(seen.load(std::sync::atomic::Ordering::Relaxed), net.load(std::sync::atomic::Ordering::Relaxed), kbd.load(std::sync::atomic::Ordering::Relaxed));
                if p.send_event(UserEvent::Live(Box::new(s))).is_err() {
                    break;
                }
                // No Windows as janelas abertas pedem medida frequente; fora
                // dele só há processador, memória e Lixeira, que mudam devagar.
                let ms = match pace.load(std::sync::atomic::Ordering::Relaxed) {
                    0 if cfg!(windows) => 1500,
                    0 => 5000,
                    1 => 6000,
                    _ => 20_000,
                };
                std::thread::park_timeout(Duration::from_millis(ms));
            }
        })
        .thread()
        .clone()
    };
    // Acerta o ritmo do medidor com o estado das Docks.
    let set_pace = move |docks: &[DockWin], visible: bool| {
        let p = if !visible { 2 } else if docks.iter().any(|d| d.shown && !d.hidden) { 0 } else { 1 };
        if pace.swap(p, std::sync::atomic::Ordering::Relaxed) > p {
            sampler_thread.unpark();
        }
    };
    let mut sample = system::Sample::default();
    let mut targets: std::collections::HashMap<String, Option<String>> = std::collections::HashMap::new();
    let mut last_live = String::new();
    // Processador e memória vão à Dock a cada 5 s, não a cada medida: cada
    // número novo redesenha a barra (no Linux sem placa de vídeo, isso pesa).
    let mut cpu_shown = serde_json::Value::Null;
    let mut cpu_at = Instant::now() - Duration::from_secs(60);
    let mut icons_asked: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut follow = system::Follow::default();

    let status = MenuItem::new(mode.label(), false, None);
    let show_dock = CheckMenuItem::new("Mostrar Dock", true, dock_data.visible, None);
    let autohide = CheckMenuItem::new("Ocultar a Dock automaticamente", true, dock_data.autohide, None);

    // Atalhos globais, como no Mac: Ctrl+Alt+1–9 troca o ambiente da Dock e
    // Ctrl+Alt+Espaço abre e fecha a conversa.
    let hotkeys = GlobalHotKeyManager::new().ok();
    let mut hotkey_env: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let chat_key = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);
    if let Some(m) = &hotkeys {
        let digits = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5, Code::Digit6, Code::Digit7, Code::Digit8, Code::Digit9];
        for (i, code) in digits.into_iter().enumerate() {
            let k = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), code);
            if m.register(k).is_ok() {
                hotkey_env.insert(k.id(), i);
            }
        }
        let _ = m.register(chat_key);
    }
    let p = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            let _ = p.send_event(UserEvent::Hotkey(e.id));
        }
    }));
    let talk = MenuItem::new("Conversar	Ctrl+Alt+Espaço", true, None);
    let suggest = MenuItem::new("Me sugere algo", matches!(mode, Mode::Home { .. }), None);
    let call = MenuItem::new("Chamar a Faísca para cá", matches!(mode, Mode::Body { .. }), None);
    let show_pet = CheckMenuItem::new("Mostrar a Faísca na tela", true, dock_data.pet_visible, None);
    let start_up = CheckMenuItem::new(if cfg!(windows) { "Iniciar com o Windows" } else { "Iniciar com o sistema" }, true, autostart::enabled(), None);
    let search = MenuItem::new("Procurar a Faísca na rede de novo", true, None);
    let quit = MenuItem::new("Sair da Oficina", true, None);
    let update_item = MenuItem::new(if BUILD.is_some() { "Procurar atualização" } else { "Versão de desenvolvimento" }, BUILD.is_some(), None);
    let mut update_url: Option<String> = None;
    let menu = Menu::new();
    let sep = [PredefinedMenuItem::separator(), PredefinedMenuItem::separator(), PredefinedMenuItem::separator(), PredefinedMenuItem::separator()];
    let mut items: Vec<&dyn tray_icon::menu::IsMenuItem> = vec![&status, &sep[3], &talk];
    if matches!(mode, Mode::Home { .. }) {
        items.push(&suggest);
    } else {
        items.push(&call);
    }
    items.extend_from_slice(&[&sep[0], &show_pet, &show_dock, &autohide, &start_up, &sep[1], &search, &update_item, &sep[2], &quit]);
    let _ = menu.append_items(&items);
    // O mesmo menu abre no botão direito da Faísca.
    #[cfg_attr(not(windows), allow(unused_variables))]
    let pet_menu = menu.clone();
    // Procura build nova meio minuto depois de abrir e a cada 6 horas.
    if BUILD.is_some() {
        let p = proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(30));
            while p.send_event(UserEvent::CheckUpdate).is_ok() {
                std::thread::sleep(Duration::from_secs(6 * 3600));
            }
        });
    }
    let check_update = |view: &WebView, manual: bool| {
        if let Some(b) = BUILD.and_then(|b| b.parse::<u32>().ok()) {
            let _ = view.evaluate_script(&format!("Oficina.update({b}, \"{}\", {manual})", if cfg!(windows) { "windows" } else { "linux" }));
        }
    };
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = p.send_event(UserEvent::Menu(e.id));
    }));
    // Clique no ícone da bandeja abre a conversa; o botão direito, o menu.
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: TrayButton::Left, button_state: MouseButtonState::Up, .. } = e {
            let _ = p.send_event(UserEvent::TrayClick);
        }
    }));
    let mut tray: Option<TrayIcon> = None;
    let mut menu = Some(menu);

    let chat_script = mode.script();
    let chat_url = format!("{}/ui/chat.html", mode.base());
    // Cria a conversa se ainda não existe; `show` a traz para a frente.
    let open_chat = move |chat: &mut Option<(Window, WebView)>, target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, show: bool| {
        if chat.is_none() {
            let Ok(win) = WindowBuilder::new().with_title("Faísca").with_visible(false).with_inner_size(LogicalSize::new(440.0, 640.0)).build(target) else { return };
            let Ok(view) = WebViewBuilder::new_with_web_context(&mut web_context()).with_initialization_script(&chat_script).with_url(&chat_url).attach(&win) else { return };
            *chat = Some((win, view));
        }
        if let (true, Some((win, view))) = (show, chat.as_ref()) {
            win.set_visible(true);
            win.set_focus();
            let _ = view.evaluate_script("Oficina.focus()");
        }
    };
    let home_mode = matches!(mode, Mode::Home { .. });

    // Reaplica a borda/cantos ao mostrar (o Windows reseta isso quando uma
    // janela escondida fica visível) e reposiciona no centro do monitor dela.
    let show_dock_win = |d: &mut DockWin| {
        show_win(&d.win, &d.view, true, &d.hits);
        rest_view(&d.view, false);
        #[cfg(windows)]
        square_corners(&d.win);
    };
    let render_all = |docks: &[DockWin], data: &dock::Dock, icons: &std::collections::HashMap<String, String>| {
        let state = dock_state(data);
        let apps = data.current().map(|e| e.apps.clone()).unwrap_or_default();
        for d in docks {
            let _ = d.view.evaluate_script(&format!("Dock.render({state})"));
            for a in &apps {
                if let Some(url) = icons.get(&a.path) {
                    let _ = d.view.evaluate_script(&format!("Dock.icon({}, {})", serde_json::json!(a.path), serde_json::json!(url)));
                }
            }
        }
        apps
    };

    let mut pointer_near = false;
    // A página da Faísca diz quando ela está aqui ("show"/"hide"); a pessoa pode
    // escondê-la de vez pela bandeja.
    let mut pet_here = true;
    // Mora na casinha da Dock e só aparece quando sai. (Escondida só depois de
    // montada: o WebView2 recusa uma janela que nasceu escondida.)
    pet.set_visible(false);
    let _ = pet_view.set_visible(false);
    rest_view(&pet_view, true);
    let mut pet_hits: Vec<[f64; 4]> = Vec::new();
    // Ela mora na casinha da Dock do monitor principal e sai para passear.
    let home_dock = event_loop
        .primary_monitor()
        .and_then(|p| docks.iter().position(|d| d.monitor.position() == p.position()))
        .unwrap_or(0);
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
    let mut walker = walk::Walker::new(Instant::now(), pet.scale_factor(), seed);
    let mut walk_last = Instant::now();
    let mut pet_due = Instant::now();
    let mut drag_since = Instant::now();
    let pet_born = Instant::now();
    // Humor que a página manda: inquieta (sai mais) e dormindo (fica em casa).
    let mut pet_restless = false;
    let mut pet_sleeping = false;
    // Um balão com botões aberto: ela não sai andando no meio da conversa.
    let mut pet_talking = false;
    // O que a janela e a página fazem a cada fase do passeio.
    let pet_act = |act: walk::Act, w: &walk::Walker, pet: &Window, view: &WebView, docks: &[DockWin], show: bool, hits: &[[f64; 4]]| match act {
        walk::Act::Rise => {
            put_pet(pet, w);
            if show {
                show_win(pet, view, true, hits);
                rest_view(view, false);
            }
            let _ = view.evaluate_script("Oficina.rise()");
            for d in docks {
                let _ = d.view.evaluate_script("Dock.away(true)");
            }
        }
        walk::Act::Walk { ms, right, fast } => {
            let _ = view.evaluate_script(&format!("Oficina.walk({ms}, {right}, {fast})"));
        }
        walk::Act::Stop => {
            let _ = view.evaluate_script("Oficina.walk(0)");
        }
        walk::Act::Dive => {
            let _ = view.evaluate_script("Oficina.dive()");
        }
        walk::Act::Hidden => {
            show_win(pet, view, false, hits);
            rest_view(view, true);
            let _ = view.evaluate_script("Oficina.home(true)");
            for d in docks {
                let _ = d.view.evaluate_script("Dock.away(false)");
            }
        }
    };
    event_loop.run(move |event, target, flow| {
        // Com auto-ocultar, olha o mouse a cada 120 ms quando ele está perto da borda
        // e a cada 400 ms longe dela; sem auto-ocultar, só confere a área dos
        // monitores a cada 3 s (resolução ou barra de tarefas mudaram).
        let watching = dock_data.visible && dock_data.autohide && docks.iter().any(|d| d.shown);
        let next = Instant::now()
            + match (watching, pointer_near) {
                (true, true) => Duration::from_millis(120),
                (true, false) => Duration::from_millis(400),
                _ => Duration::from_secs(3),
            };
        let next = peek_hide.map_or(next, |t| t.min(next));
        let chat_gone = chat_closed.map(|t| t + Duration::from_secs(60));
        let next = chat_gone.map_or(next, |t| t.min(next));
        *flow = ControlFlow::WaitUntil(tray_until.map_or(next, |t| t.min(next)));
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                #[cfg(windows)]
                if tray_until.is_some_and(|t| Instant::now() >= t) {
                    if cursor_on_taskbar() {
                        tray_until = Some(Instant::now() + Duration::from_secs(3));
                    } else {
                        tray_until = None;
                        if dock_data.visible {
                            set_taskbar_visible(false);
                        }
                    }
                }
                if chat_gone.is_some_and(|t| Instant::now() >= t) {
                    chat_closed = None;
                    if home_mode && chat.as_ref().is_some_and(|(w, _)| !w.is_visible()) {
                        chat = None;
                    }
                }
                if peek_hide.is_some_and(|t| Instant::now() >= t) {
                    peek_hide = None;
                    peek.hide(peek_hwnd);
                }
                for d in &mut docks {
                    let area = monitor_area(&d.monitor);
                    if area != d.area {
                        d.area = area;
                        place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                    }
                }
                if watching {
                    let now = Instant::now();
                    // Quanto tempo a Dock espera, sem o mouse, para sumir (Ajustes › Aparência).
                    let hide_after = Duration::from_millis(dock_data.look.get("hide_delay").and_then(|v| v.as_u64()).unwrap_or(800).clamp(200, 5000));
                    let peeking = dock_peek_until.is_some_and(|t| now < t);
                    pointer_near = false;
                    for d in &mut docks {
                        let picker = d.popped;
                        if let Some((at_edge, over, near)) = dock_pointer(d, edge_of(&dock_data.look)) {
                            pointer_near |= near || over;
                            if over || peek.shown {
                                d.seen = now;
                            }
                            // Escondida e o mouse ou encostou embaixo ou já está sobre a área
                            // dela (sua margem é generosa e chega perto do fundo da tela):
                            // os dois casos devem reaparecer, não só o primeiro que bater.
                            if d.hidden && (at_edge || over) {
                                d.hidden = false;
                                d.seen = now;
                                place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                                show_dock_win(d);
                                let _ = d.view.evaluate_script("Dock.appear()");
                            }
                        }
                        if !d.hidden && !peeking && !picker && now.duration_since(d.seen) > hide_after {
                            d.hidden = true;
                            show_win(&d.win, &d.view, false, &d.hits);
                            rest_view(&d.view, true);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::Hotkey(id)) => {
                if id == chat_key.id() {
                    match &chat {
                        Some((w, _)) if w.is_visible() => {
                            w.set_visible(false);
                            chat_closed = Some(Instant::now());
                        }
                        _ => open_chat(&mut chat, target, true),
                    }
                } else if let Some(i) = hotkey_env.get(&id).copied() {
                    let _ = proxy.send_event(UserEvent::Dock(0, format!("switch:{i}")));
                    // Mostra a Dock por um instante, para ver em que ambiente ficou.
                    if dock_data.visible {
                        dock_peek_until = Some(Instant::now() + Duration::from_millis(1500));
                        for d in &mut docks {
                            d.seen = Instant::now();
                            if d.hidden {
                                d.hidden = false;
                                place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                                show_dock_win(d);
                                let _ = d.view.evaluate_script("Dock.appear()");
                            }
                        }
                    }
                }
            }
            Event::NewEvents(StartCause::Init) => {
                // Longe de casa, as respostas chegam a qualquer hora e só existem na página.
                if !home_mode {
                    open_chat(&mut chat, target, false);
                }
                // A bandeja nasce com o laço de eventos rodando.
                tray = menu.take().and_then(|m| {
                    TrayIconBuilder::new()
                        .with_menu(Box::new(m))
                        .with_menu_on_left_click(false)
                        .with_tooltip("Faísca (botão direito: menu e Sair)")
                        .with_icon(tray_icon_image())
                        .build()
                        .ok()
                });
            }
            Event::WindowEvent { window_id, event, .. } if window_id == peek_win.id() => match event {
                // Clique traz a janela; botão do meio fecha, como na barra de tarefas.
                WindowEvent::CursorMoved { position, .. } => {
                    peek_hide = None;
                    peek_at = (position.x, position.y);
                    peek.hover(peek::hit(&peek.rects, position.x, position.y));
                }
                WindowEvent::CursorLeft { .. } => {
                    peek.hover(None);
                    peek_hide = Some(Instant::now() + Duration::from_millis(250));
                }
                WindowEvent::MouseInput { state: ElementState::Released, button, .. } => {
                    if let Some(h) = peek.window_at(peek_at.0, peek_at.1) {
                        match button {
                            MouseButton::Left => system::focus(&[h], false),
                            MouseButton::Middle => system::close(&[h]),
                            _ => {}
                        }
                        peek.hide(peek_hwnd);
                    }
                }
                _ => {}
            },
            Event::WindowEvent { window_id, event: WindowEvent::ScaleFactorChanged { .. }, .. } => {
                // Resolução ou escala mudaram: volta a Dock daquele monitor para o centro.
                if let Some(d) = docks.iter_mut().find(|d| d.win.id() == window_id) {
                    d.area = monitor_area(&d.monitor);
                    place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                // Fechar a conversa só esconde; a Faísca continua aqui.
                if let Some((w, _)) = chat.as_ref().filter(|(w, _)| w.id() == window_id) {
                    w.set_visible(false);
                    chat_closed = Some(Instant::now());
                }
            }
            Event::UserEvent(UserEvent::Pet(msg)) => match msg.as_str() {
                "chat" | "listen" => open_chat(&mut chat, target, true),
                "drag" => {
                    if !walker.home {
                        walker.dragging = true;
                        drag_since = Instant::now();
                        pet_due = Instant::now();
                        let _ = pet_view.evaluate_script("Oficina.walk(0)");
                        let _ = pet.drag_window();
                    }
                }
                "show" => {
                    pet_here = true;
                    let on = dock_data.pet_visible && !walker.home;
                    show_win(&pet, &pet_view, on, &pet_hits);
                    rest_view(&pet_view, !on);
                    pet_due = Instant::now();
                }
                "hide" => {
                    pet_here = false;
                    show_win(&pet, &pet_view, false, &pet_hits);
                    rest_view(&pet_view, true);
                }
                "out" => {
                    // Algo para dizer com botões: sai de casa e espera a resposta.
                    pet_talking = true;
                    if pet_here && dock_data.pet_visible {
                        let (floor, door) = pet_floor(&docks[home_dock], edge_of(&dock_data.look), dock_data.visible);
                        if let Some(a) = walker.call_out(door, &floor, Instant::now()) {
                            pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                        }
                        pet_due = Instant::now();
                    }
                }
                "quiet" => pet_talking = false,
                m if m.starts_with("mood:") => {
                    let (mood, sleeping) = m[5..].split_once(',').unwrap_or((&m[5..], "0"));
                    pet_restless = matches!(mood, "carente" | "entediada" | "curiosa");
                    pet_sleeping = sleeping == "1";
                }
                m if m.starts_with("hit:") => {
                    pet_hits = parse_rects(&m[4..]);
                    if pet.is_visible() {
                        set_hit(&pet, &pet_hits);
                    }
                }
                "menu" => {
                    // Botão direito na Faísca: o menu da bandeja, ali mesmo.
                    #[cfg(windows)]
                    {
                        use tray_icon::menu::ContextMenu;
                        // SAFETY: o hwnd é da janela do pet, viva enquanto o laço roda.
                        unsafe { pet_menu.show_context_menu_for_hwnd(hwnd_of(&pet), None) };
                    }
                }
                "forgotten" => {
                    // Esquecida no Mac: procura de novo na próxima vez que abrir.
                }
                m if m.starts_with("update:") => {
                    if let Some((n, url)) = update_link(&m[7..]) {
                        eprintln!("Oficina: build nova {n} em {url}");
                        update_item.set_text(format!("Atualizar para a build {n}"));
                        update_url = Some(url);
                    }
                }
                m if m.starts_with("update-open:") => {
                    if update_link(&format!("0 {}", &m[12..])).is_some() {
                        system::open_path(&m[12..]);
                    }
                }
                m if m.starts_with("relay:") => {
                    // Longe de casa a resposta só existe na página: cria a conversa (escondida) para guardá-la.
                    open_chat(&mut chat, target, false);
                    if let Some((_, v)) = &chat {
                        let _ = v.evaluate_script(&format!("Oficina.receive({})", &m[6..]));
                    }
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::DockPack(json)) => {
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.packIcons({json})"));
                }
            }
            Event::UserEvent(UserEvent::DockAgenda(json)) => {
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.agenda({json})"));
                }
            }
            Event::UserEvent(UserEvent::Tray(json)) => {
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.tray({json})"));
                }
                tray_last = json;
            }
            Event::UserEvent(UserEvent::Media(json)) => {
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.media({json})"));
                }
                media_last = json;
            }
            Event::UserEvent(UserEvent::Dock(i, msg)) => {
                let (cmd, arg) = msg.split_once(':').unwrap_or((msg.as_str(), ""));
                let mut changed = false;
                match cmd {
                    "ready" => {
                        if let (false, Some(d)) = (media_last.is_empty(), docks.get(i)) {
                            let _ = d.view.evaluate_script(&format!("Dock.media({media_last})"));
                        }
                        if let (false, Some(d)) = (tray_last.is_empty(), docks.get(i)) {
                            let _ = d.view.evaluate_script(&format!("Dock.tray({tray_last})"));
                        }
                        if let (false, Some(d)) = (wall_last.is_empty(), docks.get(i)) {
                            let _ = d.view.evaluate_script(&format!("Dock.wall(\"{wall_last}\")"));
                        }
                        if let (Mode::Home { token }, Some(d)) = (&mode, docks.get(i)) {
                            if let Some(c) = settings_tint(token) {
                                let _ = d.view.evaluate_script(&format!("Dock.tint({})", serde_json::json!(c)));
                            }
                        }
                        changed = true;
                    }
                    "trayclick" => {
                        if let (Some(t), Some((id, kind))) = (&tray_svc, arg.rsplit_once(',')) {
                            t.click(id, kind);
                        }
                    }
                    "tray" => {
                        #[cfg(windows)]
                        {
                            set_taskbar_visible(true);
                            system::press("tray");
                            tray_until = Some(Instant::now() + Duration::from_secs(10));
                        }
                    }
                    "packs" => {
                        let list = serde_json::json!(packs::list(&data_dir().join("icones")));
                        if let Some(d) = docks.get(i) {
                            let _ = d.view.evaluate_script(&format!("Dock.packs({list})"));
                        }
                    }
                    "pack" => {
                        let (name, p) = (arg.to_string(), proxy.clone());
                        std::thread::spawn(move || {
                            let icons = packs::load(&data_dir().join("icones"), &name);
                            let _ = p.send_event(UserEvent::DockPack(serde_json::json!({"name": name, "icons": icons}).to_string()));
                        });
                    }
                    "packdir" => {
                        let dir = data_dir().join("icones");
                        let _ = std::fs::create_dir_all(&dir);
                        system::open_path(&dir.to_string_lossy());
                    }
                    "agenda" => {
                        let (url, p) = (arg.to_string(), proxy.clone());
                        std::thread::spawn(move || {
                            let _ = p.send_event(UserEvent::DockAgenda(system::agenda(&url).to_string()));
                        });
                    }
                    "peek" => {
                        // O ícone sob o mouse, em px CSS da janela da Dock; vazio = saiu.
                        let req = serde_json::from_str::<serde_json::Value>(arg).ok();
                        let at = req.as_ref().and_then(|v| Some((v.get("path")?.as_str()?.to_string(), v["x"].as_f64()?, v["y"].as_f64()?, v["w"].as_f64()?, v["h"].as_f64()?)));
                        match (at, docks.get(i)) {
                            (Some((path, x, y, w, h)), Some(d)) if !d.popped => {
                                let hwnds: Vec<isize> = app_windows(&path, &sample, &mut targets).iter().filter(|w| !system::minimized(w.hwnd)).map(|w| w.hwnd).collect();
                                match d.win.inner_position() {
                                    Ok(pos) if !hwnds.is_empty() => {
                                        let s = d.monitor.scale_factor();
                                        let anchor = (pos.x as f64 + x * s, pos.y as f64 + y * s, w * s, h * s);
                                        let side = match edge_of(&dock_data.look) {
                                            Edge::Bottom => 0,
                                            Edge::Left => 1,
                                            Edge::Right => 2,
                                            Edge::Top => 3,
                                        };
                                        let (mp, ms) = (d.monitor.position(), d.monitor.size());
                                        peek.show(peek_hwnd, &hwnds, s, anchor, side, (mp.x as f64, mp.y as f64, ms.width as f64, ms.height as f64));
                                        peek_hide = None;
                                    }
                                    _ => peek.hide(peek_hwnd),
                                }
                            }
                            _ if peek.shown => peek_hide = Some(Instant::now() + Duration::from_millis(300)),
                            _ => {}
                        }
                    }
                    "open" => {
                        peek.hide(peek_hwnd);
                        let wins = app_windows(arg, &sample, &mut targets);
                        if wins.is_empty() {
                            dock::launch(arg)
                        } else {
                            system::focus(&wins.iter().map(|w| w.hwnd).collect::<Vec<_>>(), wins.iter().any(|w| w.front))
                        }
                    }
                    "new" => system::launch_new(arg),
                    "close" => system::close(&app_windows(arg, &sample, &mut targets).iter().map(|w| w.hwnd).collect::<Vec<_>>()),
                    "reveal" => {
                        let t = targets.entry(arg.to_string()).or_insert_with(|| dock::target(arg)).clone();
                        let real = t.and_then(|_| dock::target(arg)).filter(|p| std::path::Path::new(p).exists());
                        system::reveal(real.as_deref().unwrap_or(arg));
                    }
                    "pin" => {
                        if let Ok(app) = serde_json::from_str::<dock::App>(arg) {
                            dock_data.add(app);
                            changed = true;
                        }
                    }
                    "move" => {
                        let mut it = arg.split(',').filter_map(|v| v.parse::<usize>().ok());
                        if let (Some(a), Some(b)) = (it.next(), it.next()) {
                            dock_data.move_app(a, b);
                            changed = true;
                        }
                    }
                    "send" => {
                        if let Some((to, path)) = arg.split_once(':') {
                            dock_data.send(to.parse().unwrap_or(usize::MAX), path);
                            changed = true;
                        }
                    }
                    "env" => {
                        let mut parts = arg.splitn(3, ':');
                        let (op, a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                        match op {
                            "add" => dock_data.add_env(a),
                            "rename" => dock_data.rename_env(a.parse().unwrap_or(usize::MAX), b),
                            "delete" => dock_data.delete_env(a.parse().unwrap_or(usize::MAX)),
                            "color" => dock_data.color_env(a.parse().unwrap_or(usize::MAX), b),
                            "theme" => dock_data.theme_env(a.parse().unwrap_or(usize::MAX), b),
                            _ => {}
                        }
                        changed = true;
                    }
                    "look" => {
                        let look = serde_json::from_str::<serde_json::Value>(arg).ok().filter(|v| dock::valid_look(v) && *v != dock_data.look);
                        if let Some(v) = look {
                            let moved = edge_of(&v) != edge_of(&dock_data.look);
                            dock_data.look = v;
                            dock_data.save(&data_dir());
                            want_net.store(has_widget(&dock_data.look, "rede"), std::sync::atomic::Ordering::Relaxed);
                            want_kbd.store(has_widget(&dock_data.look, "layout"), std::sync::atomic::Ordering::Relaxed);
                            sync_media(&mut media_proc, &dock_data.look, &proxy);
                            sync_tray(&mut tray_svc, &dock_data.look, &proxy);
                            if moved {
                                for d in &docks {
                                    place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                                }
                            }
                            // As Docks dos outros monitores acompanham.
                            let state = dock_state(&dock_data);
                            for (_, d) in docks.iter().enumerate().filter(|(j, _)| *j != i) {
                                let _ = d.view.evaluate_script(&format!("Dock.render({state})"));
                            }
                        }
                    }
                    "stack" => {
                        dock_data.downloads_seen = system::now();
                        downloads_seen.store(dock_data.downloads_seen, std::sync::atomic::Ordering::Relaxed);
                        dock_data.save(&data_dir());
                        let list = system::downloads_dir().map(|d| system::recent(&d, 16)).unwrap_or_default();
                        let files: Vec<dock::App> = list.iter().filter(|e| !e.dir).map(|e| dock::App { name: e.name.clone(), path: e.path.clone() }).collect();
                        let _ = proxy.send_event(UserEvent::DockStack(i, serde_json::to_string(&list).unwrap_or_default()));
                        load_icons(files.into_iter().filter(|a| !dock_icons.contains_key(&a.path)).collect(), proxy.clone());
                    }
                    "file" => system::open_path(arg),
                    "folder" => {
                        if let Some(d) = system::downloads_dir() {
                            system::open_path(&d.to_string_lossy());
                        }
                    }
                    "trash" => {
                        if arg == "empty" { system::empty_trash() } else { system::open_trash() }
                    }
                    "system" => system::open_path(if cfg!(windows) { "taskmgr.exe" } else { "gnome-system-monitor" }),
                    "calendar" => system::press("calendar"),
                    "power" if cfg!(windows) => system::open_path("ms-settings:batterysaver"),
                    "say" => {
                        let _ = pet_view.evaluate_script(&format!("Oficina.say({})", serde_json::json!(arg)));
                    }
                    "pop" => {
                        if arg == "1" {
                            peek.hide(peek_hwnd);
                        }
                        if let Some(d) = docks.get_mut(i) {
                            d.popped = arg == "1";
                            if d.popped {
                                // O painel passa na frente da Faísca, não atrás dela.
                                raise(&d.win);
                            }
                            d.seen = Instant::now();
                        }
                    }
                    "autohide" => {
                        autohide.set_checked(!autohide.is_checked());
                        let _ = proxy.send_event(UserEvent::Menu(autohide.id().clone()));
                    }
                    "remove" => {
                        dock_data.remove(arg);
                        changed = true;
                    }
                    "switch" => {
                        let from = dock_data.active;
                        dock_data.switch(arg.parse().unwrap_or(0));
                        if dock_data.look.get("follow").and_then(|v| v.as_bool()).unwrap_or(false) {
                            let mut exes = |e: usize| -> Vec<String> {
                                let apps = dock_data.envs.get(e).map(|e| e.apps.clone()).unwrap_or_default();
                                apps.iter().filter_map(|a| targets.entry(a.path.clone()).or_insert_with(|| dock::target(&a.path)).clone()).collect()
                            };
                            let (leaving, entering) = (exes(from), exes(dock_data.active));
                            follow.switch(from, dock_data.active, &leaving, &entering, &sample.wins);
                        }
                        // Trocou de ambiente: um giro de alegria, onde ela estiver.
                        if from != dock_data.active && !walker.home {
                            let _ = pet_view.evaluate_script("Oficina.spin()");
                        }
                        changed = true;
                    }
                    "key" => system::press(arg),
                    "url" => {
                        system::open_url(arg);
                    }
                    "network" => system::open_network(),
                    "copy" if arg.len() <= 200 => system::copy(arg),
                    "github" => {
                        let p = proxy.clone();
                        std::thread::spawn(move || {
                            let _ = p.send_event(UserEvent::DockGithub(system::github().to_string()));
                        });
                    }
                    "add" => {
                        if let Ok(app) = serde_json::from_str::<dock::App>(arg) {
                            dock_data.add(app);
                            changed = true;
                        }
                    }
                    "hit" => {
                        if let Some(d) = docks.get_mut(i) {
                            d.hits = parse_rects(arg);
                            if d.win.is_visible() {
                                set_hit(&d.win, &d.hits);
                            }
                        }
                    }
                    "geo" => {
                        if let (Some(d), [bar, home, page]) = (docks.get_mut(i), parse_rects(arg).as_slice()) {
                            d.geo = Some((*bar, *home, *page));
                        }
                    }
                    "size" => {
                        let mut it = arg.split(',').filter_map(|v| v.parse::<f64>().ok());
                        if let (Some(w), Some(h)) = (it.next(), it.next()) {
                            if let Some(d) = docks.get_mut(i) {
                                d.size = (w.clamp(60.0, 4000.0), h.clamp(60.0, 4000.0));
                                place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                                if !d.shown {
                                    d.shown = true;
                                    d.seen = Instant::now();
                                    show_win(&d.win, &d.view, dock_data.visible, &d.hits);
                                    #[cfg(windows)]
                                    if dock_data.visible {
                                        square_corners(&d.win);
                                    }
                                }
                            }
                            // Primeira Dock a aparecer: some com a barra de tarefas (de todo monitor).
                            #[cfg(windows)]
                            if dock_data.visible && docks.iter().filter(|d| d.shown).count() == 1 {
                                set_taskbar_visible(false);
                            }
                        }
                    }
                    "picker" => {
                        let p = proxy.clone();
                        std::thread::spawn(move || {
                            let list = serde_json::to_string(&dock::installed()).unwrap_or_default();
                            let _ = p.send_event(UserEvent::DockApps(i, list));
                        });
                    }
                    "faisca" => open_chat(&mut chat, target, true),
                    // Ícones dos apps à vista no "Adicionar app": vão só para quem
                    // pediu, sem ficar guardados aqui.
                    "icons" => {
                        let paths: Vec<String> = serde_json::from_str(arg).unwrap_or_default();
                        let apps: Vec<dock::App> = paths.into_iter().take(40).map(|path| dock::App { name: String::new(), path }).collect();
                        icons_loose.extend(apps.iter().map(|a| a.path.clone()));
                        load_icons(apps, proxy.clone());
                    }
                    "quit" => {
                        shutdown(&mode);
                        *flow = ControlFlow::Exit;
                    }
                    _ => {}
                }
                if changed {
                    dock_data.save(&data_dir());
                    last_live.clear();
                    let _ = proxy.send_event(UserEvent::Live(Box::new(sample.clone())));
                    let apps = render_all(&docks, &dock_data, &dock_icons);
                    // Ícones já tirados vão do cache; só os novos passam pelo Shell.
                    load_icons(apps.into_iter().filter(|a| !dock_icons.contains_key(&a.path)).collect(), proxy.clone());
                }
            }
            Event::UserEvent(UserEvent::DockIcon(path, b64)) => {
                let url = format!("data:image/png;base64,{b64}");
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.icon({}, {})", serde_json::json!(path), serde_json::json!(url)));
                }
                if !icons_loose.remove(&path) {
                    dock_icons.insert(path, url);
                }
            }
            Event::UserEvent(UserEvent::DockWall(b64)) => {
                wall_last = format!("data:image/png;base64,{b64}");
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.wall(\"{wall_last}\")"));
                }
            }
            Event::UserEvent(UserEvent::Live(s)) => {
                sample = *s;
                // De carona na medida do sistema: o papel de parede mudou?
                if wall_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
                    wall_at = Some(Instant::now());
                    let now = wall::stamp();
                    if now != wall_stamp {
                        wall_stamp = now.clone();
                        let p = proxy.clone();
                        std::thread::spawn(move || {
                            if let Some(png) = wall::sample(&now) {
                                let _ = p.send_event(UserEvent::DockWall(dock::base64(&png)));
                            }
                        });
                    }
                }
                let mut live = dock_live(&dock_data, &sample, &mut targets);
                if cpu_at.elapsed() >= Duration::from_secs(5) {
                    cpu_shown = serde_json::json!([live["cpu"], live["mem"], live["net"]]);
                    cpu_at = Instant::now();
                }
                live["cpu"] = cpu_shown[0].clone();
                live["mem"] = cpu_shown[1].clone();
                live["net"] = cpu_shown[2].clone();
                let live = live.to_string();
                if live != last_live {
                    for d in &docks {
                        let _ = d.view.evaluate_script(&format!("Dock.live({live})"));
                    }
                    last_live = live;
                }
                // Ícone dos abertos que não estão fixados, uma vez cada.
                let new: Vec<dock::App> = sample
                    .wins
                    .iter()
                    .filter(|w| !dock_icons.contains_key(&w.path) && icons_asked.insert(w.path.clone()))
                    .map(|w| dock::App { name: String::new(), path: w.path.clone() })
                    .collect();
                load_icons(new, proxy.clone());
            }
            Event::UserEvent(UserEvent::DockGithub(json)) => {
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.github({json})"));
                }
            }
            Event::UserEvent(UserEvent::DockStack(i, list)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&format!("Dock.stack({list})"));
                }
            }
            Event::UserEvent(UserEvent::DockApps(i, list)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&format!("Dock.picker({list})"));
                }
            }
            Event::UserEvent(UserEvent::CheckUpdate) => check_update(&pet_view, false),
            Event::UserEvent(UserEvent::TrayClick | UserEvent::Again) => open_chat(&mut chat, target, true),
            Event::UserEvent(UserEvent::Quit) => {
                shutdown(&mode);
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::Menu(id)) => {
                if id == *update_item.id() {
                    match &update_url {
                        Some(url) => system::open_path(url),
                        None => check_update(&pet_view, true),
                    }
                } else if id == *autohide.id() {
                    dock_data.autohide = autohide.is_checked();
                    for d in &mut docks {
                        d.hidden = false;
                        d.seen = Instant::now();
                        show_win(&d.win, &d.view, dock_data.visible, &d.hits);
                        #[cfg(windows)]
                        if dock_data.visible {
                            square_corners(&d.win);
                        }
                    }
                    dock_data.save(&data_dir());
                } else if id == *show_dock.id() {
                    dock_data.visible = show_dock.is_checked();
                    for d in &mut docks {
                        d.hidden = false;
                        show_win(&d.win, &d.view, dock_data.visible, &d.hits);
                        if dock_data.visible {
                            place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                            #[cfg(windows)]
                            square_corners(&d.win);
                        }
                    }
                    #[cfg(windows)]
                    set_taskbar_visible(!dock_data.visible);
                    dock_data.save(&data_dir());
                } else if id == *talk.id() {
                    open_chat(&mut chat, target, true);
                } else if id == *suggest.id() {
                    if let Mode::Home { token } = &mode {
                        let token = token.clone();
                        std::thread::spawn(move || {
                            let _ = http_auth("127.0.0.1", MAIN_PORT, "/v1/mind/suggest", &token);
                        });
                    }
                } else if id == *show_pet.id() {
                    dock_data.pet_visible = show_pet.is_checked();
                    // Desligada, ela fica só na casinha da Dock; ligada, sai quando quiser.
                    if !dock_data.pet_visible && !walker.home {
                        walker.home = true;
                        walker.dragging = false;
                        pet_act(walk::Act::Hidden, &walker, &pet, &pet_view, &docks, false, &pet_hits);
                    }
                    pet_due = Instant::now();
                    dock_data.save(&data_dir());
                } else if id == *start_up.id() {
                    autostart::set(start_up.is_checked());
                    start_up.set_checked(autostart::enabled());
                } else if id == *call.id() {
                    if let Mode::Body { host, port, token, .. } = &mode {
                        let (host, port, token) = (host.clone(), *port, token.clone());
                        std::thread::spawn(move || {
                            let _ = http_auth(&host, port, "/v1/body/call", &token);
                        });
                    }
                } else if id == *search.id() {
                    // Recomeça: procura de novo e decide entre casa e corpo.
                    #[cfg(windows)]
                    set_taskbar_visible(true);
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = Command::new(exe).arg("--reiniciar").spawn();
                    }
                    *flow = ControlFlow::Exit;
                } else if id == *quit.id() {
                    shutdown(&mode);
                    let _ = &tray;
                    let _ = &pet_view;
                    *flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
        set_pace(&docks, dock_data.visible);

        // A Faísca: passeia, anda e volta para casa. Só acorda o laço quando há
        // o que fazer (um quadro a cada 30 ms andando; senão, no próximo passeio).
        let now = Instant::now();
        let active = pet_here && dock_data.pet_visible;
        let (floor, door) = pet_floor(&docks[home_dock], edge_of(&dock_data.look), dock_data.visible);
        // A Dock sumiu de baixo dela (ou apareceu): cai ou sobe já.
        if active && !walker.home && !walker.busy() && (floor.at(walker.x, walker.half) - walker.y).abs() > 0.5 {
            pet_due = now;
        }
        if active && now >= pet_due {
            let dt = now.duration_since(walk_last).as_secs_f64().min(0.1);
            walk_last = now;
            if walker.dragging {
                // Arrastada: espera soltar (no Linux o gerenciador de janelas move depois).
                let done = if cfg!(windows) { !mouse_down() } else { now.duration_since(drag_since) > Duration::from_millis(1500) };
                if done {
                    if let Some((x, y)) = pet_spot(&pet, walker.scale) {
                        if let Some(a) = walker.dropped(x, y, door, &floor, now) {
                            pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                        }
                    }
                }
            } else {
                // Sem casinha (Dock desligada, de lado ou ainda medindo): fica no canto, no chão.
                if walker.home && door.is_none() && now.duration_since(pet_born) > Duration::from_secs(4) {
                    walker.stay_out(floor.right - 140.0 * walker.scale, &floor);
                    put_pet(&pet, &walker);
                    show_win(&pet, &pet_view, true, &pet_hits);
                    rest_view(&pet_view, false);
                    let _ = pet_view.evaluate_script("Oficina.home(false)");
                }
                let was = (walker.x, walker.y);
                let quiet = pet_talking || chat.as_ref().is_some_and(|(w, _)| w.is_visible());
                if let Some(a) = walker.wander(now, door, &floor, pet_restless, pet_sleeping, quiet) {
                    pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                }
                if let Some(a) = walker.step(dt, &floor, now) {
                    pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                }
                if !walker.home && (walker.x, walker.y) != was {
                    put_pet(&pet, &walker);
                }
            }
            // Caindo ou subindo para o chão: mais um quadro.
            let settling = !walker.home && (floor.at(walker.x, walker.half) - walker.y).abs() > 0.5;
            pet_due = if settling { now + Duration::from_millis(30) } else { walker.wake_at(now) };
        } else if !active || now.duration_since(walk_last) > Duration::from_millis(200) {
            walk_last = now;
        }
        if let (true, ControlFlow::WaitUntil(t)) = (active, *flow) {
            *flow = ControlFlow::WaitUntil(t.min(pet_due.max(now)));
        }
    });
}

fn http_auth(host: &str, port: u16, path: &str, token: &str) -> Option<u16> {
    let addr = (host, port).to_socket_addrs().ok()?.next()?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok()?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    out.split_whitespace().nth(1)?.parse().ok()
}

/// A cor da Faísca, para a Dock combinar (só quando a mente mora aqui).
fn settings_tint(token: &str) -> Option<String> {
    let addr = ("127.0.0.1", MAIN_PORT).to_socket_addrs().ok()?.next()?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
    let req = format!("GET /v1/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    let body = out.split_once("\r\n\r\n")?.1;
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v["body_color"].as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barra_no_lugar_mesmo_com_a_janela_de_outro_tamanho() {
        // A página mediu numa janela de 800×150; agora ela tem 1000×600 (um painel abriu).
        let bar = [100.0, 80.0, 600.0, 64.0];
        let page = [0.0, 0.0, 800.0, 150.0];
        let antes = rect_on_screen((1000.0, 850.0, 800.0, 150.0), page, bar, 1.0, Edge::Bottom);
        let depois = rect_on_screen((900.0, 400.0, 1000.0, 600.0), page, bar, 1.0, Edge::Bottom);
        assert_eq!(antes, (1100.0, 930.0, 1700.0, 994.0));
        assert_eq!(antes, depois);
        // Em cima, conta do topo; em 150%, tudo escala junto.
        assert_eq!(rect_on_screen((0.0, 0.0, 1200.0, 900.0), page, bar, 1.5, Edge::Top), (150.0, 120.0, 1050.0, 216.0));
    }

    #[test]
    fn processador_so_vai_com_o_widget_sistema() {
        let sample = system::Sample { cpu: Some(23.4), mem: Some(61.0), ..Default::default() };
        let mut targets = std::collections::HashMap::new();
        let mut d = dock::Dock { look: serde_json::json!({ "widgets": ["relogio", "bandeja"] }), ..Default::default() };
        let live = dock_live(&d, &sample, &mut targets);
        assert!(live["cpu"].is_null() && live["mem"].is_null());
        d.look = serde_json::json!({ "widgets": [["relogio", "sistema"]] });
        assert_eq!(dock_live(&d, &sample, &mut targets)["cpu"], 23.0);
        // Sem lista salva, a página usa a padrão, que tem o Sistema.
        d.look = serde_json::Value::Null;
        assert_eq!(dock_live(&d, &sample, &mut targets)["mem"], 61.0);
    }

    #[test]
    fn rede_so_vai_com_o_widget_rede() {
        let sample = system::Sample { net: Some((1500.4, 220.6)), ..Default::default() };
        let mut targets = std::collections::HashMap::new();
        let mut d = dock::Dock { look: serde_json::json!({ "widgets": ["relogio"] }), ..Default::default() };
        assert!(dock_live(&d, &sample, &mut targets)["net"].is_null());
        d.look = serde_json::json!({ "widgets": ["relogio", ["rede", "agua"]] });
        assert_eq!(dock_live(&d, &sample, &mut targets)["net"], serde_json::json!({"down": 1500.0, "up": 221.0}));
        assert!(!has_widget(&serde_json::Value::Null, "rede"));
    }

    #[test]
    fn atualizacao_so_da_pagina_de_builds() {
        let url = "https://github.com/AlanEdward19/oficina/releases/download/b12/Oficina-Windows.zip";
        assert_eq!(update_link(&format!("12 {url}")), Some((12, url.to_string())));
        assert_eq!(update_link("12 https://exemplo.com/Oficina.zip"), None);
        assert_eq!(update_link("x https://github.com/AlanEdward19/oficina/releases/b1"), None);
        assert_eq!(update_link("3 https://github.com/AlanEdward19/oficina/releases/a\"b"), None);
        assert_eq!(update_link("3 https://github.com/AlanEdward19/oficina/releases.evil.com/x"), None);
    }

    #[test]
    fn favoritos_so_abrem_sites() {
        assert!(!system::open_url("file:///etc/passwd"));
        assert!(!system::open_url("javascript:alert(1)"));
        assert!(!system::open_url("https://exemplo.com/a b"));
        assert!(!system::open_url("calc.exe"));
    }

    #[test]
    fn dock_em_cada_borda() {
        let area = (0.0, 0.0, 1920.0, 1040.0);
        assert_eq!(dock_origin(area, 800.0, 150.0, Edge::Bottom), (560, 890));
        assert_eq!(dock_origin(area, 200.0, 900.0, Edge::Left), (0, 70));
        assert_eq!(dock_origin(area, 200.0, 900.0, Edge::Right), (1720, 70));
        assert_eq!(dock_origin(area, 800.0, 150.0, Edge::Top), (560, 0));
        // Segundo monitor à direita, com a barra de tarefas em cima.
        assert_eq!(dock_origin((1920.0, 40.0, 1280.0, 984.0), 200.0, 600.0, Edge::Right), (3000, 232));
    }

    #[test]
    fn borda_pelo_visual() {
        assert_eq!(edge_of(&serde_json::json!({"position": "esquerda"})), Edge::Left);
        assert_eq!(edge_of(&serde_json::json!({"position": "direita"})), Edge::Right);
        assert_eq!(edge_of(&serde_json::json!({"position": "baixo"})), Edge::Bottom);
        assert_eq!(edge_of(&serde_json::json!({"position": "topo"})), Edge::Top);
        assert_eq!(edge_of(&serde_json::json!({})), Edge::Bottom);
    }
}
