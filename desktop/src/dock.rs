//! A Dock da Faísca no Windows (e no Linux): ambientes com apps fixados,
//! os ícones de verdade de cada programa e a casinha dela no fim da barra.
//! O estado fica em `dock.json`, na pasta de dados da Oficina.

use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct App {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Env {
    pub name: String,
    pub apps: Vec<App>,
    /// Cor do ambiente na barra (a bolinha ao lado do nome).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Tema próprio do ambiente; sem ele, vale o tema da Dock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Widgets próprios do ambiente (a mesma forma de `look.widgets`); sem eles, valem os da Dock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widgets: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub envs: Vec<Env>,
    pub active: usize,
    pub visible: bool,
    /// Some quando o mouse sai e volta ao encostar na borda de baixo, como no Mac.
    pub autohide: bool,
    /// Aparência e widgets, do jeito que a página da Dock escreve (tema,
    /// tamanho, efeitos, widgets, cidade do clima, nota). Quem entende os
    /// campos é a página; aqui só guardamos.
    pub look: serde_json::Value,
    /// Última vez que a pilha de Downloads foi aberta (segundos desde 1970):
    /// o que chegou depois conta como novo.
    pub downloads_seen: u64,
    /// A Faísca aparece na tela (desligada, ela só mora na casinha da Dock e na bandeja).
    pub pet_visible: bool,
    /// Sem mascote: nem na tela, nem na casinha da Dock. Conversar continua valendo.
    pub pet_off: bool,
    /// Apps fechados há pouco que não estão fixados (a seção de recentes, como no macOS).
    pub recent: Vec<crate::marks::Recent>,
}

/// Onde a Faísca vive: passeando, só na casinha da Dock ou em lugar nenhum.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mascot {
    Roams,
    Docked,
    Off,
}

impl Mascot {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "passeia" => Self::Roams,
            "dock" => Self::Docked,
            "desligada" => Self::Off,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Roams => "passeia",
            Self::Docked => "dock",
            Self::Off => "desligada",
        }
    }
}

impl Dock {
    pub fn mascot(&self) -> Mascot {
        match (self.pet_off, self.pet_visible) {
            (true, _) => Mascot::Off,
            (_, true) => Mascot::Roams,
            _ => Mascot::Docked,
        }
    }

    /// Desligar não mexe em `pet_visible`: ligada de novo pela bandeja, ela
    /// volta a passear ou a ficar na Dock, como estava.
    pub fn set_mascot(&mut self, m: Mascot) {
        self.pet_off = m == Mascot::Off;
        if m != Mascot::Off {
            self.pet_visible = m == Mascot::Roams;
        }
    }
}

impl Default for Dock {
    fn default() -> Self {
        Self { envs: Vec::new(), active: 0, visible: true, autohide: false, look: serde_json::Value::Null, downloads_seen: 0, pet_visible: true, pet_off: false, recent: Vec::new() }
    }
}

/// Aparência guardada só se for um objeto de tamanho razoável: a página manda
/// o estado inteiro a cada mudança (ícones próprios incluídos, ~10 KB cada).
pub fn valid_look(v: &serde_json::Value) -> bool {
    v.is_object() && v.to_string().len() <= 1024 * 1024
}

fn file(dir: &Path) -> PathBuf {
    dir.join("dock.json")
}

/// Uma cópia por dia do `dock.json` em `copias/`, as 14 mais novas. O nome é o
/// dia (dias desde 1970), para a página escrever a data no idioma dela.
pub fn backup(dir: &Path) {
    let Ok(bytes) = fs::read(file(dir)) else { return };
    if serde_json::from_slice::<Dock>(&bytes).map(|d| d.envs.is_empty()).unwrap_or(true) {
        return;
    }
    let copies = dir.join("copias");
    let today = crate::system::now() / 86_400;
    let _ = fs::create_dir_all(&copies);
    let _ = fs::write(copies.join(format!("dock-{today}.json")), &bytes);
    for old in backups(dir).into_iter().skip(14) {
        let _ = fs::remove_file(copies.join(format!("dock-{old}.json")));
    }
}

/// Os dias que têm cópia, do mais novo para o mais velho.
pub fn backups(dir: &Path) -> Vec<u64> {
    let mut days: Vec<u64> = fs::read_dir(dir.join("copias"))
        .map(|r| r.flatten().filter_map(|e| e.file_name().to_str()?.strip_prefix("dock-")?.strip_suffix(".json")?.parse().ok()).collect())
        .unwrap_or_default();
    days.sort_unstable_by(|a, b| b.cmp(a));
    days
}

/// Lê uma Dock guardada (cópia do dia ou arquivo importado); só serve se tiver ambientes.
pub fn parse(bytes: &[u8]) -> Option<Dock> {
    serde_json::from_slice::<Dock>(bytes).ok().filter(|d| !d.envs.is_empty() && (d.look.is_null() || valid_look(&d.look)))
}

pub fn restore(dir: &Path, day: u64) -> Option<Dock> {
    parse(&fs::read(dir.join("copias").join(format!("dock-{day}.json"))).ok()?)
}

impl Dock {
    /// Abre a Dock salva; na primeira vez monta Trabalho e Pessoal com o que achar.
    pub fn open(dir: &Path) -> Self {
        if let Some(d) = fs::read(file(dir)).ok().and_then(|b| serde_json::from_slice::<Dock>(&b).ok()) {
            if !d.envs.is_empty() {
                return d;
            }
        }
        let all = installed();
        let pick = |names: &[&str]| -> Vec<App> {
            names.iter().filter_map(|n| all.iter().find(|a| a.name.to_lowercase().contains(n)).cloned()).collect()
        };
        let mut work = pick(&["terminal", "visual studio code", "explorador", "explorer", "chrome", "edge", "outlook", "teams"]);
        work.dedup_by(|a, b| a.path == b.path);
        let mut home = pick(&["spotify", "whatsapp", "discord", "chrome", "edge", "firefox", "fotos", "photos"]);
        home.dedup_by(|a, b| a.path == b.path);
        Dock {
            envs: vec![
                Env { name: crate::lang::tr("Trabalho").into(), apps: work, color: Some("#0a84ff".into()), theme: None, widgets: None },
                Env { name: crate::lang::tr("Pessoal").into(), apps: home, color: Some("#ff375f".into()), theme: None, widgets: None },
            ],
            downloads_seen: crate::system::now(),
            // A página mostra o tour da primeira vez e apaga a marca.
            look: serde_json::json!({ "tour": true }),
            ..Dock::default()
        }
    }

    pub fn save(&self, dir: &Path) {
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(file(dir), serde_json::to_vec_pretty(self).unwrap_or_default());
    }

    pub fn current(&self) -> Option<&Env> {
        self.envs.get(self.active)
    }

    pub fn add(&mut self, app: App) {
        let active = self.active;
        if let Some(e) = self.envs.get_mut(active) {
            if !e.apps.iter().any(|a| a.path == app.path) {
                e.apps.push(app);
            }
        }
    }

    pub fn remove(&mut self, path: &str) {
        let active = self.active;
        if let Some(e) = self.envs.get_mut(active) {
            e.apps.retain(|a| a.path != path);
        }
    }

    pub fn switch(&mut self, i: usize) {
        if i < self.envs.len() {
            self.active = i;
        }
    }

    /// Arrastar um app para outra posição do mesmo ambiente.
    pub fn move_app(&mut self, from: usize, to: usize) {
        let active = self.active;
        if let Some(e) = self.envs.get_mut(active).filter(|e| from < e.apps.len()) {
            let app = e.apps.remove(from);
            e.apps.insert(to.min(e.apps.len()), app);
        }
    }

    /// Manda o app do ambiente atual para outro.
    pub fn send(&mut self, to: usize, path: &str) {
        let Some(app) = self.current().and_then(|e| e.apps.iter().find(|a| a.path == path).cloned()) else { return };
        if to >= self.envs.len() || to == self.active {
            return;
        }
        self.remove(path);
        if !self.envs[to].apps.iter().any(|a| a.path == path) {
            self.envs[to].apps.push(app);
        }
    }

    pub fn add_env(&mut self, name: &str) {
        let name = clean_name(name).unwrap_or_else(|| crate::lang::tr("Novo ambiente").into());
        self.envs.push(Env { name, apps: Vec::new(), color: None, theme: None, widgets: None });
        self.active = self.envs.len() - 1;
    }

    pub fn rename_env(&mut self, i: usize, name: &str) {
        if let (Some(e), Some(n)) = (self.envs.get_mut(i), clean_name(name)) {
            e.name = n;
        }
    }

    /// Apaga um ambiente; o último fica.
    pub fn delete_env(&mut self, i: usize) {
        if self.envs.len() > 1 && i < self.envs.len() {
            self.envs.remove(i);
            if self.active >= i && self.active > 0 {
                self.active -= 1;
            }
        }
    }

    /// Tema próprio de um ambiente; vazio volta ao tema da Dock.
    pub fn theme_env(&mut self, i: usize, theme: &str) {
        let ok = theme.len() <= 20 && theme.chars().all(|c| c.is_ascii_lowercase() || c == '-');
        if let (Some(e), true) = (self.envs.get_mut(i), ok) {
            e.theme = (!theme.is_empty()).then(|| theme.to_string());
        }
    }

    /// Widgets só deste ambiente: uma lista como `look.widgets`, ou "null" para voltar aos da Dock.
    pub fn widgets_env(&mut self, i: usize, json: &str) {
        let v = serde_json::from_str::<serde_json::Value>(json).ok().filter(|v| v.is_array() && v.to_string().len() <= 4096);
        if let Some(e) = self.envs.get_mut(i) {
            e.widgets = v;
        }
    }

    /// A aparência com os widgets de todos os ambientes juntos: decide o que
    /// medir (rede, teclado, música, bandeja) sem esperar a troca de ambiente.
    pub fn widgets_look(&self) -> serde_json::Value {
        let mut look = self.look.clone();
        let extra: Vec<serde_json::Value> = self.envs.iter().filter_map(|e| e.widgets.as_ref()?.as_array().cloned()).flatten().collect();
        if !extra.is_empty() && let Some(obj) = look.as_object_mut() {
            let mut all = obj.get("widgets").and_then(|w| w.as_array()).cloned().unwrap_or_default();
            all.extend(extra);
            obj.insert("widgets".into(), serde_json::Value::Array(all));
        }
        look
    }

    pub fn color_env(&mut self, i: usize, color: &str) {
        let ok = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
        if let (Some(e), true) = (self.envs.get_mut(i), ok) {
            e.color = Some(color.to_string());
        }
    }
}

fn clean_name(name: &str) -> Option<String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    (!n.is_empty()).then_some(n)
}

// MARK: Para onde um atalho aponta

/// O executável de um app fixado, em minúsculas, para saber se ele está
/// aberto: o destino do atalho .lnk (Windows) ou o comando do .desktop (Linux).
pub fn target(path: &str) -> Option<String> {
    if path.starts_with(crate::start::STORE) {
        return crate::start::family(path);
    }
    let p = Path::new(path);
    match p.extension().and_then(|x| x.to_str()).map(|x| x.to_lowercase()).as_deref() {
        Some("lnk") => lnk_target(&fs::read(p).ok()?).map(|t| expand_env(&t).to_lowercase()),
        Some("exe") => Some(path.to_lowercase()),
        Some("desktop") => {
            let text = fs::read_to_string(p).ok()?;
            let exec = text.lines().find_map(|l| l.strip_prefix("Exec="))?;
            crate::linux::pure::exec_program(exec)
        }
        _ => None,
    }
}

pub(crate) fn u16_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}
pub(crate) fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}
pub(crate) fn cstr(b: &[u8], i: usize) -> Option<String> {
    let rest = b.get(i..)?;
    let end = rest.iter().position(|&c| c == 0)?;
    Some(rest[..end].iter().map(|&c| c as char).collect())
}
pub(crate) fn wstr(b: &[u8], i: usize) -> Option<String> {
    let rest = b.get(i..)?;
    let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    Some(String::from_utf16_lossy(&units))
}

/// Lê o formato Shell Link ([MS-SHLLINK]): o caminho local do LinkInfo ou, se
/// não houver, o bloco de variáveis de ambiente ("%ProgramFiles%\...").
pub fn lnk_target(b: &[u8]) -> Option<String> {
    if u32_at(b, 0)? != 0x4C {
        return None;
    }
    let flags = u32_at(b, 0x14)?;
    let unicode = flags & 0x80 != 0;
    let mut i = 0x4C;
    if flags & 0x1 != 0 {
        i += 2 + u16_at(b, i)?;
    }
    let mut local = None;
    if flags & 0x2 != 0 {
        let size = u32_at(b, i)?;
        let header = u32_at(b, i + 4)?;
        let info_flags = u32_at(b, i + 8)?;
        if info_flags & 1 != 0 {
            let base = if header >= 0x24 { u32_at(b, i + 28).filter(|&o| o > 0).and_then(|o| wstr(b, i + o)) } else { None }
                .or_else(|| cstr(b, i + u32_at(b, i + 16)?));
            let suffix = if header >= 0x24 { u32_at(b, i + 32).filter(|&o| o > 0).and_then(|o| wstr(b, i + o)) } else { None }
                .or_else(|| cstr(b, i + u32_at(b, i + 24)?))
                .unwrap_or_default();
            local = base.filter(|s| !s.is_empty()).map(|s| s + &suffix);
        }
        i += size;
    }
    if local.is_some() {
        return local;
    }
    // StringData: nome, caminho relativo, pasta, argumentos, ícone.
    for bit in [0x4, 0x8, 0x10, 0x20, 0x40] {
        if flags & bit != 0 {
            let n = u16_at(b, i)?;
            i += 2 + if unicode { n * 2 } else { n };
        }
    }
    // ExtraData: procura o bloco de ambiente (assinatura 0xA0000001).
    while let Some(size) = u32_at(b, i) {
        if size < 8 {
            break;
        }
        if u32_at(b, i + 4)? == 0xA000_0001 {
            return wstr(b, i + 8 + 260).filter(|s| !s.is_empty()).or_else(|| cstr(b, i + 8));
        }
        i += size;
    }
    None
}

/// Troca %VARIAVEL% pelo valor dela.
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) => {
                let name = &after[..b];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[b + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Programas instalados: atalhos do Menu Iniciar (Windows) ou .desktop (Linux).
pub fn installed() -> Vec<App> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        if let Some(p) = std::env::var_os("ProgramData") {
            roots.push(PathBuf::from(p).join("Microsoft/Windows/Start Menu/Programs"));
        }
        if let Some(p) = std::env::var_os("APPDATA") {
            roots.push(PathBuf::from(p).join("Microsoft/Windows/Start Menu/Programs"));
        }
    } else {
        roots.push(PathBuf::from("/usr/share/applications"));
        if let Some(h) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(h).join(".local/share/applications"));
        }
    }
    let ext = if cfg!(windows) { "lnk" } else { "desktop" };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for r in roots {
        walk(&r, ext, 0, &mut out, &mut seen);
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

fn walk(dir: &Path, ext: &str, depth: usize, out: &mut Vec<App>, seen: &mut HashSet<String>) {
    if depth > 3 {
        return;
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, ext, depth + 1, out, seen);
            continue;
        }
        if p.extension().and_then(|x| x.to_str()) != Some(ext) {
            continue;
        }
        let name = if ext == "desktop" { desktop_name(&p) } else { p.file_stem().map(|s| s.to_string_lossy().into_owned()) };
        let Some(name) = name else { continue };
        let lower = name.to_lowercase();
        // Desinstaladores e ajudas não são apps de uso.
        if ["uninstall", "desinstalar", "readme", "leia-me", "help", "ajuda", "website"].iter().any(|w| lower.contains(w)) {
            continue;
        }
        if seen.insert(lower) {
            out.push(App { name, path: p.to_string_lossy().into_owned() });
        }
    }
}

fn desktop_name(p: &Path) -> Option<String> {
    let text = fs::read_to_string(p).ok()?;
    if text.lines().any(|l| l.trim() == "NoDisplay=true") {
        return None;
    }
    text.lines().find_map(|l| l.strip_prefix("Name=")).map(|s| s.trim().to_string())
}

/// Abre o app como se fosse clicado no Menu Iniciar.
pub fn launch(path: &str) {
    #[cfg(windows)]
    {
        if path.starts_with(crate::start::STORE) {
            return crate::system::open_path(path);
        }
        // Direto pelo Shell, sem passar pelo `cmd`: abre antes. Em outra thread,
        // porque um atalho pode demorar a ser resolvido.
        let path = path.replace('/', "\\");
        std::thread::spawn(move || {
            com_init();
            crate::system::open_path(&path);
        });
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("gtk-launch").arg(Path::new(path).file_stem().unwrap_or_default()).spawn();
    }
}

// MARK: Ícones

/// Liga o COM nesta thread. Sem ele, o Explorer não lê atalhos .lnk e os apps
/// fixados ficam sem ícone (os abertos, que são .exe, funcionam mesmo assim).
#[cfg(windows)]
pub fn com_init() {
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    // SAFETY: chamada única por thread, sem reservado; o COM fica ligado até a thread acabar.
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    }
}

#[cfg(not(windows))]
pub fn com_init() {}

/// Algum monitor usa escala alta (150%, 200%…): os ícones vão inteiros, em 256.
pub static BIG_ICONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// O ícone do programa em PNG: o "jumbo" do Explorer, reduzido pela metade
/// (128×128 sobram para a Dock ampliada) ou inteiro com `BIG_ICONS`. Programa
/// antigo sem ícone grande cai para o de 48.
#[cfg(windows)]
pub fn icon_png(path: &str) -> Option<Vec<u8>> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::UI::{
        Controls::{ILD_TRANSPARENT, ImageList_GetIcon, ImageList_GetIconSize},
        Shell::{SHFILEINFOW, SHGFI_PIDL, SHGFI_SYSICONINDEX, SHGetFileInfoW, SHGetImageList, SHParseDisplayName, SHIL_EXTRALARGE, SHIL_JUMBO},
        WindowsAndMessaging::DestroyIcon,
    };
    const IID_IIMAGELIST: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x46eb5926_582e_4017_9fdf_e8998daa0950);
    // O Shell não aceita "/" no caminho (os atalhos do Menu Iniciar vêm assim).
    let wide: Vec<u16> = path.replace('/', "\\").encode_utf16().chain(Some(0)).collect();
    // SAFETY: estruturas zeradas com tamanhos informados; a lista de imagens do
    // sistema é compartilhada (não se libera) e o ícone tirado dela é destruído.
    unsafe {
        let mut info: SHFILEINFOW = zeroed();
        let size = size_of::<SHFILEINFOW>() as u32;
        let found = if path.starts_with(crate::start::STORE) {
            // App da Loja não tem arquivo: o ícone sai do item na pasta de apps.
            let mut item = std::ptr::null_mut();
            if SHParseDisplayName(wide.as_ptr(), std::ptr::null_mut(), &mut item, 0, std::ptr::null_mut()) < 0 {
                return None;
            }
            let r = SHGetFileInfoW(item as _, 0, &mut info, size, SHGFI_SYSICONINDEX | SHGFI_PIDL);
            windows_sys::Win32::System::Com::CoTaskMemFree(item as _);
            r
        } else {
            SHGetFileInfoW(wide.as_ptr(), 0, &mut info, size, SHGFI_SYSICONINDEX)
        };
        if found == 0 {
            return None;
        }
        for list in [SHIL_JUMBO, SHIL_EXTRALARGE] {
            let mut ptr = std::ptr::null_mut();
            if SHGetImageList(list as i32, &IID_IIMAGELIST, &mut ptr) != 0 || ptr.is_null() {
                continue;
            }
            let himl = ptr as isize;
            let (mut w, mut h) = (0, 0);
            ImageList_GetIconSize(himl, &mut w, &mut h);
            let icon = ImageList_GetIcon(himl, info.iIcon, ILD_TRANSPARENT);
            if icon.is_null() || w <= 0 || w != h {
                continue;
            }
            let px = icon_rgba(icon, w as u32);
            DestroyIcon(icon);
            let Some(px) = px else { continue };
            let n = w as u32;
            // Ícone pequeno desenhado no canto do jumbo: usa o de 48.
            if list == SHIL_JUMBO && only_corner(&px, n, 48) {
                continue;
            }
            let (px, n) = if n >= 256 && !BIG_ICONS.load(std::sync::atomic::Ordering::Relaxed) { (half(&px, n), n / 2) } else { (px, n) };
            return Some(png(n, n, &px));
        }
        None
    }
}

/// Um ícone qualquer (o de um programa na bandeja, por exemplo) em PNG, no tamanho dele.
#[cfg(windows)]
pub fn hicon_png(icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<Vec<u8>> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::{
        Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW},
        UI::WindowsAndMessaging::{GetIconInfo, ICONINFO},
    };
    // SAFETY: ícone de outro processo, mas alças de ícone valem na sessão toda;
    // os bitmaps de GetIconInfo são liberados aqui.
    unsafe {
        let mut ii: ICONINFO = zeroed();
        if icon.is_null() || GetIconInfo(icon, &mut ii) == 0 {
            return None;
        }
        let mut bm: BITMAP = zeroed();
        let got = GetObjectW(if ii.hbmColor.is_null() { ii.hbmMask } else { ii.hbmColor }, size_of::<BITMAP>() as i32, (&mut bm as *mut BITMAP).cast());
        DeleteObject(ii.hbmColor);
        DeleteObject(ii.hbmMask);
        let n = bm.bmWidth;
        if got == 0 || ii.hbmColor.is_null() || n <= 0 || n > 256 || bm.bmHeight != n {
            return None;
        }
        let px = icon_rgba(icon, n as u32)?;
        Some(png(n as u32, n as u32, &px))
    }
}

/// Os pixels RGBA de um ícone quadrado de `n` pixels.
#[cfg(windows)]
unsafe fn icon_rgba(icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON, n: u32) -> Option<Vec<u8>> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::{
        Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits},
        UI::WindowsAndMessaging::{GetIconInfo, ICONINFO},
    };
    // SAFETY: quem chama garante um HICON válido; os bitmaps de GetIconInfo são
    // liberados aqui.
    unsafe {
        let mut ii: ICONINFO = zeroed();
        if GetIconInfo(icon, &mut ii) == 0 {
            return None;
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = n as i32;
        bmi.bmiHeader.biHeight = -(n as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut px = vec![0u8; (n * n * 4) as usize];
        let rows = GetDIBits(dc, ii.hbmColor, 0, n, px.as_mut_ptr().cast(), &mut bmi, DIB_RGB_COLORS);
        DeleteDC(dc);
        DeleteObject(ii.hbmColor);
        DeleteObject(ii.hbmMask);
        if rows == 0 {
            return None;
        }
        // BGRA → RGBA; ícone antigo sem alfa fica opaco.
        let opaque = px.chunks(4).all(|c| c[3] == 0);
        for c in px.chunks_mut(4) {
            c.swap(0, 2);
            if opaque {
                c[3] = 255;
            }
        }
        Some(px)
    }
}

/// Só o canto de cima à esquerda (até `k` pixels) tem desenho.
pub fn only_corner(px: &[u8], n: u32, k: u32) -> bool {
    (0..n).all(|y| (0..n).all(|x| (x < k && y < k) || px[((y * n + x) * 4 + 3) as usize] == 0))
}

/// Reduz pela metade, média de cada 2×2 (com peso do alfa, sem halo escuro).
pub fn half(px: &[u8], n: u32) -> Vec<u8> {
    let m = n / 2;
    let mut out = vec![0u8; (m * m * 4) as usize];
    for y in 0..m {
        for x in 0..m {
            let mut acc = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = (((2 * y + dy) * n + 2 * x + dx) * 4) as usize;
                let a = px[i + 3] as u32;
                for c in 0..3 {
                    acc[c] += px[i + c] as u32 * a;
                }
                acc[3] += a;
            }
            let o = ((y * m + x) * 4) as usize;
            for c in 0..3 {
                out[o + c] = acc[c].checked_div(acc[3]).unwrap_or(0) as u8;
            }
            out[o + 3] = (acc[3] / 4) as u8;
        }
    }
    out
}

/// Miniatura de uma foto (as capturas de tela do widget Captura), em PNG.
pub fn thumb_png(path: &str) -> Option<Vec<u8>> {
    #[cfg(windows)]
    return crate::wall::thumb(std::path::Path::new(path), 220).map(|(png, ..)| png);
    #[cfg(target_os = "linux")]
    return crate::linux::thumb_png(path, 220);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        None
    }
}

#[cfg(not(windows))]
pub fn icon_png(path: &str) -> Option<Vec<u8>> {
    #[cfg(target_os = "linux")]
    return crate::linux::icon_png(path);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        None
    }
}

/// PNG com compressão simples (ver `deflate`). Um ícone de 128 px ia com 64 KB e
/// vai com uns 10 KB: menos memória no app e na Dock, que guardam os ícones em
/// base64, e menos espaço no cache em disco.
pub fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for b in data {
            c ^= *b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((w * h * 4 + h) as usize);
    for row in rgba.chunks((w * 4) as usize) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + *x as u32) % 65521;
        b = (b + a) % 65521;
    }
    let mut z = vec![0x78, 0x01];
    deflate(&raw, &mut z);
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Deflate num bloco só, com os códigos fixos (sem tabela própria) e repetições
/// achadas por um hash de 3 bytes. Comprime menos que o zlib, mas as margens
/// transparentes dos ícones, que são a maior parte, viram quase nada.
fn deflate(data: &[u8], out: &mut Vec<u8>) {
    const LEN_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
    const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
    const DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
    const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
    struct Bits<'a> {
        out: &'a mut Vec<u8>,
        acc: u32,
        n: u32,
    }
    impl Bits<'_> {
        fn put(&mut self, v: u32, n: u32) {
            self.acc |= v << self.n;
            self.n += n;
            while self.n >= 8 {
                self.out.push(self.acc as u8);
                self.acc >>= 8;
                self.n -= 8;
            }
        }
        /// Os códigos de Huffman vão do bit mais alto para o mais baixo.
        fn code(&mut self, code: u32, n: u32) {
            self.put(code.reverse_bits() >> (32 - n), n);
        }
        fn symbol(&mut self, s: u32) {
            match s {
                0..=143 => self.code(0x30 + s, 8),
                144..=255 => self.code(0x190 + s - 144, 9),
                256..=279 => self.code(s - 256, 7),
                _ => self.code(0xC0 + s - 280, 8),
            }
        }
    }
    let mut bits = Bits { out, acc: 0, n: 0 };
    bits.put(1, 1); // último bloco
    bits.put(1, 2); // códigos fixos
    const WINDOW: usize = 32_768;
    let mut head = vec![usize::MAX; 1 << 15];
    let key = |i: usize| ((data[i] as usize) << 10 ^ (data[i + 1] as usize) << 5 ^ data[i + 2] as usize) & 0x7fff;
    let mut i = 0;
    while i < data.len() {
        let mut best = 0;
        let mut dist = 0;
        if i + 3 <= data.len() {
            let k = key(i);
            let at = head[k];
            head[k] = i;
            if at != usize::MAX && i - at <= WINDOW {
                let max = (data.len() - i).min(258);
                let n = (0..max).take_while(|&j| data[at + j] == data[i + j]).count();
                if n >= 3 {
                    (best, dist) = (n, i - at);
                }
            }
        }
        if best == 0 {
            bits.symbol(data[i] as u32);
            i += 1;
            continue;
        }
        let l = LEN_BASE.iter().rposition(|&b| b as usize <= best).unwrap_or(0);
        bits.symbol(257 + l as u32);
        bits.put((best - LEN_BASE[l] as usize) as u32, LEN_EXTRA[l] as u32);
        let d = DIST_BASE.iter().rposition(|&b| b as usize <= dist).unwrap_or(0);
        bits.code(d as u32, 5);
        bits.put((dist - DIST_BASE[d] as usize) as u32, DIST_EXTRA[d] as u32);
        // As posições de dentro da repetição também entram no hash.
        for j in i + 1..(i + best).min(data.len().saturating_sub(2)) {
            head[key(j)] = j;
        }
        i += best;
    }
    bits.symbol(256);
    bits.put(0, 7);
}

/// Um PNG das versões antigas, sem compressão, refeito com compressão. `None`
/// se ele já está comprimido ou não é um PNG deste app.
pub fn repack(png_bytes: &[u8]) -> Option<Vec<u8>> {
    let ihdr = png_bytes.get(8..33).filter(|c| &c[4..8] == b"IHDR")?;
    let (w, h) = (u32::from_be_bytes(ihdr[8..12].try_into().ok()?), u32::from_be_bytes(ihdr[12..16].try_into().ok()?));
    if ihdr[16..21] != [8, 6, 0, 0, 0] || w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let len = u32::from_be_bytes(png_bytes.get(33..37)?.try_into().ok()?) as usize;
    let z = png_bytes.get(41..41 + len).filter(|_| &png_bytes[37..41] == b"IDAT")?;
    if z.get(..2)? != [0x78, 0x01] {
        return None;
    }
    let mut raw = Vec::new();
    let mut at = 2;
    loop {
        let head = *z.get(at)?;
        if head & 0b110 != 0 {
            return None; // já comprimido
        }
        let n = u16::from_le_bytes(z.get(at + 1..at + 3)?.try_into().ok()?) as usize;
        raw.extend_from_slice(z.get(at + 5..at + 5 + n)?);
        at += 5 + n;
        if head & 1 == 1 {
            break;
        }
    }
    let row = w as usize * 4 + 1;
    if raw.len() != row * h as usize || raw.iter().step_by(row).any(|&f| f != 0) {
        return None;
    }
    let rgba: Vec<u8> = raw.chunks(row).flat_map(|r| r[1..].iter().copied()).collect();
    Some(png(w, h, &rgba))
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tour_so_na_primeira_vez() {
        // Pasta própria, nunca a pasta de dados de verdade.
        let dir = std::env::temp_dir().join(format!("oficina-tour-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut d = Dock::open(&dir);
        assert_eq!(d.look["tour"], true, "instalação nova mostra o tour");
        d.look = serde_json::json!({ "size": 48 });
        d.save(&dir);
        assert!(Dock::open(&dir).look.get("tour").is_none(), "depois de visto, não volta");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn copias_de_seguranca() {
        // Pasta própria, nunca a pasta de dados de verdade.
        let dir = std::env::temp_dir().join(format!("oficina-copias-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        backup(&dir);
        assert!(backups(&dir).is_empty(), "sem dock.json não há cópia");
        let d = Dock { envs: vec![Env { name: "Trabalho".into(), apps: Vec::new(), color: None, theme: None, widgets: None }], ..Dock::default() };
        d.save(&dir);
        backup(&dir);
        let days = backups(&dir);
        assert_eq!(days, vec![crate::system::now() / 86_400]);
        assert_eq!(restore(&dir, days[0]).map(|r| r.envs.len()), Some(1));
        assert!(parse(b"{\"envs\": []}").is_none(), "sem ambientes não serve");
        assert!(parse(b"nada").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn png_valido() {
        let p = png(2, 2, &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 0]);
        assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&p[12..16], b"IHDR");
        assert_eq!(&p[p.len() - 8..p.len() - 4], b"IEND");
    }

    /// Lê o deflate de volta (só blocos "stored" e de códigos fixos), para conferir.
    fn inflate(z: &[u8]) -> Vec<u8> {
        let mut pos = 0usize;
        let bit = |pos: &mut usize| {
            let b = (z[*pos / 8] >> (*pos % 8)) & 1;
            *pos += 1;
            b as u32
        };
        let get = |pos: &mut usize, n: u32| (0..n).fold(0, |v, i| v | bit(pos) << i);
        let mut out: Vec<u8> = Vec::new();
        loop {
            let last = get(&mut pos, 1);
            match get(&mut pos, 2) {
                0 => {
                    pos = pos.div_ceil(8) * 8;
                    let n = u16::from_le_bytes([z[pos / 8], z[pos / 8 + 1]]) as usize;
                    out.extend_from_slice(&z[pos / 8 + 4..pos / 8 + 4 + n]);
                    pos += (4 + n) * 8;
                }
                1 => loop {
                    let mut c = 0u32;
                    let mut n = 0;
                    let s = loop {
                        c = c << 1 | bit(&mut pos);
                        n += 1;
                        match (n, c) {
                            (7, 0..=23) => break 256 + c,
                            (8, 0x30..=0xBF) => break c - 0x30,
                            (8, 0xC0..=0xC7) => break 280 + c - 0xC0,
                            (9, 0x190..=0x1FF) => break 144 + c - 0x190,
                            _ => {}
                        }
                    };
                    if s < 256 {
                        out.push(s as u8);
                        continue;
                    }
                    if s == 256 {
                        break;
                    }
                    const LB: [usize; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
                    const LE: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
                    const DB: [usize; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
                    const DE: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
                    let l = (s - 257) as usize;
                    let len = LB[l] + get(&mut pos, LE[l]) as usize;
                    let d = (0..5).fold(0, |v, _| v << 1 | bit(&mut pos)) as usize;
                    let dist = DB[d] + get(&mut pos, DE[d]) as usize;
                    for _ in 0..len {
                        out.push(out[out.len() - dist]);
                    }
                },
                _ => panic!("tipo de bloco inesperado"),
            }
            if last == 1 {
                return out;
            }
        }
    }

    fn idat(p: &[u8]) -> &[u8] {
        let n = u32::from_be_bytes(p[33..37].try_into().unwrap()) as usize;
        assert_eq!(&p[37..41], b"IDAT");
        &p[41..41 + n]
    }

    #[test]
    fn png_comprimido_volta_igual() {
        // Um ícone de mentira: margem transparente, um degradê e um pedaço de ruído.
        let n = 128u32;
        let mut px = vec![0u8; (n * n * 4) as usize];
        let mut seed = 7u32;
        for y in 20..108 {
            for x in 20..108 {
                let o = ((y * n + x) * 4) as usize;
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let noise = if y > 90 { (seed >> 16) as u8 } else { 0 };
                px[o..o + 4].copy_from_slice(&[x as u8 * 2, y as u8 * 2, noise, 255]);
            }
        }
        let p = png(n, n, &px);
        let z = idat(&p);
        let raw = inflate(&z[2..]);
        let row = (n * 4 + 1) as usize;
        assert_eq!(raw.len(), row * n as usize);
        let back: Vec<u8> = raw.chunks(row).flat_map(|r| r[1..].to_vec()).collect();
        assert!(back == px, "os pixels voltam iguais");
        let (mut a, mut b) = (1u32, 0u32);
        for x in &raw {
            a = (a + *x as u32) % 65521;
            b = (b + a) % 65521;
        }
        assert_eq!(&z[z.len() - 4..], &((b << 16) | a).to_be_bytes());
        assert!(p.len() < px.len() / 2, "comprimiu: {} de {}", p.len(), px.len());
        // Casos de borda: vazio de 1 pixel e repetição maior que 258.
        for (w, h, fill) in [(1, 1, 0u8), (300, 2, 9), (3, 3, 255)] {
            let px = vec![fill; (w * h * 4) as usize];
            let raw = inflate(&idat(&png(w, h, &px))[2..]);
            assert_eq!(raw.chunks((w * 4 + 1) as usize).flat_map(|r| r[1..].to_vec()).collect::<Vec<_>>(), px);
        }
    }

    #[test]
    fn png_antigo_e_refeito_comprimido() {
        // Como as versões antigas gravavam: blocos "stored".
        let (w, h) = (40u32, 40u32);
        let px: Vec<u8> = (0..w * h * 4).map(|i| if i % 4 == 3 { 255 } else { (i / 7) as u8 }).collect();
        let mut raw = Vec::new();
        for r in px.chunks((w * 4) as usize) {
            raw.push(0);
            raw.extend_from_slice(r);
        }
        let mut z = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = raw.chunks(1000).collect();
        for (i, blk) in blocks.iter().enumerate() {
            z.push((i + 1 == blocks.len()) as u8);
            z.extend((blk.len() as u16).to_le_bytes());
            z.extend((!(blk.len() as u16)).to_le_bytes());
            z.extend_from_slice(blk);
        }
        z.extend([0, 0, 0, 0]);
        let mut old = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        old.extend(13u32.to_be_bytes());
        old.extend(b"IHDR");
        old.extend(w.to_be_bytes());
        old.extend(h.to_be_bytes());
        old.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        old.extend((z.len() as u32).to_be_bytes());
        old.extend(b"IDAT");
        old.extend(&z);
        let new = repack(&old).expect("refaz o antigo");
        assert_eq!(new, png(w, h, &px));
        assert!(repack(&new).is_none(), "o novo já está comprimido");
        assert!(repack(b"nada").is_none());
    }

    #[test]
    fn base64_como_o_padrao() {
        assert_eq!(base64(b"Faisca"), "RmFpc2Nh");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"a"), "YQ==");
    }

    #[test]
    fn ambientes() {
        let mut d = Dock {
            envs: vec![Env { name: "Trabalho".into(), apps: vec![], color: None, theme: None, widgets: None }, Env { name: "Pessoal".into(), apps: vec![], color: None, theme: None, widgets: None }],
            ..Dock::default()
        };
        let app = App { name: "Terminal".into(), path: "C:/t.lnk".into() };
        d.add(app.clone());
        d.add(app.clone());
        assert_eq!(d.current().unwrap().apps.len(), 1);
        d.switch(1);
        assert!(d.current().unwrap().apps.is_empty());
        d.switch(9);
        assert_eq!(d.active, 1);
        d.switch(0);
        d.remove("C:/t.lnk");
        assert!(d.current().unwrap().apps.is_empty());
    }

    #[test]
    fn ambientes_editados() {
        let app = |n: &str| App { name: n.into(), path: format!("C:/{n}.lnk") };
        let mut d = Dock { envs: vec![Env { name: "Trabalho".into(), apps: vec![app("a"), app("b"), app("c")], color: None, theme: None, widgets: None }], ..Dock::default() };
        d.move_app(0, 2);
        assert_eq!(d.current().unwrap().apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["b", "c", "a"]);
        d.move_app(9, 0);
        d.add_env("  Estudos\n ");
        assert_eq!(d.active, 1);
        assert_eq!(d.envs[1].name, "Estudos");
        d.switch(0);
        d.send(1, "C:/c.lnk");
        assert_eq!(d.envs[0].apps.len(), 2);
        assert_eq!(d.envs[1].apps[0].name, "c");
        d.rename_env(1, "   ");
        assert_eq!(d.envs[1].name, "Estudos");
        d.color_env(1, "#30d158");
        d.color_env(1, "red; x");
        assert_eq!(d.envs[1].color.as_deref(), Some("#30d158"));
        d.theme_env(1, "natal");
        assert_eq!(d.envs[1].theme.as_deref(), Some("natal"));
        d.theme_env(1, "<script>");
        assert_eq!(d.envs[1].theme.as_deref(), Some("natal"));
        d.theme_env(1, "");
        assert_eq!(d.envs[1].theme, None);
        d.theme_env(1, "vidro-liquido");
        assert_eq!(d.envs[1].theme.as_deref(), Some("vidro-liquido"));
        d.look = serde_json::json!({ "widgets": ["relogio"] });
        d.widgets_env(1, r#"["clima", ["foco", "agua"]]"#);
        assert_eq!(d.envs[1].widgets, Some(serde_json::json!(["clima", ["foco", "agua"]])));
        assert_eq!(d.widgets_look()["widgets"], serde_json::json!(["relogio", "clima", ["foco", "agua"]]));
        d.widgets_env(1, "{}");
        assert_eq!(d.envs[1].widgets, None, "só uma lista vale");
        d.widgets_env(1, r#"["clima"]"#);
        d.widgets_env(1, "null");
        assert_eq!(d.envs[1].widgets, None);
        d.switch(1);
        d.delete_env(1);
        assert_eq!((d.envs.len(), d.active), (1, 0));
        d.delete_env(0);
        assert_eq!(d.envs.len(), 1);
    }

    #[test]
    fn dock_antigo_ainda_abre() {
        let old = r#"{"envs":[{"name":"Trabalho","apps":[]}],"active":0,"visible":true,"autohide":false}"#;
        let d: Dock = serde_json::from_str(old).unwrap();
        assert!(d.look.is_null());
        assert_eq!(d.downloads_seen, 0);
        assert!(valid_look(&serde_json::json!({"theme": "natal"})));
        assert!(valid_look(&serde_json::json!({"note": "x".repeat(20000)})));
        assert!(!valid_look(&serde_json::json!({"note": "x".repeat(2_000_000)})));
        assert!(!valid_look(&serde_json::json!([1])));
    }

    /// Um .lnk mínimo: cabeçalho + LinkInfo com caminho local em ANSI.
    fn lnk_with_linkinfo(path: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[0x14] = 0x2; // HasLinkInfo
        let header = 0x1C;
        let base_off = header;
        let suffix_off = base_off + path.len() + 1;
        let size = suffix_off + 1;
        let mut info = Vec::new();
        for v in [size, header, 1, 0, base_off, 0, suffix_off] {
            info.extend((v as u32).to_le_bytes());
        }
        info.extend(path.as_bytes());
        info.push(0);
        info.push(0);
        b.extend(info);
        b.extend([0, 0, 0, 0]);
        b
    }

    #[test]
    fn destino_do_atalho() {
        assert_eq!(lnk_target(&lnk_with_linkinfo("C:\\Windows\\notepad.exe")).as_deref(), Some("C:\\Windows\\notepad.exe"));
        assert_eq!(lnk_target(b"nada disso"), None);
        // Sem LinkInfo: bloco de ambiente no ExtraData, depois de um nome em Unicode.
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[0x14] = 0x80 | 0x4; // IsUnicode | HasName
        b.extend(2u16.to_le_bytes());
        b.extend([b'O', 0, b'i', 0]);
        let mut block = vec![0u8; 8 + 260 + 520];
        let len = block.len() as u32;
        block[..4].copy_from_slice(&len.to_le_bytes());
        block[4..8].copy_from_slice(&0xA000_0001u32.to_le_bytes());
        for (k, u) in "%OFICINA_TESTE%\\app.exe".encode_utf16().enumerate() {
            block[268 + 2 * k..270 + 2 * k].copy_from_slice(&u.to_le_bytes());
        }
        b.extend(block);
        b.extend([0, 0, 0, 0]);
        assert_eq!(lnk_target(&b).as_deref(), Some("%OFICINA_TESTE%\\app.exe"));
    }

    #[test]
    fn variaveis_de_ambiente() {
        // SAFETY: teste de thread única para esta variável.
        unsafe { std::env::set_var("OFICINA_VAR_X", "C:\\P") };
        assert_eq!(expand_env("%OFICINA_VAR_X%\\a.exe"), "C:\\P\\a.exe");
        assert_eq!(expand_env("%NAO_EXISTE_9%\\a"), "%NAO_EXISTE_9%\\a");
        assert_eq!(expand_env("100%"), "100%");
    }

    #[test]
    fn icone_reduzido_e_canto() {
        let mut px = vec![0u8; 4 * 4 * 4];
        px[3] = 255; // só o pixel (0,0)
        assert!(only_corner(&px, 4, 2));
        px[(3 * 4 + 3) * 4 + 3] = 255;
        assert!(!only_corner(&px, 4, 2));
        let red = [255u8, 0, 0, 255].repeat(4);
        let h = half(&red, 2);
        assert_eq!(h, vec![255, 0, 0, 255]);
    }

    #[test]
    fn mascote_desligado_lembra_como_estava() {
        // Arquivo de antes da opção: vale o que já estava.
        let mut d: Dock = serde_json::from_str(r#"{"envs":[],"pet_visible":false}"#).unwrap();
        assert_eq!(d.mascot(), Mascot::Docked);
        d.set_mascot(Mascot::Off);
        assert_eq!(d.mascot(), Mascot::Off);
        d.pet_off = false;
        assert_eq!(d.mascot(), Mascot::Docked);
        for m in [Mascot::Roams, Mascot::Docked, Mascot::Off] {
            d.set_mascot(m);
            assert_eq!((d.mascot(), Mascot::parse(m.name())), (m, Some(m)));
        }
        assert_eq!(Mascot::parse("x"), None);
    }
}
