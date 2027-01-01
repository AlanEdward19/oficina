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

mod attention;
mod dock;
mod filedrop;
mod marks;
mod kbdlock;
mod stacks;
mod startup;
mod jump;
mod lang;
use lang::{tr, trf};
mod icons;
mod media;
mod packs;
mod peek;
mod system;
mod tray;
mod walk;
mod start;
#[cfg_attr(not(windows), allow(dead_code))]
mod frente;
mod taskbar;
mod wall;
#[cfg(any(windows, test))]
mod workarea;
#[cfg(windows)]
mod winkey;
#[cfg(windows)]
mod com;
mod audio;
mod captura;
mod central;
mod wifi;
#[cfg(windows)]
mod vigia;
mod linux;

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

    /// O endereço de uma tela, com a lista de idiomas deste computador.
    fn page(&self, file: &str) -> String {
        format!("{}/ui/{file}?l={}", self.base(), lang::query())
    }

    fn label(&self) -> String {
        match self {
            Mode::Home { .. } => tr("Faísca neste computador").into(),
            Mode::Body { home, .. } => trf("Conectado à Faísca de {0}", &[home]),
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

/// Todo WebView da Oficina nasce daqui. No Windows, os argumentos do navegador
/// são os mesmos em todos (o WebView2 recusa argumentos diferentes na mesma
/// pasta) e as páginas, todas do mesmo núcleo, dividem um processo de página só
/// (`--process-per-site`) em vez de um por janela.
fn view_builder(context: &mut wry::WebContext) -> WebViewBuilder<'_> {
    let b = WebViewBuilder::new_with_web_context(context);
    #[cfg(windows)]
    let b = {
        use wry::WebViewBuilderExtWindows;
        // Os três primeiros são os que o wry já põe sozinho.
        b.with_additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --process-per-site")
    };
    b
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
    let mine = own_ips();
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
        // O core não diz mais o nome do computador (só quem está pareando o
        // ouve): a própria Oficina deste computador se reconhece pelo endereço.
        let name = parts.next().filter(|n| !n.is_empty()).unwrap_or("outro computador").to_string();
        if name.eq_ignore_ascii_case(&me) || from.ip().is_loopback() || mine.contains(&from.ip()) {
            continue;
        }
        return Some((from.ip().to_string(), port, name));
    }
    None
}

/// Os endereços deste computador: os que o nome dele resolve e o da rota padrão
/// (um `connect` UDP não manda nada, só escolhe a placa de rede).
fn own_ips() -> std::collections::HashSet<std::net::IpAddr> {
    let mut ips: std::collections::HashSet<_> = (hostname().as_str(), 0).to_socket_addrs().map(|a| a.map(|a| a.ip()).collect()).unwrap_or_default();
    if let Ok(s) = UdpSocket::bind("0.0.0.0:0")
        && s.connect(("192.0.2.1", 9)).is_ok()
        && let Ok(a) = s.local_addr()
    {
        ips.insert(a.ip());
    }
    ips
}

/// Tem alguém ouvindo nesta porta daqui? O Windows leva 2 s para desistir de uma
/// porta fechada; quem está ouvindo responde em menos de 1 ms.
fn port_open(port: u16) -> bool {
    TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(40)).is_ok()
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

/// `oficinad.log`, na pasta da Oficina: onde o core escreve os erros. Passou de
/// 1 MB, começa de novo.
fn core_log() -> Option<fs::File> {
    let path = data_dir().join("oficinad.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        return fs::File::create(path).ok();
    }
    fs::OpenOptions::new().create(true).append(true).open(path).ok()
}

/// O `oficinad` que este app ligou parou sozinho? Devolve o código de saída
/// (-1 sem código). 78 é configuração inválida: reiniciar não resolve.
fn core_died() -> Option<i32> {
    let mut c = CORE.lock().ok()?;
    let status = c.as_mut()?.try_wait().ok()??;
    Some(status.code().unwrap_or(-1))
}

/// Avisa que o core não volta. As páginas vêm dele, então no Windows o aviso é
/// uma caixa do sistema (num fio à parte, para não travar a Dock); fora dele, o balão.
fn core_alert(text: &str, proxy: &tao::event_loop::EventLoopProxy<UserEvent>) {
    #[cfg(windows)]
    {
        let _ = proxy;
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (body, title) = (wide(text), wide(tr("Oficina")));
        std::thread::spawn(move || unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND};
            MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND);
        });
    }
    #[cfg(not(windows))]
    let _ = proxy.send_event(UserEvent::Tell(text.replace("\n\n", " ")));
}

/// Exit code do `oficinad` com `config.json` inválido (`EX_CONFIG`).
const CORE_BAD_CONFIG: i32 = 78;

/// Reiniciar o core que caiu agora? Até 5 vezes em 10 minutos; config
/// inválida nunca (o aviso já diz o que fazer).
fn core_retry(code: i32, recent: usize) -> bool {
    code != CORE_BAD_CONFIG && recent < 5
}

/// Sem outra Oficina na rede: liga o `oficinad` deste computador.
fn start_home() -> Option<Mode> {
    let healthy = || port_open(MAIN_PORT) && http("127.0.0.1", MAIN_PORT, "GET", "/v1/health", None).is_some_and(|(c, _)| c == 200);
    if !healthy() {
        let exe = std::env::current_exe().ok()?.with_file_name(if cfg!(windows) { "oficinad.exe" } else { "oficinad" });
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // sem janela de console
        }
        // O que ele disser ao parar (config inválida, por exemplo) fica num arquivo.
        if let Some(log) = core_log() {
            cmd.stderr(log);
        }
        let child = cmd.spawn().ok()?;
        if let Ok(mut c) = CORE.lock() {
            *c = Some(child);
        }
        let until = Instant::now() + Duration::from_secs(8);
        // Se ele já saiu (config inválida, por exemplo), não adianta esperar.
        while !healthy() && Instant::now() < until && core_died().is_none() {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    let token = fs::read_to_string(data_dir().join("token")).ok()?.trim().to_string();
    Some(Mode::Home { token })
}

/// A Faísca de outro computador, se ele responder.
fn find_away() -> Option<Mode> {
    discover().and_then(|(host, port, name)| join(&host, port, &name))
}

/// Marca que a Faísca deste computador mora em outro: da próxima vez vale a pena
/// esperar a rede responder antes de mostrar a Dock.
fn away_mark() -> PathBuf {
    data_dir().join("corpo")
}

/// A ilha dos agentes: uma pílula no topo da tela com quem trabalha, quem
/// espera aprovação e quem acabou. Só no computador que tem o core; a janela
/// fica escondida até a página pedir um tamanho (ver `core/ui/ilha.html`).
fn make_ilha(target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, mode: &Mode, proxy: &tao::event_loop::EventLoopProxy<UserEvent>) -> Option<(Window, WebView)> {
    let mut b = WindowBuilder::new()
        .with_title(tr("Agentes"))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_focused(false)
        // O WebView2 recusa janela que nasce escondida: nasce fora da tela e
        // se esconde depois de montada.
        .with_position(PhysicalPosition::new(-32000, -32000))
        .with_inner_size(LogicalSize::new(240.0, 54.0));
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowBuilderExtWindows;
        b = b.with_skip_taskbar(true).with_no_redirection_bitmap(true);
    }
    // No GTK ela pode nascer escondida: assim já aparece como painel (ver `linux::float`).
    #[cfg(target_os = "linux")]
    {
        b = b.with_visible(false);
    }
    let win = b.build(target).ok()?;
    #[cfg(windows)]
    square_corners(&win);
    #[cfg(target_os = "linux")]
    linux::float(&win, linux::Role::Ilha);
    let p = proxy.clone();
    let view = view_builder(&mut web_context())
        .with_transparent(true)
        .with_initialization_script(mode.script())
        .with_url(mode.page("ilha.html"))
        .with_ipc_handler(move |req| {
            let _ = p.send_event(UserEvent::Ilha(req.body().clone()));
        })
        .attach(&win)
        .ok()?;
    set_shown(&win, false);
    Some((win, view))
}

/// Ouve o `/v1/events` do core (um fio parado no `read`, sem custo) e avisa
/// quando um agente começa a trabalhar, pede aprovação ou falha pela primeira vez.
fn watch_agents(token: String, proxy: tao::event_loop::EventLoopProxy<UserEvent>) {
    std::thread::spawn(move || {
        loop {
            // Ao conectar: alguém já está ativo?
            if let Some(body) = http_get_auth(MAIN_PORT, "/v1/agents", &token)
                && agents_active(&body)
            {
                let _ = proxy.send_event(UserEvent::Agents);
            }
            if let Ok(mut sock) = TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], MAIN_PORT)), Duration::from_secs(3)) {
                let req = format!("GET /v1/events HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nAccept: text/event-stream\r\n\r\n");
                if sock.write_all(req.as_bytes()).is_ok() {
                    let mut buf = [0u8; 8192];
                    let mut carry = String::new();
                    while let Ok(n) = sock.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        carry.push_str(&String::from_utf8_lossy(&buf[..n]));
                        while let Some(i) = carry.find('\n') {
                            let line: String = carry.drain(..=i).collect();
                            if line.contains("\"kind\":\"agent\"") && agents_active(&line) {
                                let _ = proxy.send_event(UserEvent::Agents);
                            }
                        }
                        // Um bloco sem fim de linha não cresce sem limite.
                        if carry.len() > 1 << 20 {
                            carry.clear();
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

/// O texto (a lista ou um evento) tem agente que pede a ilha?
fn agents_active(json: &str) -> bool {
    json.contains("\"estado\":\"trabalhando\"")
        || json.contains("\"estado\":\"aguardando_aprovacao\"")
        || (json.contains("\"estado\":\"falhou\"") && json.contains("\"avisar\":true"))
}

fn http_get_auth(port: u16, path: &str, token: &str) -> Option<String> {
    let mut s = TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(3)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n").as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    Some(out)
}

/// Avisa a ilha de que entrou (ou saiu) de tela cheia.
fn ilha_focus_js(full: bool) -> String {
    format!("window.Ilha && Ilha.focus && Ilha.focus({full})")
}

/// A ilha pede de novo o lugar dela (mudou o monitor ou a beira da Dock).
fn ilha_again(ilha: &Option<(Window, WebView)>) {
    if let Some((_, view)) = ilha {
        let _ = view.evaluate_script("window.Ilha && Ilha.again()");
    }
}

/// Em casa ou na rede? Esperar a rede leva 2 s, então só espera quem já morou em
/// outra ou pediu para procurar. Os outros abrem em casa na hora, e a busca segue
/// por trás (o `true` que volta; ver `UserEvent::Found`).
fn find_faisca(search: bool) -> Option<(Mode, bool)> {
    if !search && !away_mark().exists() {
        return start_home().map(|m| (m, true));
    }
    match find_away() {
        Some(m) => {
            let _ = fs::create_dir_all(data_dir());
            let _ = fs::write(away_mark(), "");
            Some((m, false))
        }
        None => {
            let _ = fs::remove_file(away_mark());
            start_home().map(|m| (m, false))
        }
    }
}

/// "Sair da Oficina": a barra de tarefas volta e, em casa, o `oficinad` desliga
/// guardando tudo (o pedido `/v1/quit`); se não responder, é encerrado.
fn shutdown(mode: &Mode) {
    #[cfg(windows)]
    {
        instance::leaving();
        give_back_taskbar();
    }
    if let Mode::Home { token } = mode {
        let _ = http_auth("127.0.0.1", MAIN_PORT, "/v1/quit", token);
        let until = Instant::now() + Duration::from_secs(3);
        while port_open(MAIN_PORT) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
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
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, INFINITE, ResetEvent, SetEvent, WaitForSingleObject};

    /// Aceso enquanto uma Oficina está saindo (evento manual).
    const LEAVING: &str = r"Local\OficinaFaiscaSaindo";
    /// Quanto quem abre espera pela Oficina que está saindo.
    const LEAVING_WAIT_MS: u32 = 30_000;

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
            // A outra está saindo (alguém clicou em Sair e abriu de novo logo em
            // seguida): espera ela terminar e fica no lugar, em vez de desistir.
            let l = CreateEventW(std::ptr::null(), 1, 0, wide(LEAVING).as_ptr());
            if !l.is_null() && WaitForSingleObject(l, 0) == WAIT_OBJECT_0 {
                // Com o PC ocupado, sair pode levar mais que alguns segundos
                // (o core tem até 3 s para guardar tudo). Esperar é melhor que sumir.
                let r = WaitForSingleObject(m, LEAVING_WAIT_MS);
                ResetEvent(l);
                CloseHandle(l);
                if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                    return true;
                }
            } else if !l.is_null() {
                CloseHandle(l);
            }
            let e = CreateEventW(std::ptr::null(), 0, 0, wide(r"Local\OficinaFaiscaAbrir").as_ptr());
            if !e.is_null() {
                SetEvent(e);
            }
            false
        }
    }

    /// Esta Oficina começou a sair: quem abrir agora espera por ela.
    pub fn leaving() {
        // SAFETY: nome terminado em zero; o handle fica aberto até o processo acabar.
        unsafe {
            let e = CreateEventW(std::ptr::null(), 1, 0, wide(LEAVING).as_ptr());
            if !e.is_null() {
                SetEvent(e);
            }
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
    /// Mensagem da ilha dos agentes (topo da tela).
    Ilha(String),
    /// Um agente começou a trabalhar ou pede atenção: a ilha precisa existir.
    Agents,
    /// Mensagem da Dock de um monitor (índice em `docks`).
    Dock(usize, String),
    /// Ícone pronto: caminho do app e PNG em base64.
    /// Ícones de apps: caminho e PNG em base64.
    DockIcons(Vec<(String, String)>),
    /// Apareceu outra Faísca na rede com este app já em casa.
    Found,
    /// Lista de apps instalados, em JSON, para o "+" da Dock de um monitor.
    DockApps(usize, String),
    /// Arquivos recentes de Downloads, em JSON, para a pilha da Dock de um monitor.
    DockStack(usize, String),
    /// PRs do GitHub, em JSON, para o widget de todas as Docks.
    DockGithub(String),
    /// A agenda baixada (ou o motivo de não ter vindo), para todas as Docks.
    DockAgenda(String),
    /// Amostra nova do papel de parede (a chamada pronta), para o vidro da Dock de um monitor.
    DockWall(usize, String),
    /// Apps, recentes e nome da pessoa, em JSON, para o menu Iniciar da Dock de um monitor.
    DockStart(usize, String),
    /// Resposta de um painel da central (Wi-Fi, Bluetooth…): nome e dados, para uma Dock.
    DockPainel(usize, String, String),
    /// Tocaram na tecla Windows, sozinha.
    #[cfg(windows)]
    WinKey,
    /// O atalho "Perguntar sobre esta janela": o Iniciar abre já na pergunta.
    #[cfg(windows)]
    AskKey,
    /// Ctrl+Alt+D: o foco do teclado vai para a Dock (setas, Enter, Esc).
    FocusKey,
    /// Texto selecionado ou copiado (JSON), para a pergunta do Iniciar da Dock de um monitor.
    #[cfg(windows)]
    DockSel(usize, String),
    /// Um recado (lembrete, fim do foco): a Faísca fala ou, sem ela à vista, a Dock mostra.
    Tell(String),
    /// A barra de tarefas ou o papel de parede mudaram nas Configurações do Windows.
    Settings,
    /// Ícones de um pacote, em JSON, para todas as Docks.
    DockPack(String),
    /// O que está tocando (JSON já conferido), para o widget de mídia.
    Media(String),
    /// Ícones da bandeja do Windows (JSON), para o widget Bandeja.
    Tray(String),
    /// Sobreposição de captura, menu de um app da bandeja ou janela da frente mudaram.
    #[cfg(windows)]
    Vigia(vigia::Sinal),
    /// Medida nova do sistema: janelas abertas, processador, bateria…
    Live(Box<system::Sample>),
    /// Um app pediu atenção (ou deixou de pedir): a Dock refaz as marcas.
    Attention,
    /// Arquivos soltos na Dock de um monitor: para onde e quais.
    DockDrop(usize, filedrop::Target, Vec<String>),
    /// Uma chamada pronta para a página da Dock de um monitor (pilha de pasta, teclado destravado).
    DockJs(usize, String),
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
        // Sem a animação de abrir e fechar do Windows: ela desenhava a janela
        // transparente inteira, com sombra, depois de a Faísca entrar em casa.
        const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
        let still = 1i32;
        let _ = DwmSetWindowAttribute(hwnd as _, DWMWA_TRANSITIONS_FORCEDISABLED, &still as *const _ as _, std::mem::size_of::<i32>() as u32);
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
    // No Linux, sem os painéis do ambiente (`_NET_WORKAREA`).
    #[cfg(target_os = "linux")]
    return linux::monitor_area((origin.x, origin.y), (size.width, size.height), m.scale_factor());
    #[cfg(not(target_os = "linux"))]
    {
        let panel = if cfg!(windows) { 0.0 } else { 48.0 * m.scale_factor() };
        (origin.x as f64, origin.y as f64, size.width as f64, size.height as f64 - panel)
    }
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

/// A barra do Windows volta, e com ela a faixa que as janelas deixam livre.
#[cfg(windows)]
fn give_back_taskbar() {
    set_taskbar_visible(true);
    workarea::release();
}

/// As janelas maximizadas usam o espaço da barra do Windows, que está escondida (ver
/// `workarea`). Barato de repetir: só faz algo quando o espaço não é o que deveria.
#[cfg(windows)]
fn fit_windows(docks: &[DockWin], data: &dock::Dock) {
    let edge = edge_of(&data.look);
    // Antes de a primeira Dock aparecer, a barra do Windows ainda está lá.
    if !data.visible || !docks.iter().any(|d| d.shown) {
        return;
    }
    let want: Vec<_> = docks
        .iter()
        .map(|d| {
            let (x, y, w, h) = d.area;
            let screen = [x, y, x + w, y + h].map(|n| n.round() as i32);
            let fixed = !data.autohide && !d.off;
            let bar = d.geo.filter(|_| fixed).and_then(|g| on_screen(d, g.0, edge));
            (screen, workarea::free(screen, bar.map(|b| [b.0, b.1, b.2, b.3].map(|n| n.round() as i32)), edge))
        })
        .collect();
    workarea::fit(&want);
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
    #[cfg(target_os = "linux")]
    linux::fit(win, LogicalSize::new(width, height));
    #[cfg(not(any(windows, target_os = "linux")))]
    win.set_inner_size(LogicalSize::new(width, height));
    #[cfg(not(windows))]
    win.set_outer_position(PhysicalPosition::new(px, py));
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

/// Tira a janela do topo, sem mexer no foco: fica atrás das que ficam sempre à vista.
#[cfg_attr(not(windows), allow(dead_code))]
fn lower(win: &Window) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};
        // SAFETY: a janela é nossa; nem lugar, nem tamanho, nem foco mudam.
        unsafe { SetWindowPos(hwnd_of(win) as _, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) };
    }
    #[cfg(not(windows))]
    let _ = win;
}

/// Um retângulo da página (CSS px) dentro da janela, na tela (pixels físicos).
fn page_rect(win: &Window, r: [f64; 4]) -> Option<captura::Rect> {
    let (at, s) = (win.inner_position().ok()?, win.scale_factor());
    let (x0, y0) = (at.x as f64 + r[0] * s, at.y as f64 + r[1] * s);
    Some((x0.round() as i32, y0.round() as i32, (x0 + r[2] * s).round() as i32, (y0 + r[3] * s).round() as i32))
}

/// O monitor da Dock (pixels físicos).
#[cfg_attr(not(windows), allow(dead_code))]
fn monitor_rect(d: &DockWin) -> captura::Rect {
    let (o, s) = (d.monitor.position(), d.monitor.size());
    (o.x, o.y, o.x + s.width as i32, o.y + s.height as i32)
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

/// Alguma janela aberta (não minimizada) no monitor da Dock encosta na barra.
fn window_over(wins: &[system::Win], monitor: isize, bar: (f64, f64, f64, f64)) -> bool {
    wins.iter().any(|w| w.monitor == monitor && overlaps(w.rect, bar))
}

fn overlaps(r: [i32; 4], bar: (f64, f64, f64, f64)) -> bool {
    let (x0, y0, x1, y1) = (r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64);
    r != [0; 4] && x0 < bar.2 && x1 > bar.0 && y0 < bar.3 && y1 > bar.1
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
/// "Ocultar em" (Ajustes › Windows): todos os monitores, só o principal ou só os outros.
fn hides_on(mode: &str, main: bool) -> bool {
    match mode {
        "principal" => main,
        "outros" => !main,
        _ => true,
    }
}

fn dock_state(d: &dock::Dock) -> String {
    let apps = d.current().map(|e| e.apps.clone()).unwrap_or_default();
    serde_json::json!({
        "envs": d.envs.iter().map(|e| serde_json::json!({"name": e.name, "color": e.color, "theme": e.theme, "widgets": e.widgets})).collect::<Vec<_>>(),
        "active": d.active,
        "apps": apps,
        "look": d.look,
        "mascot": d.mascot().name(),
    })
    .to_string()
}

/// O que está aberto, do jeito que a página desenha: o pontinho dos apps
/// fixados (1 aberto, 2 na frente) e os abertos que não estão fixados.
/// `shows` diz quais janelas aparecem nesta Dock.
fn dock_live(d: &dock::Dock, sample: &system::Sample, targets: &mut std::collections::HashMap<String, Option<String>>, shows: &dyn Fn(&system::Win) -> bool) -> serde_json::Value {
    let here: Vec<&system::Win> = sample.wins.iter().filter(|w| shows(w)).collect();
    let pinned = d.current().map(|e| e.apps.clone()).unwrap_or_default();
    let mut run = serde_json::Map::new();
    let mut taken = std::collections::HashSet::new();
    for a in &pinned {
        let t = targets.entry(a.path.clone()).or_insert_with(|| dock::target(&a.path)).clone();
        let Some(t) = t else { continue };
        let wins: Vec<_> = here.iter().filter(|w| start::same(&t, &w.exe)).collect();
        if !wins.is_empty() {
            run.insert(a.path.to_lowercase(), serde_json::json!(if wins.iter().any(|w| w.front) { 2 } else { 1 }));
            taken.extend(wins.iter().map(|w| w.exe.clone()));
        }
    }
    let mut open: Vec<serde_json::Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for w in &here {
        if taken.contains(&w.exe) || !seen.insert(w.exe.clone()) {
            continue;
        }
        let front = here.iter().any(|x| x.exe == w.exe && x.front);
        let name = sample.names.get(&w.exe).cloned().unwrap_or_else(|| system::app_name(&w.path));
        open.push(serde_json::json!({"name": name, "path": w.path, "front": front}));
    }
    // Processador e memória mudam a cada medida: só vão à página com o widget
    // Sistema na Dock, para a página não acordar à toa a cada segundo e meio.
    // O mascote também anda conforme essas medidas.
    // Os widgets do ambiente em uso contam junto com os da Dock.
    let wl = d.widgets_look();
    let sys = d.look.get("widgets").and_then(|w| w.as_array()).is_none() || has_widget(&wl, "sistema") || d.look.get("pet").is_some_and(|p| p.is_object());
    let net = sample.net.filter(|_| has_widget(&wl, "rede")).map(|(down, up)| serde_json::json!({"down": down.round(), "up": up.round()}));
    let kbd = sample.kbd.clone().filter(|_| has_widget(&wl, "layout"));
    serde_json::json!({
        "run": run, "open": open,
        "cpu": sample.cpu.filter(|_| sys).map(|c| c.round()), "mem": sample.mem.filter(|_| sys).map(|m| m.round()), "net": net,
        "battery": sample.battery, "trash": sample.trash, "downloads": sample.downloads, "kbd": kbd,
    })
}

/// O app está fixado no ambiente de agora (pelo caminho ou pelo programa).
fn pinned_here(d: &dock::Dock, path: &str, targets: &mut std::collections::HashMap<String, Option<String>>) -> bool {
    let exe = path.to_lowercase();
    d.current().is_some_and(|e| {
        e.apps.iter().any(|a| a.path.eq_ignore_ascii_case(path) || targets.entry(a.path.clone()).or_insert_with(|| dock::target(&a.path)).as_deref().is_some_and(|t| start::same(t, &exe)))
    })
}

/// Guarda quem fechou na lista de recentes. Verdadeiro se a lista mudou.
fn note_recents(d: &mut dock::Dock, sample: &system::Sample, targets: &mut std::collections::HashMap<String, Option<String>>, was: &mut Vec<marks::Recent>) -> bool {
    let mut now: Vec<marks::Recent> = Vec::new();
    for w in &sample.wins {
        if !now.iter().any(|r| r.path.eq_ignore_ascii_case(&w.path)) {
            let name = sample.names.get(&w.exe).cloned().unwrap_or_else(|| system::app_name(&w.path));
            now.push(marks::Recent { name, path: w.path.clone() });
        }
    }
    let before = d.recent.clone();
    let gone: Vec<marks::Recent> = marks::closed(was, &now).into_iter().cloned().collect();
    for g in gone {
        let pinned = pinned_here(d, &g.path, targets);
        marks::push_recent(&mut d.recent, g, &|_| pinned);
    }
    *was = now;
    d.recent != before
}

/// Marcas da Dock por cima do que está aberto: quem pede atenção (`att`), quem
/// está com tudo minimizado (`min`), a contagem do título (`count`, só se a
/// pessoa ligou), os recentes e, com "Minimizar para a Dock", as janelas minimizadas.
fn dock_marks(live: &mut serde_json::Value, d: &dock::Dock, sample: &system::Sample, targets: &mut std::collections::HashMap<String, Option<String>>, att: &attention::Marks, shows: &dyn Fn(&system::Win) -> bool) {
    let look = &d.look;
    let counts_on = look.get("counts").and_then(|v| v.as_bool()) == Some(true);
    let mut keys: Vec<String> = live["run"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    keys.extend(live["open"].as_array().into_iter().flatten().filter_map(|o| o["path"].as_str().map(|p| p.to_lowercase())));
    let pinned = d.current().map(|e| e.apps.clone()).unwrap_or_default();
    let (mut attn, mut min, mut count) = (Vec::new(), Vec::new(), serde_json::Map::new());
    for key in keys {
        // Fixado: o caminho do atalho; aberto: o próprio executável.
        let path = pinned.iter().find(|a| a.path.to_lowercase() == key).map(|a| a.path.clone()).unwrap_or_else(|| key.clone());
        let wins: Vec<&system::Win> = app_windows(&path, sample, targets).into_iter().filter(|w| shows(w)).collect();
        if wins.iter().any(|w| att.has(w.hwnd)) {
            attn.push(key.clone());
        }
        if marks::all_minimized(&wins.iter().map(|w| system::minimized(w.hwnd)).collect::<Vec<_>>()) {
            min.push(key.clone());
        }
        if counts_on && let Some(n) = marks::sum_counts(wins.iter().map(|w| marks::window_count(w.hwnd))) {
            count.insert(key, serde_json::json!(n));
        }
    }
    live["att"] = serde_json::json!(attn);
    live["min"] = serde_json::json!(min);
    live["count"] = serde_json::Value::Object(count);
    let recents_on = look.get("recents").and_then(|v| v.as_bool()) != Some(false);
    let open_now = |p: &str| sample.wins.iter().any(|w| w.path.eq_ignore_ascii_case(p));
    let shown: Vec<marks::Recent> = if recents_on {
        let mut pin = |p: &str| pinned_here(d, p, targets);
        let list: Vec<marks::Recent> = d.recent.iter().filter(|r| !pin(&r.path)).cloned().collect();
        marks::shown(&list, &open_now, &|_| false).into_iter().cloned().collect()
    } else {
        Vec::new()
    };
    live["recent"] = serde_json::json!(shown);
    let mins: Vec<serde_json::Value> = if look.get("minimize").and_then(|v| v.as_str()) == Some("dock") {
        sample
            .wins
            .iter()
            .filter(|w| shows(w) && system::minimized(w.hwnd))
            .map(|w| serde_json::json!({ "h": w.hwnd, "path": w.path, "name": sample.names.get(&w.exe).cloned().unwrap_or_else(|| system::app_name(&w.path)) }))
            .collect()
    } else {
        Vec::new()
    };
    live["mins"] = serde_json::json!(mins);
}

/// Arquivos soltos na Dock. Devolve se os apps fixados mudaram e o que a
/// página precisa saber (pastas que viram pilha, arquivos da Prateleira).
fn dropped(to: filedrop::Target, files: Vec<String>, d: &mut dock::Dock, sample: &system::Sample, targets: &mut std::collections::HashMap<String, Option<String>>) -> (bool, Option<String>) {
    let files: Vec<String> = files.into_iter().filter(|f| std::path::Path::new(f).exists()).collect();
    if files.is_empty() {
        return (false, None);
    }
    match to {
        filedrop::Target::App { path } => {
            // Só um app que está mesmo na Dock (fixado, aberto ou recente).
            let known = pinned_here(d, &path, targets) || sample.wins.iter().any(|w| w.path.eq_ignore_ascii_case(&path)) || d.recent.iter().any(|r| r.path.eq_ignore_ascii_case(&path));
            if known && filedrop::opens_files(&path) {
                let args = filedrop::args(&files);
                if !args.is_empty() {
                    system::launch_with(&path, &args);
                }
            }
            (false, None)
        }
        filedrop::Target::Lixeira => {
            filedrop::to_trash(files);
            (false, None)
        }
        filedrop::Target::Pilha { path } => {
            if stacks::of_look(&d.look).iter().any(|s| s.as_path() == std::path::Path::new(&path)) && std::path::Path::new(&path).is_dir() {
                filedrop::to_folder(files.into_iter().filter(|f| !std::path::Path::new(&path).starts_with(f)).collect(), path);
            }
            (false, None)
        }
        filedrop::Target::Prateleira => (false, Some(format!("Dock.shelf({})", serde_json::json!(files.iter().take(30).collect::<Vec<_>>())))),
        filedrop::Target::Barra { at } => {
            // Pasta solta na barra vira pilha (a página guarda).
            let dirs: Vec<&String> = files.iter().filter(|f| std::path::Path::new(f).is_dir()).take(4).collect();
            let js = (!dirs.is_empty()).then(|| format!("Dock.addPiles({})", serde_json::json!(dirs)));
            let mut changed = false;
            for (k, f) in files.iter().filter(|f| filedrop::pinnable(f)).take(8).enumerate() {
                if pinned_here(d, f, targets) {
                    continue;
                }
                let name = std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                d.add(dock::App { name, path: f.clone() });
                if let Some(last) = d.current().and_then(|e| e.apps.len().checked_sub(1)) {
                    d.move_app(last, at + k);
                }
                changed = true;
            }
            (changed, js)
        }
    }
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
    sample.wins.iter().filter(|w| start::same(&t, &w.exe)).collect()
}

/// Das janelas de um app, as que esta Dock mostra; se ele só está aberto em
/// outro monitor, todas: clicar no ícone fixado leva até lá em vez de abrir outro.
fn windows_here<'a>(all: Vec<&'a system::Win>, place: taskbar::Place, docks: &[DockWin], i: usize) -> Vec<&'a system::Win> {
    let Some(d) = docks.get(i) else { return all };
    let n = docks.iter().filter(|d| !d.off).count();
    let here: Vec<_> = all.iter().copied().filter(|w| taskbar::shows(place, n, d.main, w.monitor == d.id)).collect();
    if here.is_empty() { all } else { here }
}

/// O número do monitor no sistema, para saber onde está cada janela.
fn monitor_id(m: &tao::monitor::MonitorHandle) -> isize {
    #[cfg(windows)]
    {
        use tao::platform::windows::MonitorHandleExtWindows;
        m.hmonitor()
    }
    #[cfg(not(windows))]
    {
        let p = m.position();
        ((p.x as isize) << 16) ^ p.y as isize
    }
}

/// A janela da Dock de um monitor. Nasce escondida e aparece quando a página
/// medir a barra, já no lugar certo.
fn make_dock(target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, i: usize, monitor: tao::monitor::MonitorHandle, main: bool, mode: &Mode, proxy: &tao::event_loop::EventLoopProxy<UserEvent>) -> DockWin {
    let area = monitor_area(&monitor);
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut dock_builder = WindowBuilder::new()
        .with_title(tr("Dock da Faísca"))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(600.0, 150.0))
        .with_visible(false);
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowBuilderExtWindows;
        dock_builder = dock_builder.with_skip_taskbar(true).with_no_redirection_bitmap(true);
    }
    let win = dock_builder.build(target).expect("janela da Dock");
    #[cfg(target_os = "linux")]
    linux::float(&win, linux::Role::Bar);
    let scale = monitor.scale_factor();
    let (pw, ph) = (600.0 * scale, 150.0 * scale);
    win.set_outer_position(PhysicalPosition::new((area.0 + (area.2 - pw) / 2.0).round() as i32, (area.1 + area.3 - ph).round() as i32));
    #[cfg(windows)]
    square_corners(&win);
    let p = proxy.clone();
    let view: WebView = view_builder(&mut web_context())
        .with_transparent(true)
        .with_initialization_script(mode.script())
        .with_url(mode.page("dock.html"))
        .with_ipc_handler(move |req| {
            let _ = p.send_event(UserEvent::Dock(i, req.body().clone()));
        })
        .attach(&win)
        .expect("Dock");
    #[cfg(windows)]
    {
        let p = proxy.clone();
        filedrop::listen(&view, move |to, paths| {
            let _ = p.send_event(UserEvent::DockDrop(i, to, paths));
        });
    }
    let id = monitor_id(&monitor);
    DockWin { win, view, monitor, size: (600.0, 150.0), shown: false, hidden: false, leaving: None, seen: Instant::now(), area, popped: false, geo: None, bar: None, hits: Vec::new(), id, main, off: false, covered: false, live: String::new(), wall: String::new(), stamp: Default::default() }
}

/// Uma Dock por monitor. A do principal vem marcada: é nela que a Faísca mora.
fn make_docks(target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, mode: &Mode, proxy: &tao::event_loop::EventLoopProxy<UserEvent>) -> Vec<DockWin> {
    let monitors: Vec<_> = target.available_monitors().collect();
    dock::BIG_ICONS.store(monitors.iter().any(|m| m.scale_factor() > 1.25), std::sync::atomic::Ordering::Relaxed);
    let main = target.primary_monitor().and_then(|p| monitors.iter().position(|m| m.position() == p.position())).unwrap_or(0);
    #[cfg(target_os = "linux")]
    linux::set_monitors(monitors.iter().map(|m| (m.position().x, m.position().y, m.size().width, m.size().height)).collect());
    monitors.into_iter().enumerate().map(|(i, m)| make_dock(target, i, m, i == main, mode, proxy)).collect()
}

/// Fora do laço de eventos, confere o papel de parede de cada monitor e manda
/// a amostra de quem mudou.
fn refresh_walls(docks: &[DockWin], proxy: &tao::event_loop::EventLoopProxy<UserEvent>) {
    let areas: Vec<wall::Area> = docks.iter().map(|d| d.area).collect();
    let known: Vec<_> = docks.iter().map(|d| (d.stamp.clone(), d.monitor.scale_factor())).collect();
    let p = proxy.clone();
    std::thread::spawn(move || {
        // Ao trocar a foto o Windows grava o arquivo em partes: se a leitura
        // falhar, tenta mais um pouco.
        for wait in [0, 500, 1500] {
            std::thread::sleep(Duration::from_millis(wait));
            let mut failed = false;
            for ((i, now), (slot, scale)) in wall::stamps(&areas).into_iter().enumerate().zip(&known) {
                let Ok(mut last) = slot.lock() else { continue };
                if last.as_ref() == Some(&now) {
                    continue;
                }
                match wall::script(&now, areas[i], &areas, *scale) {
                    Some(js) => {
                        *last = Some(now);
                        let _ = p.send_event(UserEvent::DockWall(i, js));
                    }
                    None => failed = true,
                }
            }
            if !failed {
                break;
            }
        }
    });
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
    /// Descendo: quando a janela pode sumir de vez.
    leaving: Option<Instant>,
    seen: Instant,
    area: (f64, f64, f64, f64),
    /// Um painel da Dock está aberto (ajustes, menu…): não some sozinha.
    popped: bool,
    /// A barra e a casinha da Faísca, medidas pela página (CSS px, na janela).
    geo: Option<([f64; 4], [f64; 4], [f64; 4])>,
    /// Onde a barra fica quando aparece (pixels físicos), para saber se uma janela encosta nela escondida.
    bar: Option<(f64, f64, f64, f64)>,
    /// Onde a janela recebe o mouse (vazio: ela toda).
    hits: Vec<[f64; 4]>,
    /// O número do monitor no sistema, o mesmo que cada janela aberta traz.
    id: isize,
    /// É a do monitor principal.
    main: bool,
    /// Escondida porque a barra foi pedida só no monitor principal.
    off: bool,
    /// Uma sobreposição de captura de outro app cobre o monitor dela: não sobe,
    /// não aparece pela borda e sai do topo até ela fechar.
    covered: bool,
    /// O último estado mandado à página, para não repetir.
    live: String,
    /// A última amostra do papel de parede (a chamada pronta) e de que foto ela veio.
    wall: String,
    stamp: std::sync::Arc<std::sync::Mutex<Option<wall::Stamp>>>,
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

/// Mostra ou esconde sem passar pelo tao: a cada troca ele devolve a barra de
/// título que `square_corners` tirou, e com ela a moldura, a sombra e a
/// animação do Windows. Aparecer também não rouba o foco de quem digita.
fn set_shown(win: &Window, on: bool) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNA, ShowWindow};
        // SAFETY: a janela é nossa e está viva.
        unsafe { ShowWindow(hwnd_of(win) as _, if on { SW_SHOWNA } else { SW_HIDE }) };
    }
    #[cfg(not(windows))]
    win.set_visible(on);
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
            set_shown(win, true);
            let _ = view.evaluate_script("window.hitsAgain && hitsAgain()");
        } else {
            set_hit(win, hits);
        }
    } else {
        // Primeiro some, depois perde o recorte: ao contrário, a janela inteira
        // (transparente) aparecia por um instante.
        set_shown(win, false);
        set_hit(win, &[]);
        // Escondida, a página também para: sem quadros nem relógios à toa.
        let _ = view.set_visible(false);
    }
}

/// Quanto a página leva para descer a barra (`Dock.leave`), com uma folga.
const LEAVE: Duration = Duration::from_millis(460);

/// A Dock sobe ao aparecer e desce antes de sumir; quem desenha é a página. No
/// meio da descida ela pode voltar, e sobe de onde estava.
fn set_dock(d: &mut DockWin, on: bool) {
    let there = d.win.is_visible();
    if on {
        let back = d.leaving.take().is_some();
        show_win(&d.win, &d.view, true, &d.hits);
        rest_view(&d.view, false);
        #[cfg(windows)]
        square_corners(&d.win);
        if !there || back {
            let _ = d.view.evaluate_script("Dock.appear()");
        }
    } else if !there {
        show_win(&d.win, &d.view, false, &d.hits);
    } else if d.leaving.is_none() {
        d.leaving = Some(Instant::now() + LEAVE);
        let _ = d.view.evaluate_script("Dock.leave()");
    }
}

/// A Faísca fica na frente da Dock. As duas ficam sempre à vista, e a última que a
/// pessoa tocou passava por cima: ao puxá-la da casinha, era a Dock.
fn keep_front(pet: &Window, dock: &Window) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GW_HWNDPREV, GetWindow};
        let (pet_h, mut h) = (hwnd_of(pet), hwnd_of(dock));
        // Sobe pelas janelas na frente da Dock (poucas); se a Faísca não está lá, vai.
        for _ in 0..200 {
            // SAFETY: só leitura; uma janela que fechou no meio devolve nulo.
            h = unsafe { GetWindow(h as _, GW_HWNDPREV) } as isize;
            if h == pet_h {
                return;
            }
            if h == 0 {
                break;
            }
        }
        raise(pet);
    }
    #[cfg(not(windows))]
    let _ = (pet, dock);
}

/// O chão da Faísca e a porta da casinha, pela Dock onde ela mora (física).
/// Sem Dock embaixo, não há casa: ela fica no chão da tela.
fn pet_floor(d: &DockWin, edge: Edge, dock_on: bool) -> (walk::Floor, Option<f64>) {
    let (ax, ay, aw, ah) = d.area;
    let mut floor = walk::Floor { bar: None, ground: ay + ah, left: ax, right: ax + aw };
    // A Faísca afunda 3 pt no chão (`put_pet`): no Windows e no Mac isso cai em
    // cima da barra do sistema; no Linux, sem painel embaixo, o chão é a borda
    // da tela e o pé dela sumia.
    #[cfg(target_os = "linux")]
    {
        floor.ground -= 3.0 * d.monitor.scale_factor();
    }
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

/// Puxada da casinha, ela fica presa ao mouse pelo meio do corpo: a distância
/// do mouse até o pé, em pontos.
const PET_GRIP: f64 = 44.0;

/// Abre um app que a Faísca sugeriu, do jeito que ela o conheceu: o caminho do
/// programa que esteve em uso. Nada além de um executável que existe.
fn open_learned(path: &str) {
    let p = std::path::Path::new(path);
    if p.is_absolute() && p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        system::open_path(path);
    }
}

/// O botão esquerdo ainda está apertado (arrastando a Faísca)?
fn mouse_down() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
            WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON},
        };
        // SAFETY: só lê o estado do botão. Ele é o físico: com os botões trocados
        // nas Configurações, o principal é o direito.
        unsafe {
            let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
            GetAsyncKeyState(key as i32) as u16 & 0x8000 != 0
        }
    }
    #[cfg(not(windows))]
    false
}

/// Ícones de verdade, em segundo plano para a Dock abrir na hora. Os guardados em
/// disco vão todos juntos; os novos, conforme o Shell entrega, quatro por vez.
fn load_icons(apps: Vec<dock::App>, proxy: tao::event_loop::EventLoopProxy<UserEvent>) {
    if apps.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let mut ready = Vec::new();
        let mut left: Vec<String> = Vec::new();
        for a in apps {
            match icons::cached(&a.path) {
                Some(png) => ready.push((a.path, dock::base64(&png))),
                None => left.push(a.path),
            }
        }
        if !ready.is_empty() {
            let _ = proxy.send_event(UserEvent::DockIcons(ready));
        }
        // Logo depois de entrar no Windows (ou com vários pedidos juntos) o Shell
        // às vezes não devolve o ícone: tenta de novo antes de ficar com a letra.
        for wait in [0, 400, 1500, 5000] {
            if left.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(wait));
            let queue = std::sync::Mutex::new(left.into_iter());
            let failed = std::sync::Mutex::new(Vec::new());
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        dock::com_init();
                        loop {
                            let Some(path) = queue.lock().ok().and_then(|mut q| q.next()) else { break };
                            match icons::fetch(&path) {
                                Some(png) => {
                                    let _ = proxy.send_event(UserEvent::DockIcons(vec![(path, dock::base64(&png))]));
                                }
                                None => {
                                    if let Ok(mut f) = failed.lock() {
                                        f.push(path);
                                    }
                                }
                            }
                        }
                    });
                }
            });
            left = failed.into_inner().unwrap_or_default();
        }
    });
}

/// O que o menu Iniciar da Faísca mostra.
fn start_list(recent: bool) -> String {
    let recent = if recent { start::recent(6) } else { Vec::new() };
    serde_json::json!({"apps": start::apps(), "recent": recent, "user": start::user()}).to_string()
}

fn main() {
    // No Linux, o WebKitGTK no modo de composição redesenha a janela inteira a cada
    // quadro (sem placa de vídeo, em OpenGL emulado na CPU): o mascote andando ia de
    // 2% a 20% de um núcleo. Pintando só o que mudou, a Dock fica leve. OFICINA_GPU=1
    // volta ao modo de composição.
    #[cfg(target_os = "linux")]
    linux::early_env();
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() && std::env::var_os("OFICINA_GPU").is_none() {
        // Antes de qualquer thread: ninguém mais lê o ambiente ainda.
        unsafe { std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1") };
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == icons::WARM) {
        return icons::warm(args.get(1).is_some_and(|a| a == "grandes"));
    }
    let restarting = args.iter().any(|a| a == "--reiniciar");
    #[cfg(windows)]
    {
        if !instance::claim(if restarting { 10_000 } else { 0 }) {
            return;
        }
        // Se o app cair, a barra de tarefas não pode ficar escondida.
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            give_back_taskbar();
            default(info);
        }));
    }
    let Some((mode, search_on)) = find_faisca(restarting) else {
        eprintln!("Não achei a Faísca na rede nem consegui ligar o oficinad.");
        return;
    };
    // O idioma escolhido nos Ajustes da Faísca (vazio: o do sistema), antes de
    // criar qualquer janela ou menu.
    lang::set(&settings_language(&mode));
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    if search_on {
        let p = proxy.clone();
        std::thread::spawn(move || {
            if find_away().is_some() && fs::write(away_mark(), "").is_ok() {
                let _ = p.send_event(UserEvent::Found);
            }
        });
    }
    #[cfg(windows)]
    {
        let p = proxy.clone();
        instance::on_second(move || {
            let _ = p.send_event(UserEvent::Again);
        });
        let p = proxy.clone();
        instance::on_quit(move || {
            // Já avisa quem abrir agora, antes de o laço principal chegar no pedido.
            instance::leaving();
            let _ = p.send_event(UserEvent::Quit);
        });
    }

    let mut pet_builder = WindowBuilder::new()
        .with_title(tr("Faísca"))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        // Larga para o balão caber inteiro na tela mesmo com ela na beira; o clique só
        // pega nela e no balão (ver `Pet.hits`).
        .with_inner_size(LogicalSize::new(560.0, 300.0));
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowBuilderExtWindows;
        // DWM blur-behind (padrão do tao p/ janela transparente) não combina com a
        // composição do WebView2: fica opaca. Com WS_EX_NOREDIRECTIONBITMAP funciona.
        pet_builder = pet_builder.with_skip_taskbar(true).with_no_redirection_bitmap(true);
    }
    // No GTK ela nasce escondida: fora da tela, o gerenciador de janelas a traria para o meio.
    #[cfg(target_os = "linux")]
    {
        pet_builder = pet_builder.with_visible(false);
    }
    let pet = pet_builder.build(&event_loop).expect("janela do pet");
    #[cfg(target_os = "linux")]
    linux::float(&pet, linux::Role::Bar);
    #[cfg(windows)]
    square_corners(&pet);
    // Fora da tela até ser escondida: quem escolhe onde ela aparece é o passeio.
    pet.set_outer_position(PhysicalPosition::new(-32000, -32000));

    // A conversa só existe enquanto é usada: nasce ao abrir e, em casa, some
    // um minuto depois de fechada (o histórico volta do núcleo ao abrir de novo).
    let mut chat: Option<(Window, WebView)> = None;
    let mut chat_closed: Option<Instant> = None;
    // Se o core que este app ligou cair, ele volta sozinho: no máximo 5 vezes em
    // 10 minutos (depois disso, avisa uma vez e espera).
    let mut core_check = Instant::now();
    // Monitores e área útil são conferidos a cada 3 s, mesmo com o mouse olhado
    // a cada 250 ms (auto-ocultar): enumerar monitores a cada olhada é à toa.
    let mut area_check = Instant::now();
    let mut core_restarts: Vec<Instant> = Vec::new();
    let reviving = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));


    // A Dock, como no Mac: ambientes, apps fixados e a casinha da Faísca. Uma
    // por monitor, cada uma substituindo a barra de tarefas do seu monitor.
    let mut dock_data = dock::Dock::open(&data_dir());
    dock::backup(&data_dir());
    let mut dock_icons: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut icons_loose: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut dock_peek_until: Option<Instant> = None;
    let mut docks: Vec<DockWin> = make_docks(&event_loop, &mode, &proxy);
    // A Faísca e a ilha depois da Dock: o primeiro WebView paga a partida do
    // motor (perto de 1 s), e quem a pessoa espera ver primeiro é a Dock. A
    // página da Faísca só carrega quando a Dock avisa que está pronta (ou em 3 s):
    // assim as duas não disputam o processador na abertura.
    let mut pet_wait = Some((mode.page("pet.html"), Instant::now()));
    let p = proxy.clone();
    let pet_view: WebView = view_builder(&mut web_context())
        .with_transparent(true)
        .with_initialization_script(&mode.script())
        .with_url("about:blank")
        .with_ipc_handler(move |req| {
            let _ = p.send_event(UserEvent::Pet(req.body().clone()));
        })
        .attach(&pet)
        .expect("pet");

    // A ilha dos agentes só existe enquanto tem o que mostrar: nasce quando um
    // agente começa a trabalhar (ver `watch_agents`) e é desfeita um minuto
    // depois de sumir, como a conversa.
    let mut ilha: Option<(Window, WebView)> = None;
    let mut ilha_gone: Option<Instant> = None;
    if let Mode::Home { token } = &mode {
        watch_agents(token.clone(), proxy.clone());
    }

    // A página pediu para aparecer; com um app em tela cheia ela espera.
    let mut ilha_want = false;
    // O que a página sabe da tela cheia: lá ela guarda o que acontece e,
    // na volta, mostra um resumo (modo foco).
    let mut ilha_full = false;
    // App em tela cheia na frente (vídeo, jogo): a Dock sai do topo, como a ilha.
    let mut docks_full = false;

    let mut prefs = taskbar::read();
    let apply_screens = |docks: &mut [DockWin], prefs: taskbar::Prefs| {
        for d in docks {
            d.off = !prefs.all_screens && !d.main;
        }
    };
    apply_screens(&mut docks, prefs.with_look(&dock_data.look));
    refresh_walls(&docks, &proxy);
    {
        let p = proxy.clone();
        taskbar::watch(move || p.send_event(UserEvent::Settings).is_ok());
    }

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
    sync_media(&mut media_proc, &dock_data.widgets_look(), &proxy);
    let mut tray_svc: Option<tray::Tray> = None;
    let mut tray_last = String::new();
    // Um clique repassado a um app da bandeja (Dock e o que espera do app): a
    // central fica aberta e a Dock à vista enquanto o menu dele está aberto.
    let mut tray_hold: Option<(usize, tray::Hold)> = None;
    // Uma sobreposição de captura de outro app está aberta (Lightshot, Recorte…).
    #[cfg(windows)]
    let mut capture: Option<captura::Rect> = None;
    #[cfg(windows)]
    let (mut win_key, mut win_key_on) = (None::<winkey::WinKey>, false);
    // Quem estava na frente quando a tecla Windows abriu o menu: Esc devolve o foco.
    #[cfg(windows)]
    let mut start_from: Option<isize> = None;
    // A janela que estava na frente quando o Iniciar abriu (só enquanto ele está aberto).
    #[cfg(windows)]
    let mut front: Option<frente::Front> = None;
    // Só a hora da última cópia, para oferecer "Usar o que copiei". O conteúdo, nunca.
    #[cfg(windows)]
    frente::watch_clipboard();
    sync_tray(&mut tray_svc, &dock_data.widgets_look(), &proxy);

    // O sistema medido fora do laço de eventos (a cada segundo e meio no
    // Windows, 5 s no resto): janelas abertas, processador, memória, bateria,
    // Lixeira e Downloads novos.
    let downloads_seen = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(dock_data.downloads_seen));
    // A rede só é medida com o widget Rede na Dock.
    let want_net = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(has_widget(&dock_data.widgets_look(), "rede")));
    let want_kbd = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(has_widget(&dock_data.widgets_look(), "layout")));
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
                let hidden = pace.load(std::sync::atomic::Ordering::Relaxed) != 0;
                let s = sampler.sample(seen.load(std::sync::atomic::Ordering::Relaxed), net.load(std::sync::atomic::Ordering::Relaxed), kbd.load(std::sync::atomic::Ordering::Relaxed), hidden);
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
    // No Linux, abrir, fechar ou trocar de janela acorda o medidor na hora (X11).
    #[cfg(target_os = "linux")]
    {
        let t = sampler_thread.clone();
        linux::watch(move |_| t.unpark());
    }
    // Quem pede atenção: o Windows avisa (nada de olhar de tempos em tempos).
    let attention_marks: attention::Shared = Default::default();
    {
        let p = proxy.clone();
        attention::listen(attention_marks.clone(), move || {
            let _ = p.send_event(UserEvent::Attention);
        });
    }
    let mut was_open: Vec<marks::Recent> = Vec::new();
    // Acerta o ritmo do medidor com o estado das Docks.
    let set_pace = move |docks: &[DockWin], visible: bool| {
        let p = if !visible { 2 } else if docks.iter().any(|d| d.shown && !d.hidden) { 0 } else { 1 };
        if pace.swap(p, std::sync::atomic::Ordering::Relaxed) > p {
            sampler_thread.unpark();
        }
    };
    // Passada a correria da abertura: a lista do Iniciar já vai para a página e os
    // ícones que faltarem vão para o disco, antes do primeiro clique.
    #[cfg(windows)]
    {
        let (p, recent, n) = (proxy.clone(), prefs.recent, docks.len());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2500));
            let list = start_list(recent);
            for i in 0..n {
                let _ = p.send_event(UserEvent::DockStart(i, list.clone()));
            }
            icons::warm_apart();
        });
    }
    let mut sample = system::Sample::default();
    let mut targets: std::collections::HashMap<String, Option<String>> = std::collections::HashMap::new();
    // As ações da Jump List que cada menu mostrou: o clique devolve só o número.
    let mut jumps: std::collections::HashMap<String, Vec<jump::Jump>> = std::collections::HashMap::new();
    // Processador e memória vão à Dock a cada 5 s, não a cada medida: cada
    // número novo redesenha a barra (no Linux sem placa de vídeo, isso pesa).
    let mut cpu_shown = serde_json::Value::Null;
    let mut cpu_at = Instant::now() - Duration::from_secs(60);
    let mut icons_asked: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut follow = system::Follow::default();

    let status = MenuItem::new(mode.label(), false, None);
    let show_dock = CheckMenuItem::new(tr("Mostrar a Dock"), true, dock_data.visible, None);
    let autohide = CheckMenuItem::new(tr("Ocultar a Dock automaticamente"), true, dock_data.autohide, None);

    // Atalhos globais, como no Mac: Ctrl+Alt+1–9 troca o ambiente da Dock e
    // Ctrl+Alt+Espaço abre e fecha a conversa.
    let hotkeys = GlobalHotKeyManager::new().ok();
    let mut hotkey_env: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let chat_key = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);
    let next_key = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::PageDown);
    let focus_key = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD);
    let prev_key = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::PageUp);
    if let Some(m) = &hotkeys {
        let digits = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5, Code::Digit6, Code::Digit7, Code::Digit8, Code::Digit9];
        for (i, code) in digits.into_iter().enumerate() {
            let k = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), code);
            if m.register(k).is_ok() {
                hotkey_env.insert(k.id(), i);
            }
        }
        let _ = m.register(chat_key);
        // Ctrl+Alt+PageDown e PageUp: ambiente seguinte e anterior, dando a volta.
        let _ = m.register(next_key);
        let _ = m.register(prev_key);
        let _ = m.register(focus_key);
    }
    // "Perguntar sobre esta janela" (Win+Shift+F), ligado nos Ajustes › Windows.
    #[cfg(windows)]
    let (ask_key, mut ask_key_on) = (winkey::ask_key(), false);
    let p = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            let _ = p.send_event(UserEvent::Hotkey(e.id));
        }
    }));
    let talk = MenuItem::new(tr("Conversar\tCtrl+Alt+Espaço"), true, None);
    let suggest = MenuItem::new(tr("Pedir uma sugestão"), matches!(mode, Mode::Home { .. }), None);
    let call = MenuItem::new(tr("Chamar a Faísca para cá"), matches!(mode, Mode::Body { .. }), None);
    let pet_on = CheckMenuItem::new(tr("Mascote ligada"), true, !dock_data.pet_off, None);
    let pet_bed = MenuItem::new(tr("Colocar para dormir"), true, None);
    let pet_room = MenuItem::new(tr("Quarto da Faísca (roupas e caminhas)…"), true, None);
    let show_pet = CheckMenuItem::new(tr("Deixar a Faísca passear pela tela"), !dock_data.pet_off, dock_data.pet_visible, None);
    let start_up = CheckMenuItem::new(if cfg!(windows) { tr("Abrir com o Windows") } else { tr("Abrir com o sistema") }, true, autostart::enabled(), None);
    let search = MenuItem::new(tr("Procurar a Faísca na rede de novo"), true, None);
    let quit = MenuItem::new(tr("Sair da Oficina"), true, None);
    let update_item = MenuItem::new(if BUILD.is_some() { tr("Procurar atualização") } else { tr("Versão de desenvolvimento") }, BUILD.is_some(), None);
    let mut update_url: Option<String> = None;
    let menu = Menu::new();
    let sep = [PredefinedMenuItem::separator(), PredefinedMenuItem::separator(), PredefinedMenuItem::separator(), PredefinedMenuItem::separator()];
    let mut items: Vec<&dyn tray_icon::menu::IsMenuItem> = vec![&status, &sep[3], &talk];
    if matches!(mode, Mode::Home { .. }) {
        items.push(&suggest);
    } else {
        items.push(&call);
    }
    items.extend_from_slice(&[&pet_room, &pet_bed, &sep[0], &pet_on, &show_pet, &show_dock, &autohide, &start_up, &sep[1], &search, &update_item, &sep[2], &quit]);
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
    let chat_url = mode.page("chat.html");
    // Cria a conversa se ainda não existe; `show` a traz para a frente.
    let open_chat = move |chat: &mut Option<(Window, WebView)>, target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, show: bool| {
        if chat.is_none() {
            let Ok(win) = WindowBuilder::new().with_title(tr("Faísca")).with_visible(false).with_inner_size(LogicalSize::new(440.0, 640.0)).build(target) else { return };
            let Ok(view) = view_builder(&mut web_context()).with_initialization_script(&chat_script).with_url(&chat_url).attach(&win) else { return };
            *chat = Some((win, view));
        }
        if let (true, Some((win, view))) = (show, chat.as_ref()) {
            win.set_visible(true);
            win.set_focus();
            let _ = view.evaluate_script("Oficina.focus()");
        }
    };
    let home_mode = matches!(mode, Mode::Home { .. });

    // Traz de volta uma Dock que o auto-ocultar escondeu.
    let bring_back = move |d: &mut DockWin, edge: Edge| {
        d.hidden = false;
        if d.leaving.is_none() {
            place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge);
        }
        set_dock(d, true);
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
    set_shown(&pet, false);
    let _ = pet_view.set_visible(false);
    rest_view(&pet_view, true);
    let mut pet_hits: Vec<[f64; 4]> = Vec::new();
    // Ela mora na casinha da Dock do monitor principal e sai para passear.
    let mut home_dock = docks.iter().position(|d| d.main).unwrap_or(0);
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
    // Pediram para ligar, desligar ou prender a mascote na Dock.
    let mut mascot_changed = false;
    // Na mão da pessoa: quem leva a janela dela até o mouse é o laço. (Puxada da
    // casinha, o arraste nasceu na janela da Dock, que não pode passá-lo a outra.)
    let mut pulled = false;
    let mut pull_done = false;
    // Do mouse até o pé dela, enquanto está na mão.
    let mut grip = (0.0, 0.0);
    // Com ela na mão, em cima da Dock: a casinha se abre para recebê-la.
    let mut over_dock = false;
    // O que a mente dela sabe do computador: app em foco e presença, a cada minuto.
    let mut mind_focus = String::new();
    let mut mind_presence: Option<Instant> = None;
    // Abre a caminha na casinha e conta à mente que ela foi descansar (10 a 15 min).
    let bed_mode = mode.clone();
    let go_to_bed = move |docks: &[DockWin]| {
        let odd = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_millis()).unwrap_or(0);
        let secs = 600 + odd as u64 * 300 / 1000;
        tell_mind(&bed_mode, serde_json::json!([{ "kind": "pet_rest", "secs": secs }]));
        for d in docks {
            let _ = d.view.evaluate_script(&format!("Dock.nap({secs})"));
        }
    };
    // O que a janela e a página fazem a cada fase do passeio.
    let put_to_bed = go_to_bed.clone();
    let pet_act = move |act: walk::Act, w: &walk::Walker, pet: &Window, view: &WebView, docks: &[DockWin], show: bool, hits: &[[f64; 4]]| match act {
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
        walk::Act::Nudge => {
            let _ = view.evaluate_script("Oficina.nudge()");
            for d in docks {
                let _ = d.view.evaluate_script("Dock.nudged()");
            }
        }
        walk::Act::Hidden { bed } => {
            show_win(pet, view, false, hits);
            rest_view(view, true);
            let _ = view.evaluate_script("Oficina.home(true)");
            for d in docks {
                let _ = d.view.evaluate_script("Dock.away(false)");
            }
            if bed {
                put_to_bed(docks);
            }
        }
    };
    event_loop.run(move |event, target, flow| {
        // Com auto-ocultar, olha o mouse a cada 60 ms quando ele está perto da borda
        // e a cada 250 ms longe dela; sem auto-ocultar, só confere a área dos
        // monitores a cada 3 s (resolução ou barra de tarefas mudaram).
        let watching = dock_data.visible && dock_data.autohide && docks.iter().any(|d| d.shown);
        let next = Instant::now()
            + match (watching, pointer_near) {
                (true, true) => Duration::from_millis(60),
                (true, false) => Duration::from_millis(250),
                _ => Duration::from_secs(3),
            };
        let next = peek_hide.map_or(next, |t| t.min(next));
        let next = docks.iter().filter_map(|d| d.leaving).fold(next, |a, t| a.min(t));
        let chat_gone = chat_closed.map(|t| t + Duration::from_secs(60));
        let next = chat_gone.map_or(next, |t| t.min(next));
        let ilha_end = ilha_gone.map(|t| t + Duration::from_secs(60));
        let next = ilha_end.map_or(next, |t| t.min(next));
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
                if pet_wait.as_ref().is_some_and(|(_, at)| at.elapsed() >= Duration::from_secs(3)) {
                    if let Some((url, _)) = pet_wait.take() {
                        let _ = pet_view.load_url(&url);
                    }
                }
                // A sobreposição de captura sumiu sem aviso: confere de carona neste acordar.
                #[cfg(windows)]
                if capture.is_some() && !vigia::overlay_alive() {
                    vigia::overlay_gone();
                    capture = None;
                }
                if home_mode && core_check.elapsed() >= Duration::from_secs(5) {
                    core_check = Instant::now();
                    let died = if reviving.load(std::sync::atomic::Ordering::Relaxed) { None } else { core_died() };
                    if let Some(code) = died {
                        core_restarts.retain(|t| t.elapsed() < Duration::from_secs(600));
                        if code == CORE_BAD_CONFIG {
                            // Avisa uma vez e esquece o processo: só volta quando o app reabrir.
                            if let Ok(mut c) = CORE.lock() {
                                *c = None;
                            }
                            core_alert(tr("O config.json da Oficina tem um erro, então a Faísca não conseguiu ligar.\n\nO que está errado fica no oficinad.log, na mesma pasta. Corrija e abra a Oficina de novo."), &proxy);
                        } else if core_retry(code, core_restarts.len()) {
                            core_restarts.push(Instant::now());
                            reviving.store(true, std::sync::atomic::Ordering::Relaxed);
                            let r = reviving.clone();
                            std::thread::spawn(move || {
                                let _ = start_home();
                                r.store(false, std::sync::atomic::Ordering::Relaxed);
                            });
                        } else if core_restarts.len() == 5 {
                            core_restarts.push(Instant::now());
                            if let Ok(mut c) = CORE.lock() {
                                *c = None;
                            }
                            core_alert(tr("O núcleo da Oficina parou várias vezes seguidas.\n\nO motivo fica no oficinad.log, na pasta da Oficina."), &proxy);
                        }
                    }
                }
                // A ilha escondida há um minuto: o WebView dela sai da memória.
                if ilha_end.is_some_and(|t| Instant::now() >= t) {
                    ilha_gone = None;
                    if ilha.as_ref().is_some_and(|(w, _)| !w.is_visible()) {
                        ilha = None;
                    }
                }
                if chat_gone.is_some_and(|t| Instant::now() >= t) {
                    chat_closed = None;
                    if home_mode && chat.as_ref().is_some_and(|(w, _)| !w.is_visible()) {
                        chat = None;
                    }
                }
                for d in docks.iter_mut().filter(|d| d.leaving.is_some_and(|t| Instant::now() >= t)) {
                    d.leaving = None;
                    show_win(&d.win, &d.view, false, &d.hits);
                    rest_view(&d.view, true);
                }
                if peek_hide.is_some_and(|t| Instant::now() >= t) {
                    peek_hide = None;
                    peek.hide(peek_hwnd);
                }
                if area_check.elapsed() >= Duration::from_secs(3) {
                    area_check = Instant::now();
                    // Ligaram ou desligaram um monitor: as Docks nascem de novo, uma em cada.
                    let mut ids: Vec<isize> = target.available_monitors().map(|m| monitor_id(&m)).collect();
                    let mut have: Vec<isize> = docks.iter().map(|d| d.id).collect();
                    ids.sort_unstable();
                    have.sort_unstable();
                    if !ids.is_empty() && ids != have {
                        docks = make_docks(target, &mode, &proxy);
                        apply_screens(&mut docks, prefs.with_look(&dock_data.look));
                        home_dock = docks.iter().position(|d| d.main).unwrap_or(0);
                        refresh_walls(&docks, &proxy);
                        // A ilha vai para o monitor principal de agora.
                        ilha_again(&ilha);
                    }
                    for d in &mut docks {
                        let area = monitor_area(&d.monitor);
                        if area != d.area {
                            d.area = area;
                            place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                            if d.main {
                                ilha_again(&ilha);
                            }
                        }
                    }
                    #[cfg(windows)]
                    fit_windows(&docks, &dock_data);
                }
                if watching {
                    let now = Instant::now();
                    // Quanto tempo a Dock espera, sem o mouse, para sumir (Ajustes › Aparência).
                    let hide_after = Duration::from_millis(dock_data.look.get("hide_delay").and_then(|v| v.as_u64()).unwrap_or(800).clamp(100, 5000));
                    let peeking = dock_peek_until.is_some_and(|t| now < t);
                    let smart = dock_data.look.get("hide_mode").and_then(|v| v.as_str()) == Some("janela");
                    let hide_on = dock_data.look.get("hide_on").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    pointer_near = false;
                    // Indo pegar a Faísca, de pé no chão onde a Dock se esconde: a Dock não
                    // aparece, senão ela pularia para cima e fugiria do mouse.
                    let on_pet = pet.is_visible() && pet.cursor_position().is_ok_and(|c| walker.covers(c.x, c.y));
                    for (i, d) in docks.iter_mut().enumerate().filter(|(_, d)| !d.off) {
                        // Esperando o menu de um app da bandeja: a Dock fica.
                        if tray_hold.is_some_and(|(at, _)| at == i) {
                            d.seen = now;
                        }
                        // "Ocultar em": no monitor que não esconde, a Dock fica à mostra.
                        if !hides_on(&hide_on, d.main) {
                            d.seen = now;
                            if d.hidden && !d.covered && !on_pet {
                                bring_back(d, edge_of(&dock_data.look));
                            }
                            continue;
                        }
                        let picker = d.popped;
                        // "Só quando uma janela encosta": sem janela sobre a barra, ela fica (e volta).
                        if smart {
                            if !d.hidden {
                                d.bar = d.geo.and_then(|g| on_screen(d, g.0, edge_of(&dock_data.look)));
                            }
                            if d.bar.is_some_and(|b| !window_over(&sample.wins, d.id, b)) {
                                d.seen = now;
                                if d.hidden && !d.covered && !on_pet {
                                    bring_back(d, edge_of(&dock_data.look));
                                }
                            }
                        }
                        if let Some((at_edge, over, near)) = dock_pointer(d, edge_of(&dock_data.look)) {
                            pointer_near |= near || over;
                            if over || peek.shown {
                                d.seen = now;
                            }
                            // Escondida e o mouse ou encostou embaixo ou já está sobre a área
                            // dela (sua margem é generosa e chega perto do fundo da tela):
                            // os dois casos devem reaparecer, não só o primeiro que bater.
                            if d.hidden && (at_edge || over) && !on_pet && !d.covered {
                                d.seen = now;
                                bring_back(d, edge_of(&dock_data.look));
                            }
                        }
                        if !d.hidden && !peeking && !picker && now.duration_since(d.seen) > hide_after {
                            d.hidden = true;
                            set_dock(d, false);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::Hotkey(id)) => {
                #[cfg(windows)]
                if id == ask_key.id() {
                    let _ = proxy.send_event(UserEvent::AskKey);
                }
                if id == focus_key.id() {
                    let _ = proxy.send_event(UserEvent::FocusKey);
                } else if id == chat_key.id() {
                    match &chat {
                        Some((w, _)) if w.is_visible() => {
                            w.set_visible(false);
                            chat_closed = Some(Instant::now());
                        }
                        _ => {
                            open_chat(&mut chat, target, true);
                            tell_mind(&mode, serde_json::json!([{ "kind": "chat_open" }]));
                        }
                    }
                } else if let Some(i) = hotkey_env.get(&id).copied().or_else(|| {
                    let n = dock_data.envs.len().max(1);
                    (id == next_key.id()).then(|| (dock_data.active + 1) % n).or_else(|| (id == prev_key.id()).then(|| (dock_data.active + n - 1) % n))
                }) {
                    let _ = proxy.send_event(UserEvent::Dock(0, format!("switch:{i}")));
                    // Mostra a Dock por um instante, para ver em que ambiente ficou.
                    if dock_data.visible {
                        dock_peek_until = Some(Instant::now() + Duration::from_millis(1500));
                        for d in docks.iter_mut().filter(|d| !d.off) {
                            d.seen = Instant::now();
                            if d.hidden {
                                bring_back(d, edge_of(&dock_data.look));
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
                // Sobreposições de captura e menus da bandeja: por eventos, nesta thread.
                #[cfg(windows)]
                {
                    let p = proxy.clone();
                    vigia::start(move |s| {
                        let _ = p.send_event(UserEvent::Vigia(s));
                    });
                }
                // A bandeja nasce com o laço de eventos rodando.
                tray = menu.take().and_then(|m| {
                    TrayIconBuilder::new()
                        .with_menu(Box::new(m))
                        .with_menu_on_left_click(false)
                        .with_tooltip(tr("Faísca (botão direito: menu)"))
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
                            MouseButton::Middle => {
                                system::close(&[h]);
                            }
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
            // Um clique na Dock a traz para a frente de tudo: a Faísca volta para cima dela.
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. } if pet.is_visible() && docks.iter().any(|d| d.win.id() == window_id && !d.popped) => {
                if let Some(d) = docks.iter().find(|d| d.win.id() == window_id) {
                    keep_front(&pet, &d.win);
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                // Fechar a conversa só esconde; a Faísca continua aqui.
                if let Some((w, _)) = chat.as_ref().filter(|(w, _)| w.id() == window_id) {
                    w.set_visible(false);
                    chat_closed = Some(Instant::now());
                }
            }
            Event::UserEvent(UserEvent::Agents) => {
                if ilha.is_none() {
                    ilha = make_ilha(target, &mode, &proxy);
                    ilha_full = false;
                }
                ilha_gone = None;
            }
            // A página montou: diz se está em tela cheia (ela nasce sem saber).
            Event::UserEvent(UserEvent::Ilha(msg)) if msg == "ilha:ready" => {
                if let Some((_, view)) = &ilha {
                    ilha_full = sample.full;
                    let _ = view.evaluate_script(&ilha_focus_js(ilha_full));
                }
            }
            Event::UserEvent(UserEvent::Ilha(msg)) => {
                // "ilha:wait" (foco da Dock) esconde sem desfazer: a página guarda o resumo.
                ilha_gone = (msg == "ilha:hide").then(Instant::now);
                if let Some((win, _)) = &ilha {
                    let size = msg.strip_prefix("ilha:size:").map(|r| r.split(':').collect::<Vec<_>>());
                    if msg == "ilha:chat" {
                        open_chat(&mut chat, target, true);
                    } else if msg == "ilha:atividade" {
                        // A aba Atividade mora nos Ajustes da Dock principal: traz a Dock e abre.
                        if let Some(i) = docks.iter().position(|d| d.main).or((!docks.is_empty()).then_some(0)) {
                            dock_peek_until = Some(Instant::now() + Duration::from_secs(8));
                            let d = &mut docks[i];
                            d.seen = Instant::now();
                            if d.hidden {
                                bring_back(d, edge_of(&dock_data.look));
                            }
                            let _ = d.view.evaluate_script("Dock.settings('atividade')");
                        }
                    } else if let Some([w, h, place, ..]) = size.as_deref()
                        && let (Ok(w), Ok(h)) = (w.parse::<f64>(), h.parse::<f64>())
                    {
                        // No topo do monitor principal, no meio (com a Dock em cima, logo
                        // abaixo dela); ou logo acima da Dock, se a pessoa preferiu.
                        let main = docks.iter().find(|d| d.main).or(docks.first());
                        if let Some(m) = main.map(|d| d.monitor.clone()).or_else(|| win.primary_monitor()) {
                            let scale = m.scale_factor();
                            let (ax, ay, aw, ah) = monitor_area(&m);
                            let edge = edge_of(&dock_data.look);
                            let bar = main.filter(|d| !d.hidden && !d.off).map(|d| d.size.1 * scale).unwrap_or(0.0);
                            let (pw, ph) = ((w.clamp(60.0, 600.0) * scale).round(), (h.clamp(30.0, 900.0) * scale).round());
                            // Sem moldura visível, o Windows ainda pode contar uma: entra na conta de baixo.
                            let frame = win.outer_size().height.saturating_sub(win.inner_size().height) as f64;
                            let y = if *place == "dock" { ay + ah - ph - frame - 4.0 * scale - if edge == Edge::Bottom { bar } else { 0.0 } } else { ay + if edge == Edge::Top { bar } else { 0.0 } };
                            // No canto: em cima, à direita (ao lado da Dock, se ela mora nessa beira).
                            let side = main.filter(|d| !d.hidden && !d.off).map(|d| d.size.0 * scale).unwrap_or(0.0);
                            // A moldura invisível do Windows fica fora da área da página: desconta.
                            let dx = match (win.inner_position(), win.outer_position()) {
                                (Ok(i), Ok(o)) => (i.x - o.x) as f64,
                                _ => 0.0,
                            };
                            let x = if *place == "canto" { ax + aw - pw - dx - 6.0 * scale - if edge == Edge::Right { side } else { 0.0 } } else { ax + (aw - pw) / 2.0 - dx };
                            #[cfg(target_os = "linux")]
                            linux::fit(win, tao::dpi::PhysicalSize::new(pw as u32, ph as u32));
                            #[cfg(not(target_os = "linux"))]
                            win.set_inner_size(tao::dpi::PhysicalSize::new(pw as u32, ph as u32));
                            win.set_outer_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
                        }
                        ilha_want = true;
                        if !sample.full && !win.is_visible() {
                            set_shown(win, true);
                        }
                    } else {
                        ilha_want = false;
                        set_shown(win, false);
                    }
                }
            }
            Event::UserEvent(UserEvent::Pet(msg)) => match msg.as_str() {
                "chat" | "listen" => open_chat(&mut chat, target, true),
                "drag" => {
                    if !walker.home {
                        drag_since = Instant::now();
                        pet_due = Instant::now();
                        let _ = pet_view.evaluate_script("Oficina.held(true)");
                        // Onde a pessoa a segurou, ou o mais perto disso se o puxão foi rápido.
                        let hand = pet.cursor_position().ok().filter(|_| cfg!(windows));
                        pulled = hand.is_some();
                        if let Some(c) = hand {
                            let s = walker.scale;
                            grip = ((walker.x - c.x).clamp(-30.0 * s, 30.0 * s), (walker.y - c.y).clamp(12.0 * s, 92.0 * s));
                            walker.pull(c.x + grip.0, c.y + grip.1);
                        } else {
                            walker.dragging = true;
                            let _ = pet.drag_window();
                        }
                    }
                }
                "show" => {
                    pet_here = true;
                    let _ = pet_view.evaluate_script(&format!("Oficina.docked = {}", dock_data.mascot() != dock::Mascot::Roams));
                    let on = dock_data.mascot() == dock::Mascot::Roams && !walker.home;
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
                    if pet_here && dock_data.mascot() == dock::Mascot::Roams {
                        let (floor, door) = pet_floor(&docks[home_dock], edge_of(&dock_data.look), dock_data.visible);
                        if let Some(a) = walker.call_out(door, &floor, Instant::now()) {
                            pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                        }
                        pet_due = Instant::now();
                    }
                }
                "quiet" => pet_talking = false,
                // Humor, sono, roupa ou caminha mudaram: a casinha acompanha já.
                "mind" => {
                    for d in &docks {
                        let _ = d.view.evaluate_script("Dock.mindSoon()");
                    }
                }
                // Presa na Dock, quem pergunta por ela é a casinha.
                m if m.starts_with("ask:") => {
                    if dock_data.mascot() == dock::Mascot::Docked {
                        if let (Ok(q), Some(d)) = (serde_json::from_str::<serde_json::Value>(&m[4..]), docks.get(home_dock)) {
                            let _ = d.view.evaluate_script(&format!("Dock.ask({q})"));
                        }
                    }
                }
                m if m.starts_with("waiting:") => {
                    for d in &docks {
                        let _ = d.view.evaluate_script(&format!("Dock.waiting({})", &m[8..] == "1"));
                    }
                }
                m if m.starts_with("open-app:") => open_learned(&m[9..]),
                m if m.starts_with("tell:") => {
                    let _ = proxy.send_event(UserEvent::Tell(m[5..].to_string()));
                }
                m if m.starts_with("mood:") => {
                    let (mood, sleeping) = m[5..].split_once(',').unwrap_or((&m[5..], "0"));
                    pet_restless = matches!(mood, "carente" | "entediada" | "curiosa");
                    let woke = pet_sleeping && sleeping != "1";
                    pet_sleeping = sleeping == "1";
                    if woke {
                        walker.woke(Instant::now());
                        pet_due = Instant::now();
                    }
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
                        update_item.set_text(trf("Atualizar para a versão {0}", &[&n]));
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
            #[cfg(windows)]
            Event::UserEvent(UserEvent::Vigia(s)) => match s {
                vigia::Sinal::Captura(Some(r)) => {
                    capture = Some(r);
                    for d in docks.iter_mut().filter(|d| captura::meets(r, monitor_rect(d))) {
                        d.covered = true;
                        lower(&d.win);
                        // Com auto-ocultar, ela desce agora, como se o mouse tivesse saído.
                        if dock_data.autohide && !d.hidden && !d.popped && d.shown {
                            d.hidden = true;
                            set_dock(d, false);
                        }
                    }
                }
                vigia::Sinal::Captura(None) => {
                    capture = None;
                    for d in docks.iter_mut().filter(|d| d.covered) {
                        d.covered = false;
                        raise(&d.win);
                        if pet.is_visible() {
                            keep_front(&pet, &d.win);
                        }
                    }
                }
                vigia::Sinal::Menu(open, pid) => {
                    let seen = if open { tray::Seen::MenuOpen(pid) } else { tray::Seen::MenuClosed };
                    if let Some((i, h)) = tray_hold.as_mut()
                        && h.see(seen)
                    {
                        let i = *i;
                        tray_hold = None;
                        vigia::follow_tray(false);
                        if let Some(d) = docks.get(i) {
                            let _ = d.view.evaluate_script("Dock.trayDone(true)");
                        }
                    }
                }
                vigia::Sinal::Frente { pid, window } => {
                    if let Some((i, h)) = tray_hold.as_mut()
                        && h.see(tray::Seen::Front { pid, mine: pid == std::process::id(), window })
                    {
                        let i = *i;
                        tray_hold = None;
                        vigia::follow_tray(false);
                        if let Some(d) = docks.get(i) {
                            let _ = d.view.evaluate_script("Dock.trayDone(true)");
                        }
                    }
                }
            },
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
                        if let Some((url, _)) = pet_wait.take() {
                            let _ = pet_view.load_url(&url);
                        }
                        if let (false, Some(d)) = (media_last.is_empty(), docks.get(i)) {
                            let _ = d.view.evaluate_script(&format!("Dock.media({media_last})"));
                        }
                        if let (false, Some(d)) = (tray_last.is_empty(), docks.get(i)) {
                            let _ = d.view.evaluate_script(&format!("Dock.tray({tray_last})"));
                        }
                        if let Some(d) = docks.get(i) {
                            if !d.wall.is_empty() {
                                let _ = d.view.evaluate_script(&d.wall);
                            }
                            let _ = d.view.evaluate_script(&format!("Dock.prefs({})", prefs.json(docks.len())));
                            // Os abertos que não estão fixados têm o ícone pedido uma vez só:
                            // uma Dock que nasceu depois (monitor novo) recebe os já tirados.
                            let open: std::collections::HashSet<&String> = sample.wins.iter().map(|w| &w.path).collect();
                            for (path, url) in open.into_iter().filter_map(|p| dock_icons.get_key_value(p)) {
                                let _ = d.view.evaluate_script(&format!("Dock.icon({}, {})", serde_json::json!(path), serde_json::json!(url)));
                            }
                        }
                        if let (Mode::Home { token }, Some(d)) = (&mode, docks.get(i)) {
                            if let Some(c) = settings_tint(token) {
                                let _ = d.view.evaluate_script(&format!("Dock.tint({})", serde_json::json!(c)));
                            }
                        }
                        changed = true;
                    }
                    // "id,tipo[,x,y,largura,altura]": o lugar do ícone na página (CSS px).
                    "trayclick" => {
                        let parts: Vec<&str> = arg.split(',').collect();
                        if let (Some(t), [id, kind, ..]) = (&tray_svc, parts.as_slice()) {
                            let nums: Vec<f64> = parts[2..].iter().filter_map(|n| n.parse().ok()).collect();
                            let at = docks.get(i).and_then(|d| <[f64; 4]>::try_from(nums.as_slice()).ok().and_then(|r| page_rect(&d.win, r)));
                            let pid = t.click(id, kind, at);
                            #[cfg(windows)]
                            vigia::follow_tray(pid.is_some());
                            tray_hold = pid.map(|p| (i, tray::Hold::new(p)));
                            if pid.is_none()
                                && let Some(d) = docks.get(i)
                            {
                                let _ = d.view.evaluate_script("Dock.trayDone(false)");
                            }
                        }
                    }
                    // A pessoa voltou para a central: não há mais menu a esperar.
                    "trayhold" => {
                        tray_hold = None;
                        #[cfg(windows)]
                        vigia::follow_tray(false);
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
                    // Galeria: instala o pacote escolhido e avisa a página.
                    "gallery" => {
                        let dir = data_dir().join("icones");
                        let n = packs::install(&dir, arg);
                        if let Some(d) = docks.get(i) {
                            let list = serde_json::json!(packs::list(&dir));
                            let _ = d.view.evaluate_script(&format!("Dock.packs({list}); Dock.galleryDone({}, {n})", serde_json::json!(arg)));
                        }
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
                                let place = prefs.with_look(&dock_data.look).windows;
                                let hwnds: Vec<isize> = windows_here(app_windows(&path, &sample, &mut targets), place, &docks, i).iter().filter(|w| !system::minimized(w.hwnd)).map(|w| w.hwnd).collect();
                                // "Prévia só com 2 janelas ou mais", nos Ajustes.
                                let need = if dock_data.look.get("peekmany").and_then(|v| v.as_bool()) == Some(true) { 2 } else { 1 };
                                match d.win.inner_position() {
                                    Ok(pos) if hwnds.len() >= need => {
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
                        let wins = windows_here(app_windows(arg, &sample, &mut targets), prefs.with_look(&dock_data.look).windows, &docks, i);
                        if wins.is_empty() {
                            dock::launch(arg)
                        } else {
                            system::focus(&wins.iter().map(|w| w.hwnd).collect::<Vec<_>>(), wins.iter().any(|w| w.front))
                        }
                    }
                    "new" => system::launch_new(arg),
                    "close" => {
                        if !system::close(&app_windows(arg, &sample, &mut targets).iter().map(|w| w.hwnd).collect::<Vec<_>>())
                            && let Some(d) = docks.get(i)
                        {
                            let _ = d.view.evaluate_script(&format!("Dock.closeDenied({})", serde_json::json!(arg)));
                        }
                    }
                    "jump" => {
                        let t = targets.entry(arg.to_string()).or_insert_with(|| dock::target(arg)).clone().unwrap_or_else(|| arg.to_lowercase());
                        let hwnds: Vec<isize> = app_windows(arg, &sample, &mut targets).iter().map(|w| w.hwnd).collect();
                        let list = jump::for_app(arg, &t, &hwnds);
                        if let Some(d) = docks.get(i) {
                            let _ = d.view.evaluate_script(&format!("Dock.jump({}, {})", serde_json::json!(arg), serde_json::json!(list)));
                        }
                        jumps.insert(arg.to_string(), list);
                    }
                    "jumpdo" => {
                        // "índice:caminho do app": a ação que a Dock mostrou por último para ele.
                        if let Some((n, path)) = arg.split_once(':')
                            && let Some(j) = n.parse::<usize>().ok().and_then(|n| jumps.get(path)?.get(n))
                        {
                            if j.target.is_empty() {
                                // Arquivo da lista de um app da Loja: o Windows abre com o app dele.
                                system::launch_with(&j.args, "");
                            } else {
                                system::launch_with(&j.target, &j.args);
                            }
                        }
                    }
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
                            "widgets" => {
                                dock_data.widgets_env(a.parse().unwrap_or(usize::MAX), b);
                                want_net.store(has_widget(&dock_data.widgets_look(), "rede"), std::sync::atomic::Ordering::Relaxed);
                                want_kbd.store(has_widget(&dock_data.widgets_look(), "layout"), std::sync::atomic::Ordering::Relaxed);
                                sync_media(&mut media_proc, &dock_data.widgets_look(), &proxy);
                                sync_tray(&mut tray_svc, &dock_data.widgets_look(), &proxy);
                            }
                            _ => {}
                        }
                        changed = true;
                    }
                    "look" => {
                        let look = serde_json::from_str::<serde_json::Value>(arg).ok().filter(|v| dock::valid_look(v) && *v != dock_data.look);
                        if let Some(v) = look {
                            let moved = edge_of(&v) != edge_of(&dock_data.look);
                            dock_data.look = v;
                            if moved {
                                ilha_again(&ilha);
                            }
                            dock_data.save(&data_dir());
                            want_net.store(has_widget(&dock_data.widgets_look(), "rede"), std::sync::atomic::Ordering::Relaxed);
                            want_kbd.store(has_widget(&dock_data.widgets_look(), "layout"), std::sync::atomic::Ordering::Relaxed);
                            sync_media(&mut media_proc, &dock_data.widgets_look(), &proxy);
                            sync_tray(&mut tray_svc, &dock_data.widgets_look(), &proxy);
                            apply_screens(&mut docks, prefs.with_look(&dock_data.look));
                            for d in docks.iter_mut().filter(|d| d.shown) {
                                let on = dock_data.visible && !d.off;
                                if on != d.win.is_visible() && !d.hidden {
                                    set_dock(d, on);
                                }
                            }
                            // Pode ter mudado o que cada Dock mostra.
                            let _ = proxy.send_event(UserEvent::Live(Box::new(sample.clone())));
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
                    // Widget Captura: as últimas capturas de tela, com ícone.
                    "shots" => {
                        let list = system::recent_shots(9);
                        if let Some(d) = docks.get(i) {
                            let dir = system::shots_dir().map(|p| p.to_string_lossy().to_string());
                            let _ = d.view.evaluate_script(&format!("Dock.shots({}, {})", serde_json::to_string(&list).unwrap_or_default(), serde_json::json!(dir)));
                        }
                        // Miniaturas de verdade, fora da linha da tela; não vão para o cache de ícones.
                        let paths: Vec<String> = list.into_iter().map(|e| e.path).filter(|p| !dock_icons.contains_key(p)).collect();
                        if !paths.is_empty() {
                            let proxy = proxy.clone();
                            std::thread::spawn(move || {
                                let ready: Vec<(String, String)> = paths.into_iter().filter_map(|p| dock::thumb_png(&p).map(|png| (p, dock::base64(&png)))).collect();
                                if !ready.is_empty() {
                                    let _ = proxy.send_event(UserEvent::DockIcons(ready));
                                }
                            });
                        }
                    }
                    // Cópias de segurança: lista, volta a uma, exporta para Downloads e importa.
                    "backups" => {
                        if let Some(d) = docks.get(i) {
                            let _ = d.view.evaluate_script(&format!("Dock.backups({})", serde_json::json!(dock::backups(&data_dir()))));
                        }
                    }
                    "copia" | "import" => {
                        let got = if cmd == "copia" { arg.parse().ok().and_then(|day| dock::restore(&data_dir(), day)) } else { dock::parse(arg.as_bytes()) };
                        if let Some(d) = got {
                            dock::backup(&data_dir());
                            let active = d.active.min(d.envs.len() - 1);
                            (dock_data.envs, dock_data.active) = (d.envs, active);
                            if !d.look.is_null() {
                                dock_data.look = d.look;
                            }
                            changed = true;
                        }
                    }
                    "export" => {
                        if let Some(dir) = system::downloads_dir() {
                            let path = dir.join(format!("oficina-dock-{}.json", system::now() / 86_400));
                            if std::fs::write(&path, serde_json::to_vec_pretty(&dock_data).unwrap_or_default()).is_ok() {
                                system::open_path(&dir.to_string_lossy());
                            }
                        }
                    }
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
                        let _ = proxy.send_event(UserEvent::Tell(arg.to_string()));
                    }
                    // Os painéis da central: lidos só quando abrem, numa thread.
                    "painel" => {
                        let (p, arg) = (proxy.clone(), arg.to_string());
                        std::thread::spawn(move || {
                            central::painel(&arg, &|name, data| {
                                let _ = p.send_event(UserEvent::DockPainel(i, name.to_string(), data.to_string()));
                            });
                        });
                    }
                    "mascot" => {
                        if let Some(m) = dock::Mascot::parse(arg) {
                            dock_data.set_mascot(m);
                            mascot_changed = true;
                        }
                    }
                    "pop" => {
                        if arg == "1" {
                            peek.hide(peek_hwnd);
                        }
                        if arg != "1" && tray_hold.is_some_and(|(at, _)| at == i) {
                            tray_hold = None;
                            #[cfg(windows)]
                            vigia::follow_tray(false);
                            if let Some(t) = &tray_svc {
                                t.forget();
                            }
                        }
                        if let Some(d) = docks.get_mut(i) {
                            d.popped = arg == "1";
                            #[cfg(windows)]
                            if !d.popped {
                                start_from = None;
                                front = None;
                            }
                            if d.popped && d.covered {
                                // Debaixo de uma captura, o painel não sobe para o topo.
                            } else if d.popped {
                                // O painel passa na frente da Faísca, não atrás dela.
                                raise(&d.win);
                            } else if pet.is_visible() {
                                keep_front(&pet, &d.win);
                            }
                            d.seen = Instant::now();
                        }
                    }
                    // Fecharam o menu sem escolher nada: o foco volta para onde estava.
                    "back" => {
                        #[cfg(windows)]
                        if let (Some(h), true) = (start_from.take(), system::foreground_is_mine()) {
                            system::bring_front(h);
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
                                let wanted: Vec<String> = apps.iter().filter_map(|a| targets.entry(a.path.clone()).or_insert_with(|| dock::target(&a.path)).clone()).collect();
                                // O executável aberto de um app da Loja não é o caminho dele.
                                let open = sample.wins.iter().filter(|w| wanted.iter().any(|t| t.starts_with("pkg:") && start::same(t, &w.exe))).map(|w| w.exe.clone()).collect::<Vec<_>>();
                                wanted.into_iter().chain(open).collect()
                            };
                            let (leaving, entering) = (exes(from), exes(dock_data.active));
                            follow.switch(from, dock_data.active, &leaving, &entering, &sample.wins);
                        }
                        // Trocou de ambiente: um giro de alegria, onde ela estiver.
                        if from != dock_data.active && !walker.home {
                            let _ = pet_view.evaluate_script("Oficina.spin()");
                        }
                        if let Some(e) = dock_data.current().filter(|_| from != dock_data.active) {
                            tell_mind(&mode, serde_json::json!([{ "kind": "env_switch", "name": e.name }]));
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
                                    set_dock(d, dock_data.visible && !d.off);
                                }
                            }
                            // Primeira Dock a aparecer: some com a barra de tarefas (de todo monitor).
                            #[cfg(windows)]
                            if dock_data.visible && docks.iter().filter(|d| d.shown).count() == 1 {
                                set_taskbar_visible(false);
                                fit_windows(&docks, &dock_data);
                            }
                        }
                    }
                    // O menu Iniciar da Faísca: a lista sai de outra thread e chega em `DockStart`.
                    "start" => {
                        let p = proxy.clone();
                        let recent = prefs.recent;
                        std::thread::spawn(move || {
                            let _ = p.send_event(UserEvent::DockStart(i, start_list(recent)));
                        });
                        // Para perguntar à Faísca sobre ela: app e título, nada mais por ora.
                        #[cfg(windows)]
                        if let Some(d) = docks.get(i) {
                            front = start::front(start_from, &sample);
                            let json = front.as_ref().map_or(serde_json::Value::Null, |f| f.json(frente::copied_recently()));
                            let _ = d.view.evaluate_script(&format!("Dock.front({json})"));
                        }
                    }
                    // A linha de pergunta apareceu: o texto selecionado, lido de outra thread.
                    #[cfg(windows)]
                    "frente-sel" => {
                        if let Some(h) = front.as_ref().filter(|f| !f.blind).map(|f| f.hwnd) {
                            let p = proxy.clone();
                            std::thread::spawn(move || {
                                let _ = p.send_event(UserEvent::DockSel(i, frente::selection(h).json("selecao").to_string()));
                            });
                        }
                    }
                    // Tocaram em "Usar o que copiei": só agora a área de transferência é lida.
                    #[cfg(windows)]
                    "frente-clip" if front.is_some() => {
                        let p = proxy.clone();
                        std::thread::spawn(move || {
                            let _ = p.send_event(UserEvent::DockSel(i, frente::Sel::from_read(false, frente::read_clipboard()).json("copia").to_string()));
                        });
                    }
                    "power" => start::power(arg),
                    "admin" => system::open_admin(arg),
                    "winset" if start::settings_uri(arg) => system::open_path(arg),
                    "central" => {
                        if let Some(d) = docks.get(i) {
                            let (volume, mute) = audio::get().map_or((None, false), |(v, m)| (Some((v * 100.0).round()), m));
                            let _ = d.view.evaluate_script(&format!("Dock.central({})", serde_json::json!({"volume": volume, "mute": mute})));
                        }
                    }
                    "volume" => {
                        if let Ok(v) = arg.parse::<f32>() {
                            audio::set(v / 100.0);
                        }
                    }
                    "mute" => audio::mute(arg == "1"),
                    "picker" => {
                        let p = proxy.clone();
                        std::thread::spawn(move || {
                            let list = serde_json::to_string(&start::apps()).unwrap_or_default();
                            let _ = p.send_event(UserEvent::DockApps(i, list));
                        });
                    }
                    "faisca" => open_chat(&mut chat, target, true),
                    // Puxaram a Faísca para fora da casinha: ela vai para o mouse.
                    "pull" => {
                        if pet_here && walker.home && dock_data.mascot() != dock::Mascot::Off {
                            if let Ok(c) = pet.cursor_position() {
                                peek.hide(peek_hwnd);
                                home_dock = i;
                                pulled = true;
                                over_dock = true;
                                pet_talking = false;
                                pet_sleeping = false;
                                grip = (0.0, PET_GRIP * walker.scale);
                                walker.pull(c.x, c.y + grip.1);
                                put_pet(&pet, &walker);
                                let _ = pet_view.evaluate_script("Oficina.held(true)");
                                show_win(&pet, &pet_view, true, &pet_hits);
                                rest_view(&pet_view, false);
                                for d in &docks {
                                    let _ = d.view.evaluate_script("Dock.away(true);Dock.nest(true)");
                                }
                                drag_since = Instant::now();
                                pet_due = Instant::now();
                                tell_mind(&mode, serde_json::json!([{ "kind": "pet_drag" }]));
                            }
                        }
                    }
                    // O mouse andou (ou soltou) com ela na mão.
                    "pulling" if pulled => pet_due = Instant::now(),
                    "pulled" if pulled => {
                        pull_done = true;
                        pet_due = Instant::now();
                    }
                    "bed" => {
                        let (floor, door) = pet_floor(&docks[home_dock], edge_of(&dock_data.look), dock_data.visible);
                        match door.filter(|_| !walker.home) {
                            Some(d) => {
                                if let Some(a) = walker.put_to_bed(d, &floor, Instant::now()) {
                                    pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                                }
                                pet_due = Instant::now();
                            }
                            None => {
                                walker.nap(Instant::now());
                                go_to_bed(&docks);
                            }
                        }
                    }
                    // Um ícone da Dock para ela ir ver de perto.
                    "visit" => {
                        let quiet = pet_talking || chat.as_ref().is_some_and(|(w, _)| w.is_visible());
                        if let (true, Ok(x)) = (pet_here && i == home_dock && !quiet && !pet_sleeping && dock_data.mascot() == dock::Mascot::Roams, arg.parse::<f64>()) {
                            let edge = edge_of(&dock_data.look);
                            let (floor, door) = pet_floor(&docks[home_dock], edge, dock_data.visible);
                            if let Some(at) = on_screen(&docks[home_dock], [x, 0.0, 1.0, 1.0], edge).filter(|_| x.is_finite()) {
                                if let Some(a) = walker.visit(at.0, door, &floor, Instant::now()) {
                                    pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                                }
                                pet_due = Instant::now();
                            }
                        }
                    }
                    // Mudaram o jeito dela no quarto: o pet e as outras Docks acompanham.
                    // Idioma novo nos Ajustes: menus com os textos novos e as telas recarregadas.
                    "lang" => {
                        if lang::set(arg) {
                            status.set_text(mode.label());
                            show_dock.set_text(tr("Mostrar a Dock"));
                            autohide.set_text(tr("Ocultar a Dock automaticamente"));
                            talk.set_text(tr("Conversar\tCtrl+Alt+Espaço"));
                            suggest.set_text(tr("Pedir uma sugestão"));
                            call.set_text(tr("Chamar a Faísca para cá"));
                            pet_on.set_text(tr("Mascote ligada"));
                            pet_bed.set_text(tr("Colocar para dormir"));
                            pet_room.set_text(tr("Quarto da Faísca (roupas e caminhas)…"));
                            show_pet.set_text(tr("Deixar a Faísca passear pela tela"));
                            start_up.set_text(if cfg!(windows) { tr("Abrir com o Windows") } else { tr("Abrir com o sistema") });
                            search.set_text(tr("Procurar a Faísca na rede de novo"));
                            quit.set_text(tr("Sair da Oficina"));
                            if update_url.is_none() {
                                update_item.set_text(if BUILD.is_some() { tr("Procurar atualização") } else { tr("Versão de desenvolvimento") });
                            }
                            if let Some(t) = &tray {
                                let _ = t.set_tooltip(Some(tr("Faísca (botão direito: menu)")));
                            }
                            // Já carrega no idioma novo; não precisa esperar a Dock.
                            pet_wait = None;
                            let _ = pet_view.load_url(&mode.page("pet.html"));
                            for d in &docks {
                                let _ = d.view.load_url(&mode.page("dock.html"));
                            }
                            if let Some((_, v)) = &ilha {
                                let _ = v.load_url(&mode.page("ilha.html"));
                            }
                            if let Some((_, v)) = &chat {
                                let _ = v.load_url(&mode.page("chat.html"));
                            }
                        }
                    }
                    "relook" => {
                        let _ = pet_view.evaluate_script("Oficina.relook()");
                        for d in &docks {
                            let _ = d.view.evaluate_script("Dock.relook()");
                        }
                    }
                    "answer" => {
                        let _ = pet_view.evaluate_script(&format!("Oficina.answer({})", arg.parse::<u8>().unwrap_or(99)));
                    }
                    // Ícones dos apps à vista no "Adicionar app": vão só para quem
                    // pediu, sem ficar guardados aqui.
                    "icons" => {
                        let paths: Vec<String> = serde_json::from_str(arg).unwrap_or_default();
                        let apps: Vec<dock::App> = paths.into_iter().take(40).map(|path| dock::App { name: String::new(), path }).collect();
                        icons_loose.extend(apps.iter().map(|a| a.path.clone()));
                        load_icons(apps, proxy.clone());
                    }
                    // Menu do app: "Abrir ao iniciar".
                    "startup" => {
                        let (on, path) = arg.split_once(':').unwrap_or(("", arg));
                        let exe = targets.entry(path.to_string()).or_insert_with(|| dock::target(path)).clone().unwrap_or_else(|| path.to_lowercase());
                        if on == "1" || on == "0" {
                            let name = dock_data.current().and_then(|e| e.apps.iter().find(|a| a.path == path)).map(|a| a.name.clone()).unwrap_or_else(|| system::app_name(path));
                            startup::set(path, &exe, &name, on == "1");
                        }
                        if let Some(d) = docks.get(i) {
                            let _ = d.view.evaluate_script(&format!("Dock.startup({}, {})", serde_json::json!(path), startup::is_on(path, &exe)));
                        }
                    }
                    // O conteúdo de uma pilha de pastas (ou de uma subpasta dela).
                    "pilha" => {
                        let req = serde_json::from_str::<serde_json::Value>(arg).unwrap_or_default();
                        let path = std::path::PathBuf::from(req["path"].as_str().unwrap_or(""));
                        if stacks::allowed(&path, &stacks::of_look(&dock_data.look)) {
                            let n = req["n"].as_u64().unwrap_or(60).min(200) as usize;
                            if let Some(l) = stacks::list(&path, stacks::Sort::parse(req["sort"].as_str().unwrap_or("")), n) {
                                let files: Vec<dock::App> = l.items.iter().filter(|e| !e.dir).take(24).map(|e| dock::App { name: e.name.clone(), path: e.path.clone() }).collect();
                                let _ = proxy.send_event(UserEvent::DockJs(i, format!("Dock.pile({})", serde_json::to_string(&l).unwrap_or_default())));
                                load_icons(files.into_iter().filter(|a| !dock_icons.contains_key(&a.path)).collect(), proxy.clone());
                            }
                        }
                    }
                    // "Travar o teclado": "0" destrava; senão os segundos.
                    "kbdlock" => {
                        if arg == "0" {
                            kbdlock::unlock();
                        } else {
                            let p = proxy.clone();
                            let on = kbdlock::lock(kbdlock::secs(arg), move || {
                                let _ = p.send_event(UserEvent::DockJs(i, "Dock.kbdlock(false)".into()));
                            });
                            if let Some(d) = docks.get(i) {
                                let _ = d.view.evaluate_script(&format!("Dock.kbdlock({})", on || kbdlock::locked()));
                            }
                        }
                    }
                    // As pastas que podem virar pilha (Downloads, Documentos…).
                    "pilhas" => {
                        let list: Vec<serde_json::Value> = stacks::known().into_iter().map(|(k, p)| serde_json::json!({ "key": k, "path": p })).collect();
                        if let Some(d) = docks.get(i) {
                            let _ = d.view.evaluate_script(&format!("Dock.known({})", serde_json::json!(list)));
                        }
                    }
                    // Uma janela minimizada na Dock: volta só ela.
                    "restore" => {
                        if let Some(w) = arg.parse::<isize>().ok().and_then(|h| sample.wins.iter().find(|w| w.hwnd == h)) {
                            system::focus(&[w.hwnd], false);
                        }
                    }
                    "unrecent" => {
                        dock_data.recent.retain(|r| !r.path.eq_ignore_ascii_case(arg));
                        dock_data.save(&data_dir());
                        for d in &mut docks {
                            d.live.clear();
                        }
                        let _ = proxy.send_event(UserEvent::Live(Box::new(sample.clone())));
                    }
                    "quit" => {
                        shutdown(&mode);
                        *flow = ControlFlow::Exit;
                    }
                    _ => {}
                }
                if changed {
                    dock_data.save(&data_dir());
                    for d in &mut docks {
                        d.live.clear();
                    }
                    let _ = proxy.send_event(UserEvent::Live(Box::new(sample.clone())));
                    let apps = render_all(&docks, &dock_data, &dock_icons);
                    // Ícones já tirados vão do cache; só os novos passam pelo Shell.
                    load_icons(apps.into_iter().filter(|a| !dock_icons.contains_key(&a.path)).collect(), proxy.clone());
                }
            }
            Event::UserEvent(UserEvent::DockIcons(list)) => {
                let list: Vec<(String, String)> = list.into_iter().map(|(path, b64)| (path, format!("data:image/png;base64,{b64}"))).collect();
                let js = format!("Dock.icons({})", serde_json::json!(list));
                for d in &docks {
                    let _ = d.view.evaluate_script(&js);
                }
                for (path, url) in list {
                    if !icons_loose.remove(&path) {
                        dock_icons.insert(path, url);
                    }
                }
            }
            Event::UserEvent(UserEvent::DockWall(i, js)) => {
                if let Some(d) = docks.get_mut(i) {
                    let _ = d.view.evaluate_script(&js);
                    d.wall = js;
                }
            }
            Event::UserEvent(UserEvent::Settings) => {
                refresh_walls(&docks, &proxy);
                // Trocar o papel de parede faz o Explorer guardar de novo a faixa da barra.
                #[cfg(windows)]
                fit_windows(&docks, &dock_data);
                let now = taskbar::read();
                if now != prefs {
                    prefs = now;
                    apply_screens(&mut docks, prefs.with_look(&dock_data.look));
                    let json = prefs.json(docks.len());
                    for d in &mut docks {
                        let on = dock_data.visible && !d.off;
                        if d.shown && !d.hidden && on != d.win.is_visible() {
                            set_dock(d, on);
                        }
                        let _ = d.view.evaluate_script(&format!("Dock.prefs({json})"));
                    }
                    let _ = proxy.send_event(UserEvent::Live(Box::new(sample.clone())));
                }
            }
            Event::UserEvent(UserEvent::Attention) => {
                let _ = proxy.send_event(UserEvent::Live(Box::new(sample.clone())));
            }
            Event::UserEvent(UserEvent::DockDrop(i, to, paths)) => {
                let (pinned, js) = dropped(to, paths, &mut dock_data, &sample, &mut targets);
                if let (Some(js), Some(d)) = (js, docks.get(i)) {
                    let _ = d.view.evaluate_script(&js);
                }
                if pinned {
                    dock_data.save(&data_dir());
                    let apps = render_all(&docks, &dock_data, &dock_icons);
                    load_icons(apps.into_iter().filter(|a| !dock_icons.contains_key(&a.path)).collect(), proxy.clone());
                }
            }
            Event::UserEvent(UserEvent::Live(s)) => {
                sample = *s;
                if let Ok(mut m) = attention_marks.lock() {
                    let front = sample.wins.iter().find(|w| w.front).map(|w| w.hwnd);
                    let alive: std::collections::HashSet<isize> = sample.wins.iter().map(|w| w.hwnd).collect();
                    m.settle(front, &|h| alive.contains(&h));
                }
                if note_recents(&mut dock_data, &sample, &mut targets, &mut was_open) {
                    dock_data.save(&data_dir());
                }
                // App em tela cheia (vídeo, jogo): a ilha sai da frente e volta depois.
                if let Some((win, _)) = &ilha
                    && ilha_want
                    && win.is_visible() == sample.full
                {
                    set_shown(win, !sample.full);
                }
                if let Some((_, view)) = &ilha
                    && ilha_full != sample.full
                {
                    ilha_full = sample.full;
                    let _ = view.evaluate_script(&ilha_focus_js(ilha_full));
                }
                if docks_full != sample.full {
                    docks_full = sample.full;
                    for d in docks.iter().filter(|d| !d.covered && !d.popped) {
                        d.win.set_always_on_top(!docks_full);
                    }
                }
                let place = prefs.with_look(&dock_data.look).windows;
                let on = docks.iter().filter(|d| !d.off).count();
                let fresh = cpu_at.elapsed() >= Duration::from_secs(5);
                for d in &mut docks {
                    let (main, id) = (d.main, d.id);
                    let mut live = dock_live(&dock_data, &sample, &mut targets, &|w| taskbar::shows(place, on, main, w.monitor == id));
                    if fresh {
                        cpu_shown = serde_json::json!([live["cpu"], live["mem"], live["net"]]);
                        cpu_at = Instant::now();
                    }
                    live["cpu"] = cpu_shown[0].clone();
                    live["mem"] = cpu_shown[1].clone();
                    live["net"] = cpu_shown[2].clone();
                    if let Ok(m) = attention_marks.lock() {
                        dock_marks(&mut live, &dock_data, &sample, &mut targets, &m, &|w| taskbar::shows(place, on, main, w.monitor == id));
                    }
                    let live = live.to_string();
                    if live != d.live {
                        let _ = d.view.evaluate_script(&format!("Dock.live({live})"));
                        d.live = live;
                    }
                }
                // A mente dela aprende os seus hábitos: qual app está em uso e, a cada
                // minuto, se tem alguém aqui. Sem isso ela nunca pede roupa nem sugere nada.
                #[cfg(windows)]
                if home_mode && !dock_data.pet_off {
                    let mut news = Vec::new();
                    if let Some(w) = sample.wins.iter().find(|w| w.front && w.path != mind_focus) {
                        mind_focus = w.path.clone();
                        let name = sample.names.get(&w.exe).cloned().unwrap_or_else(|| system::app_name(&w.path));
                        news.push(serde_json::json!({ "kind": "app_focus", "bundle": w.path, "name": name }));
                    }
                    if mind_presence.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
                        mind_presence = Some(Instant::now());
                        let running: std::collections::BTreeSet<&str> = sample.wins.iter().map(|w| w.path.as_str()).collect();
                        news.push(serde_json::json!({ "kind": "presence", "idle": system::idle_secs(), "running": running }));
                    }
                    if !news.is_empty() {
                        tell_mind(&mode, serde_json::Value::Array(news));
                    }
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
            Event::UserEvent(UserEvent::DockJs(i, js)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&js);
                }
            }
            Event::UserEvent(UserEvent::DockStack(i, list)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&format!("Dock.stack({list})"));
                }
            }
            #[cfg(windows)]
            Event::UserEvent(UserEvent::DockSel(i, json)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&format!("Dock.frontSel({json})"));
                }
            }
            Event::UserEvent(UserEvent::FocusKey) => {
                // A Dock do monitor do mouse (ou a principal) recebe o foco do teclado.
                let at = target.cursor_position().ok().and_then(|p| {
                    docks.iter().position(|d| {
                        let (o, s) = (d.monitor.position(), d.monitor.size());
                        !d.off && p.x >= o.x as f64 && p.y >= o.y as f64 && p.x < o.x as f64 + s.width as f64 && p.y < o.y as f64 + s.height as f64
                    })
                });
                if let (true, Some(d)) = (dock_data.visible, docks.get_mut(at.unwrap_or(home_dock))) {
                    d.seen = Instant::now();
                    dock_peek_until = Some(Instant::now() + Duration::from_secs(8));
                    if d.hidden {
                        bring_back(d, edge_of(&dock_data.look));
                    }
                    #[cfg(windows)]
                    if let Some(before) = system::bring_front(hwnd_of(&d.win)) {
                        start_from = Some(before);
                    }
                    #[cfg(not(windows))]
                    d.win.set_focus();
                    let _ = d.view.focus();
                    let _ = d.view.evaluate_script("Dock.keys()");
                }
            }
            #[cfg(windows)]
            Event::UserEvent(key @ (UserEvent::WinKey | UserEvent::AskKey)) => {
                // No monitor do mouse, como a Dock; sem Dock nele, na principal.
                let at = target.cursor_position().ok().and_then(|p| {
                    docks.iter().position(|d| {
                        let (o, s) = (d.monitor.position(), d.monitor.size());
                        !d.off && p.x >= o.x as f64 && p.y >= o.y as f64 && p.x < o.x as f64 + s.width as f64 && p.y < o.y as f64 + s.height as f64
                    })
                });
                if let (true, Some(d)) = (dock_data.visible, docks.get_mut(at.unwrap_or(home_dock))) {
                    d.seen = Instant::now();
                    dock_peek_until = Some(Instant::now() + Duration::from_millis(1500));
                    if d.hidden {
                        bring_back(d, edge_of(&dock_data.look));
                    }
                    if let Some(before) = system::bring_front(hwnd_of(&d.win)) {
                        start_from = Some(before);
                    }
                    // Com um painel aberto o foco já é da página; pedir de novo o fecharia.
                    if !d.popped {
                        let _ = d.view.focus();
                    }
                    let _ = d.view.evaluate_script(if matches!(key, UserEvent::AskKey) { "Dock.startKey(true)" } else { "Dock.startKey()" });
                }
            }
            Event::UserEvent(UserEvent::Tell(text)) => {
                let text = serde_json::json!(text);
                // Todo recado fica nos Avisos da central; com Não perturbe, só fica lá.
                for d in &docks {
                    let _ = d.view.evaluate_script(&format!("Dock.aviso({text})"));
                }
                if dock_data.look.get("dnd").and_then(|v| v.as_bool()) == Some(true) {
                    // Não perturbe: nem a Faísca fala nem a Dock aparece.
                } else if pet.is_visible() {
                    let _ = pet_view.evaluate_script(&format!("Oficina.say({text})"));
                } else if let (true, Some(d)) = (dock_data.visible, docks.get_mut(home_dock)) {
                    dock_peek_until = Some(Instant::now() + Duration::from_secs(8));
                    d.seen = Instant::now();
                    if d.hidden && !d.covered {
                        bring_back(d, edge_of(&dock_data.look));
                    }
                    let _ = d.view.evaluate_script(&format!("Dock.say({text})"));
                }
            }
            Event::UserEvent(UserEvent::DockPainel(i, name, data)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&format!("Dock.painel({}, {data})", serde_json::json!(name)));
                }
            }
            Event::UserEvent(UserEvent::DockStart(i, json)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&format!("Dock.start({json})"));
                }
            }
            Event::UserEvent(UserEvent::DockApps(i, list)) => {
                if let Some(d) = docks.get(i) {
                    let _ = d.view.evaluate_script(&format!("Dock.picker({list})"));
                }
            }
            Event::UserEvent(UserEvent::CheckUpdate) => check_update(&pet_view, false),
            Event::UserEvent(UserEvent::TrayClick | UserEvent::Again) => open_chat(&mut chat, target, true),
            // A mente dela está em outro computador: recomeça como corpo de lá.
            Event::UserEvent(UserEvent::Found) => {
                shutdown(&mode);
                if let Ok(exe) = std::env::current_exe() {
                    let _ = Command::new(exe).arg("--reiniciar").spawn();
                }
                *flow = ControlFlow::Exit;
            }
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
                    #[cfg(windows)]
                    fit_windows(&docks, &dock_data);
                    for d in &mut docks {
                        d.hidden = false;
                        d.seen = Instant::now();
                        set_dock(d, dock_data.visible && !d.off);
                    }
                    dock_data.save(&data_dir());
                } else if id == *show_dock.id() {
                    dock_data.visible = show_dock.is_checked();
                    for d in &mut docks {
                        d.hidden = false;
                        if dock_data.visible {
                            place_dock(&d.win, &d.view, d.area, d.monitor.scale_factor(), d.size.0, d.size.1, edge_of(&dock_data.look));
                        }
                        set_dock(d, dock_data.visible && !d.off);
                    }
                    #[cfg(windows)]
                    if dock_data.visible {
                        set_taskbar_visible(false);
                        fit_windows(&docks, &dock_data);
                    } else {
                        give_back_taskbar();
                    }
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
                } else if id == *pet_bed.id() {
                    let _ = proxy.send_event(UserEvent::Dock(home_dock, "bed".into()));
                } else if id == *pet_room.id() {
                    if let Some(d) = docks.get_mut(home_dock).filter(|_| dock_data.visible) {
                        d.seen = Instant::now();
                        if d.hidden {
                            bring_back(d, edge_of(&dock_data.look));
                        }
                        #[cfg(windows)]
                        system::bring_front(hwnd_of(&d.win));
                        let _ = d.view.evaluate_script("Dock.room()");
                    }
                } else if id == *show_pet.id() {
                    // Desligada, ela fica só na casinha da Dock; ligada, sai quando quiser.
                    dock_data.pet_visible = show_pet.is_checked();
                    mascot_changed = true;
                } else if id == *pet_on.id() {
                    dock_data.pet_off = !pet_on.is_checked();
                    mascot_changed = true;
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
                    give_back_taskbar();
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
        #[cfg(windows)]
        if win_key_on != winkey::wanted(dock_data.visible, &dock_data.look) {
            win_key_on = !win_key_on;
            drop(win_key.take());
            if win_key_on {
                let p = proxy.clone();
                win_key = winkey::WinKey::start(move || {
                    let _ = p.send_event(UserEvent::WinKey);
                });
            }
        }
        #[cfg(windows)]
        if ask_key_on != winkey::ask_wanted(dock_data.visible, &dock_data.look) {
            ask_key_on = !ask_key_on;
            if let Some(m) = &hotkeys {
                let _ = if ask_key_on { m.register(ask_key) } else { m.unregister(ask_key) };
            }
        }

        if std::mem::take(&mut mascot_changed) {
            let mode = dock_data.mascot();
            dock_data.save(&data_dir());
            pet_on.set_checked(!dock_data.pet_off);
            show_pet.set_checked(dock_data.pet_visible);
            show_pet.set_enabled(!dock_data.pet_off);
            render_all(&docks, &dock_data, &dock_icons);
            let _ = pet_view.evaluate_script(&format!("Oficina.docked = {}", mode != dock::Mascot::Roams));
            pet_talking = false;
            pet_due = Instant::now();
            if mode != dock::Mascot::Roams {
                if !walker.home {
                    walker.home = true;
                    walker.dragging = false;
                    pulled = false;
                    pet_act(walk::Act::Hidden { bed: false }, &walker, &pet, &pet_view, &docks, false, &pet_hits);
                }
            } else if walker.home && pet_here {
                // Sai já, para mostrar que está ligada.
                let (floor, door) = pet_floor(&docks[home_dock], edge_of(&dock_data.look), dock_data.visible);
                if let Some(a) = door.and_then(|d| walker.come_out(d, &floor, Instant::now())) {
                    pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                }
            }
        }

        // A Faísca: passeia, anda e volta para casa. Só acorda o laço quando há
        // o que fazer (um quadro a cada 30 ms andando; senão, no próximo passeio).
        let now = Instant::now();
        let roams = dock_data.mascot() == dock::Mascot::Roams;
        // Presa na Dock ela também pode ser puxada: fica fora só até voltar.
        let active = pet_here && (roams || !walker.home);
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
                let done = if pulled {
                    // Já soltou: vale onde ela estava, não para onde o mouse foi depois.
                    let done = pull_done || (cfg!(windows) && !mouse_down());
                    if let Some(c) = pet.cursor_position().ok().filter(|_| !done) {
                        (walker.x, walker.y) = (c.x + grip.0, c.y + grip.1);
                        put_pet(&pet, &walker);
                        keep_front(&pet, &docks[home_dock].win);
                    }
                    done
                } else if cfg!(windows) {
                    !mouse_down()
                } else {
                    now.duration_since(drag_since) > Duration::from_millis(1500)
                };
                let spot = if pulled { Some((walker.x, walker.y)) } else { pet_spot(&pet, walker.scale) };
                if let Some((x, y)) = spot {
                    // Levada a outro monitor, a casa dela passa a ser a Dock de lá.
                    let there = |d: &DockWin| !d.off && d.shown && x >= d.area.0 && x < d.area.0 + d.area.2 && y >= d.area.1 && y < d.area.1 + d.area.3 + 120.0 * walker.scale;
                    if !there(&docks[home_dock]) {
                        home_dock = docks.iter().position(there).unwrap_or(home_dock);
                    }
                    // Perto da borda com a Dock escondida: ela aparece para receber.
                    let near = dock_data.visible && x > floor.left && x < floor.right && y > floor.ground - 60.0 * walker.scale;
                    if let Some(d) = docks.get_mut(home_dock).filter(|d| near && d.shown && !d.off && !d.covered) {
                        d.seen = now;
                        if d.hidden {
                            bring_back(d, edge_of(&dock_data.look));
                        }
                    }
                    let over = !done && walker.over_dock(x, y, door, &floor);
                    if over != over_dock {
                        over_dock = over;
                        for d in &docks {
                            let _ = d.view.evaluate_script(&format!("Dock.nest({over})"));
                        }
                    }
                    if done {
                        (pulled, pull_done) = (false, false);
                        let _ = pet_view.evaluate_script("Oficina.held(false)");
                        let act = walker.dropped(x, y, door, &floor, roams, now);
                        if act.is_none() && !roams && door.is_none() {
                            // Presa a uma Dock de lado, sem chão para voltar andando.
                            walker.home = true;
                            pet_act(walk::Act::Hidden { bed: false }, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                        } else if let Some(a) = act {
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
                if let Some(a) = walker.wander(now, door, &floor, pet_restless, pet_sleeping, quiet || !roams) {
                    pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                    // De vez em quando o passeio tem destino: um ícone da Dock.
                    if matches!(a, walk::Act::Walk { .. }) && walker.curious() {
                        let _ = docks[home_dock].view.evaluate_script("Dock.visitAny()");
                    }
                }
                if let Some(a) = walker.step(dt, &floor, now) {
                    pet_act(a, &walker, &pet, &pet_view, &docks, true, &pet_hits);
                }
                if !walker.home {
                    if (walker.x, walker.y) != was {
                        put_pet(&pet, &walker);
                    }
                    if !docks[home_dock].popped {
                        keep_front(&pet, &docks[home_dock].win);
                    }
                }
            }
            // Caindo ou subindo para o chão: mais um quadro.
            let settling = !walker.home && (floor.at(walker.x, walker.half) - walker.y).abs() > 0.5;
            pet_due = if pulled {
                now + Duration::from_millis(12)
            } else if settling {
                now + Duration::from_millis(30)
            } else {
                walker.wake_at(now)
            };
        } else if !active || now.duration_since(walk_last) > Duration::from_millis(200) {
            walk_last = now;
        }
        if let (true, ControlFlow::WaitUntil(t)) = (active, *flow) {
            *flow = ControlFlow::WaitUntil(t.min(pet_due.max(now)));
        }
    });
}

fn http_auth(host: &str, port: u16, path: &str, token: &str) -> Option<u16> {
    http_post(host, port, path, token, "{}")
}

/// Conta à mente da Faísca o que aconteceu (só quando ela mora neste computador).
/// Vai só para o core local: nomes de apps e tempo parado, nunca título de janela.
fn tell_mind(mode: &Mode, events: serde_json::Value) {
    if let Mode::Home { token } = mode {
        let token = token.clone();
        std::thread::spawn(move || {
            let _ = http_post("127.0.0.1", MAIN_PORT, "/v1/mind/events", &token, &events.to_string());
        });
    }
}

fn http_post(host: &str, port: u16, path: &str, token: &str, body: &str) -> Option<u16> {
    let addr = (host, port).to_socket_addrs().ok()?.next()?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok()?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    out.split_whitespace().nth(1)?.parse().ok()
}

/// O idioma escolhido nos Ajustes (só quando a mente mora aqui; num corpo, o do sistema).
fn settings_language(mode: &Mode) -> String {
    let Mode::Home { token } = mode else { return String::new() };
    let Some(out) = http_get_auth(MAIN_PORT, "/v1/settings", token) else { return String::new() };
    let body = out.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
    serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v["language"].as_str().map(String::from)).unwrap_or_default()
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
    fn nucleo_caido_volta_mas_config_errada_nao() {
        assert!(core_retry(1, 0));
        assert!(core_retry(-1, 4));
        assert!(!core_retry(1, 5), "5 quedas em 10 minutos: para de tentar");
        assert!(!core_retry(CORE_BAD_CONFIG, 0), "config inválida: reiniciar não resolve");
    }

    #[test]
    fn ilha_sabe_da_tela_cheia() {
        assert_eq!(ilha_focus_js(true), "window.Ilha && Ilha.focus && Ilha.focus(true)");
        assert_eq!(ilha_focus_js(false), "window.Ilha && Ilha.focus && Ilha.focus(false)");
    }

    #[test]
    fn ilha_nasce_so_com_agente_ativo() {
        assert!(agents_active(r#"data: {"kind":"agent","agent":{"id":"a1","estado":"trabalhando"}}"#));
        assert!(agents_active(r#"[{"id":"faisca","estado":"ocioso"},{"id":"a1","estado":"aguardando_aprovacao"}]"#));
        assert!(agents_active(r#"{"estado":"falhou","falhas_seguidas":1,"avisar":true}"#));
        // Falha repetida (regra de fadiga) e quem só terminou não acordam a ilha.
        assert!(!agents_active(r#"{"estado":"falhou","falhas_seguidas":3,"avisar":false}"#));
        assert!(!agents_active(r#"[{"id":"faisca","estado":"ocioso"},{"id":"a1","estado":"concluido"}]"#));
    }

    #[test]
    fn a_propria_oficina_se_reconhece_pelo_endereco() {
        // Sem o nome na resposta, o app se achava na rede e reiniciava ao abrir.
        let mine = own_ips();
        let route = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect(("192.0.2.1", 9)).and(s.local_addr()));
        if let Ok(a) = route {
            assert!(mine.contains(&a.ip()), "{mine:?} sem {a}");
        }
    }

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
        let live = dock_live(&d, &sample, &mut targets, &|_| true);
        assert!(live["cpu"].is_null() && live["mem"].is_null());
        d.look = serde_json::json!({ "widgets": [["relogio", "sistema"]] });
        assert_eq!(dock_live(&d, &sample, &mut targets, &|_| true)["cpu"], 23.0);
        // Sem lista salva, a página usa a padrão, que tem o Sistema.
        d.look = serde_json::Value::Null;
        assert_eq!(dock_live(&d, &sample, &mut targets, &|_| true)["mem"], 61.0);
    }

    #[test]
    fn rede_so_vai_com_o_widget_rede() {
        let sample = system::Sample { net: Some((1500.4, 220.6)), ..Default::default() };
        let mut targets = std::collections::HashMap::new();
        let mut d = dock::Dock { look: serde_json::json!({ "widgets": ["relogio"] }), ..Default::default() };
        assert!(dock_live(&d, &sample, &mut targets, &|_| true)["net"].is_null());
        d.look = serde_json::json!({ "widgets": ["relogio", ["rede", "agua"]] });
        assert_eq!(dock_live(&d, &sample, &mut targets, &|_| true)["net"], serde_json::json!({"down": 1500.0, "up": 221.0}));
        assert!(!has_widget(&serde_json::Value::Null, "rede"));
    }

    #[test]
    fn ocultar_em_quais_monitores() {
        assert!(hides_on("", true) && hides_on("", false));
        assert!(hides_on("principal", true) && !hides_on("principal", false));
        assert!(!hides_on("outros", true) && hides_on("outros", false));
    }

    #[test]
    fn janela_que_encosta_na_barra() {
        let bar = (400.0, 1000.0, 1500.0, 1080.0);
        assert!(overlaps([0, 0, 1920, 1040], bar), "janela que desce até a barra");
        assert!(!overlaps([0, 0, 1920, 990], bar), "acima da barra");
        assert!(!overlaps([0; 4], bar), "minimizada");
        assert!(!overlaps([1600, 900, 1900, 1080], bar), "ao lado");
        let w = |monitor, rect| system::Win { exe: String::new(), path: String::new(), hwnd: 0, front: false, monitor, rect };
        assert!(window_over(&[w(1, [0, 0, 1920, 1040])], 1, bar));
        assert!(!window_over(&[w(2, [0, 0, 1920, 1040])], 1, bar), "outro monitor");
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
