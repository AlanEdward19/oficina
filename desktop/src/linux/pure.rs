//! A parte do Linux que é só conta e leitura de texto: sem X11, sem GTK, sem
//! programas. Compila em todo sistema para os testes rodarem também no Windows.

/// Retângulo em pixels físicos: x, y, largura, altura.
pub type Rect = (f64, f64, f64, f64);

/// A área útil de um monitor: ele menos os painéis do ambiente (o que o
/// gerenciador de janelas publica em `_NET_WORKAREA`, uma área só para a tela
/// toda). Com vários monitores essa área pode não bater com cada um; se ela
/// tira mais de um quarto do monitor, ou nem existe, vale a faixa de
/// `fallback` embaixo, como antes.
pub fn work_area(monitor: Rect, work: Option<Rect>, fallback: f64) -> Rect {
    let (mx, my, mw, mh) = monitor;
    if let Some((wx, wy, ww, wh)) = work {
        let (x0, y0) = (mx.max(wx), my.max(wy));
        let (x1, y1) = ((mx + mw).min(wx + ww), (my + mh).min(wy + wh));
        if x1 - x0 >= mw * 0.75 && y1 - y0 >= mh * 0.75 {
            return (x0, y0, x1 - x0, y1 - y0);
        }
    }
    (mx, my, mw, mh - fallback)
}

/// O número de um monitor fora do Windows: feito da posição dele, o mesmo
/// para a Dock e para as janelas que estão nele.
pub fn monitor_key(x: i32, y: i32) -> isize {
    ((x as isize) << 16) ^ y as isize
}

/// Em que monitor está o ponto (o centro de uma janela). Fora de todos, no
/// mais perto; sem monitores conhecidos, 0.
pub fn monitor_of(x: i32, y: i32, monitors: &[(i32, i32, u32, u32)]) -> isize {
    let dist = |&(mx, my, mw, mh): &(i32, i32, u32, u32)| {
        let dx = if x < mx { mx - x } else { (x - (mx + mw as i32 - 1)).max(0) };
        let dy = if y < my { my - y } else { (y - (my + mh as i32 - 1)).max(0) };
        dx as i64 * dx as i64 + dy as i64 * dy as i64
    };
    monitors.iter().min_by_key(|m| dist(m)).map_or(0, |m| monitor_key(m.0, m.1))
}

/// A janela aparece numa barra de tarefas? Pelas regras do EWMH: sem tipo ou
/// do tipo normal, e sem pedir para ficar fora (`_NET_WM_STATE_SKIP_TASKBAR`).
/// Painéis, menus, avisos e a área de trabalho ficam de fora.
pub fn listed(types: &[u32], states: &[u32], normal: u32, skip_taskbar: u32) -> bool {
    (types.is_empty() || types.contains(&normal)) && !states.contains(&skip_taskbar)
}

/// O programa de uma linha `Exec=` de um `.desktop`, em minúsculas, sem o
/// `env VAR=…` da frente: `env GDK_BACKEND=x11 /usr/bin/app %U` → `/usr/bin/app`.
pub fn exec_program(exec: &str) -> Option<String> {
    let mut words = exec.split_whitespace().map(|w| w.trim_matches('"'));
    let mut first = words.next()?;
    if first == "env" || first.ends_with("/env") {
        first = words.find(|w| !w.contains('=') && !w.starts_with('-'))?;
    }
    (!first.is_empty() && !first.starts_with('%')).then(|| first.to_lowercase())
}

/// O mesmo programa? Compara só o nome do arquivo: o `.desktop` diz
/// `/snap/bin/firefox` e o processo é `/snap/firefox/123/usr/lib/firefox/firefox`.
pub fn same_app(target: &str, exe: &str) -> bool {
    let name = |s: &str| s.rsplit('/').next().unwrap_or(s).to_lowercase();
    !target.is_empty() && name(target) == name(exe)
}

/// `file:///home/a/Meu%20arquivo.txt` → `/home/a/Meu arquivo.txt`.
pub fn file_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = rest.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok().filter(|p| p.starts_with('/'))
}

/// Os arquivos abertos há pouco, do `recently-used.xbel` (o mesmo que o GTK e o
/// KDE gravam), do mais novo para o mais velho, sem repetir. Só caminhos: quem
/// confere se ainda existem é quem chama.
pub fn xbel_recent(text: &str) -> Vec<String> {
    let mut found: Vec<(String, String)> = Vec::new();
    for part in text.split("<bookmark ").skip(1) {
        let head = part.split('>').next().unwrap_or("");
        let attr = |name: &str| {
            let at = head.find(&format!(" {name}=\"")).map(|i| i + name.len() + 3).or_else(|| head.starts_with(&format!("{name}=\"")).then_some(name.len() + 2))?;
            head.get(at..).and_then(|r| r.split('"').next()).map(|v| v.to_string())
        };
        let (Some(href), Some(when)) = (attr("href"), attr("modified").or_else(|| attr("visited"))) else { continue };
        if let Some(path) = file_path(&href.replace("&amp;", "&")) {
            found.push((when, path));
        }
    }
    // As datas são ISO 8601: a ordem do texto é a ordem do tempo.
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = std::collections::HashSet::new();
    found.into_iter().filter(|(_, p)| seen.insert(p.clone())).map(|(_, p)| p).collect()
}

/// O volume de `pactl get-sink-volume`: "Volume: front-left: 42597 /  65% / …" → 0,65.
pub fn pactl_volume(text: &str) -> Option<f32> {
    let (head, _) = text.split_once('%')?;
    let pct = head.rsplit(|c: char| !c.is_ascii_digit()).next()?;
    pct.parse::<f32>().ok().map(|p| p / 100.0)
}

/// O mudo de `pactl get-sink-mute`: "Mute: yes" (em inglês: o programa roda com `LC_ALL=C`).
pub fn pactl_mute(text: &str) -> Option<bool> {
    let v = text.split(':').nth(1)?.trim();
    match v {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// Que programa abre os ajustes que a Dock pede com os endereços do Windows
/// (`ms-settings:bluetooth`), conforme o ambiente (`XDG_CURRENT_DESKTOP`).
pub fn settings_command(uri: &str, desktop: &str) -> Option<Vec<String>> {
    let page = uri.strip_prefix("ms-settings:").or_else(|| (uri == "ms-availablenetworks:").then_some("network"))?;
    let desktop = desktop.to_lowercase();
    let v = |a: &[&str]| Some(a.iter().map(|s| s.to_string()).collect());
    if desktop.contains("kde") {
        return v(&["systemsettings"]);
    }
    if desktop.contains("xfce") {
        return v(&["xfce4-settings-manager"]);
    }
    let panel = match page {
        "network" | "network-status" | "network-wifi" => "wifi",
        "bluetooth" => "bluetooth",
        "nightlight" | "display" => "display",
        "sound" => "sound",
        "taskbar" | "personalization" | "personalization-background" => "background",
        "batterysaver" | "powersleep" => "power",
        "" => return v(&["gnome-control-center"]),
        _ => "",
    };
    if panel.is_empty() { v(&["gnome-control-center"]) } else { v(&["gnome-control-center", panel]) }
}

/// Os jeitos de bloquear, suspender, sair, reiniciar ou desligar, em ordem:
/// o primeiro programa que existir resolve. `session` é o `XDG_SESSION_ID`.
pub fn power_commands(what: &str, session: &str) -> Vec<Vec<String>> {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match what {
        "lock" => vec![v(&["loginctl", "lock-session"]), v(&["xdg-screensaver", "lock"])],
        "sleep" => vec![v(&["systemctl", "suspend"])],
        "restart" => vec![v(&["systemctl", "reboot"])],
        "shutdown" => vec![v(&["systemctl", "poweroff"])],
        // Sair da conta pergunta antes (programas com algo por salvar), como no Windows.
        "logoff" => {
            let mut out = vec![v(&["gnome-session-quit", "--logout"]), v(&["qdbus", "org.kde.ksmserver", "/KSMServer", "logout", "1", "0", "0"]), v(&["xfce4-session-logout"])];
            if !session.is_empty() {
                out.push(v(&["loginctl", "terminate-session", session]));
            }
            out
        }
        _ => Vec::new(),
    }
}

/// O nome de quem usa, do campo GECOS do `/etc/passwd` ("Maria Silva,,," → "Maria Silva").
pub fn gecos_name(passwd: &str, user: &str) -> Option<String> {
    let line = passwd.lines().find(|l| l.split(':').next() == Some(user))?;
    let name = line.split(':').nth(4)?.split(',').next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// A linha `Icon=` de um `.desktop` (o nome no tema ou um caminho).
pub fn desktop_icon(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix("Icon=")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Onde procurar o PNG de um ícone pelo nome, do maior para o menor (o tema
/// `hicolor`, onde os apps instalam os seus, e `pixmaps`). SVG fica de fora:
/// a página recebe PNG.
pub fn icon_candidates(name: &str, bases: &[String]) -> Vec<String> {
    if name.starts_with('/') {
        return if name.ends_with(".png") { vec![name.to_string()] } else { Vec::new() };
    }
    let mut out = Vec::new();
    for size in ["256x256", "128x128", "96x96", "64x64", "48x48"] {
        for b in bases {
            out.push(format!("{b}/hicolor/{size}/apps/{name}.png"));
        }
    }
    out.push(format!("/usr/share/pixmaps/{name}.png"));
    out
}

/// Rodar pelo X11 (XWayland) numa sessão Wayland? No Wayland puro, um app não
/// escolhe onde a janela fica nem fica sempre no topo: a Dock e a ilha iam para
/// onde o compositor quisesse. Só com o XWayland presente (`DISPLAY`) e sem a
/// pessoa ter escolhido (`GDK_BACKEND` ou `OFICINA_WAYLAND=1`).
pub fn prefer_x11(wayland_display: bool, display: bool, gdk_backend: bool, opt_out: bool) -> bool {
    wayland_display && display && !gdk_backend && !opt_out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_util_desconta_o_painel_de_cima() {
        // GNOME: barra de 32 px em cima, monitor de 1920×1080.
        let a = work_area((0.0, 0.0, 1920.0, 1080.0), Some((0.0, 32.0, 1920.0, 1048.0)), 48.0);
        assert_eq!(a, (0.0, 32.0, 1920.0, 1048.0));
        // Sem informação, a faixa de baixo de sempre.
        assert_eq!(work_area((0.0, 0.0, 1920.0, 1080.0), None, 48.0), (0.0, 0.0, 1920.0, 1032.0));
    }

    #[test]
    fn area_util_com_dois_monitores() {
        // Área da tela toda (dois monitores lado a lado, painel de 27 px em cima).
        let work = Some((0.0, 27.0, 3840.0, 1053.0));
        assert_eq!(work_area((1920.0, 0.0, 1920.0, 1080.0), work, 48.0), (1920.0, 27.0, 1920.0, 1053.0));
        // Área que não cobre o monitor (conta errada do gerenciador): a faixa padrão.
        assert_eq!(work_area((1920.0, 0.0, 1920.0, 1080.0), Some((0.0, 0.0, 1920.0, 1080.0)), 48.0), (1920.0, 0.0, 1920.0, 1032.0));
    }

    #[test]
    fn ilha_fica_abaixo_do_painel() {
        // A ilha mora no topo da área útil: com a barra do GNOME, logo abaixo dela.
        let (_, y, _, _) = work_area((0.0, 0.0, 1366.0, 768.0), Some((0.0, 27.0, 1366.0, 741.0)), 48.0);
        assert_eq!(y, 27.0);
    }

    #[test]
    fn janela_no_monitor_certo() {
        let mons = [(0, 0, 1920, 1080), (1920, 0, 1280, 1024)];
        assert_eq!(monitor_of(100, 100, &mons), monitor_key(0, 0));
        assert_eq!(monitor_of(2500, 500, &mons), monitor_key(1920, 0));
        // Fora de todos (embaixo do segundo, que é mais baixo): o mais perto.
        assert_eq!(monitor_of(2500, 1060, &mons), monitor_key(1920, 0));
        assert_eq!(monitor_of(10, 10, &[]), 0);
        assert_ne!(monitor_key(0, 0), monitor_key(1920, 0));
    }

    #[test]
    fn so_janelas_de_barra_de_tarefas() {
        let (normal, dock, skip, hidden) = (10, 11, 20, 21);
        assert!(listed(&[], &[], normal, skip));
        assert!(listed(&[normal], &[hidden], normal, skip));
        assert!(!listed(&[dock], &[], normal, skip));
        assert!(!listed(&[normal], &[skip], normal, skip));
    }

    #[test]
    fn programa_do_desktop() {
        assert_eq!(exec_program("/usr/bin/gedit %U").as_deref(), Some("/usr/bin/gedit"));
        assert_eq!(exec_program("env BAMF_DESKTOP_FILE_HINT=/x.desktop /snap/bin/firefox %u").as_deref(), Some("/snap/bin/firefox"));
        assert_eq!(exec_program("\"Code\" --new-window").as_deref(), Some("code"));
        assert_eq!(exec_program("   "), None);
        assert!(same_app("/snap/bin/firefox", "/snap/firefox/123/usr/lib/firefox/firefox"));
        assert!(same_app("gedit", "/usr/bin/gedit"));
        assert!(!same_app("gedit", "/usr/bin/geany"));
        assert!(!same_app("", "/usr/bin/gedit"));
    }

    #[test]
    fn recentes_do_xbel() {
        let xbel = r#"<?xml version="1.0"?>
<xbel version="1.0">
  <bookmark href="file:///home/a/velho.txt" added="2026-01-01T10:00:00Z" modified="2026-01-01T10:00:00Z" visited="2026-01-01T10:00:00Z">
  </bookmark>
  <bookmark href="file:///home/a/Meu%20relat%C3%B3rio.odt" added="2026-03-01T10:00:00Z" modified="2026-03-02T10:00:00Z" visited="2026-03-02T10:00:00Z"/>
  <bookmark href="https://exemplo.com/" modified="2026-04-01T10:00:00Z"/>
  <bookmark href="file:///home/a/velho.txt" modified="2025-01-01T10:00:00Z"/>
</xbel>"#;
        assert_eq!(xbel_recent(xbel), vec!["/home/a/Meu relatório.odt".to_string(), "/home/a/velho.txt".to_string()]);
        assert_eq!(file_path("file:///tmp/a%2"), Some("/tmp/a%2".to_string()));
        assert_eq!(file_path("http://x/"), None);
    }

    #[test]
    fn volume_do_pactl() {
        let v = "Volume: front-left: 42597 /  65% / -11.23 dB,   front-right: 42597 /  65% / -11.23 dB\n";
        assert_eq!(pactl_volume(v), Some(0.65));
        assert_eq!(pactl_volume("Volume: mono: 65536 / 100% / 0.00 dB"), Some(1.0));
        assert_eq!(pactl_volume("Failed to get sink"), None);
        assert_eq!(pactl_mute("Mute: yes\n"), Some(true));
        assert_eq!(pactl_mute("Mute: no"), Some(false));
        assert_eq!(pactl_mute("erro"), None);
    }

    #[test]
    fn ajustes_do_sistema() {
        assert_eq!(settings_command("ms-settings:bluetooth", "ubuntu:GNOME"), Some(vec!["gnome-control-center".into(), "bluetooth".into()]));
        assert_eq!(settings_command("ms-availablenetworks:", "GNOME"), Some(vec!["gnome-control-center".into(), "wifi".into()]));
        assert_eq!(settings_command("ms-settings:", "GNOME"), Some(vec!["gnome-control-center".into()]));
        assert_eq!(settings_command("ms-settings:windowsupdate", "GNOME"), Some(vec!["gnome-control-center".into()]));
        assert_eq!(settings_command("ms-settings:bluetooth", "KDE"), Some(vec!["systemsettings".into()]));
        assert_eq!(settings_command("https://exemplo.com", "GNOME"), None);
    }

    #[test]
    fn energia() {
        assert_eq!(power_commands("shutdown", "")[0], vec!["systemctl", "poweroff"]);
        assert_eq!(power_commands("logoff", "c2").last().unwrap(), &vec!["loginctl", "terminate-session", "c2"]);
        assert!(power_commands("logoff", "").iter().all(|c| c[0] != "loginctl"));
        assert!(power_commands("formatar", "").is_empty());
    }

    #[test]
    fn nome_e_icone() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nmaria:x:1000:1000:Maria Silva,,,:/home/maria:/bin/bash\nzeca:x:1001:1001::/home/zeca:/bin/sh\n";
        assert_eq!(gecos_name(passwd, "maria").as_deref(), Some("Maria Silva"));
        assert_eq!(gecos_name(passwd, "zeca"), None);
        assert_eq!(desktop_icon("[Desktop Entry]\nName=Gedit\nIcon=org.gnome.gedit\n").as_deref(), Some("org.gnome.gedit"));
        let c = icon_candidates("gedit", &["/usr/share/icons".into()]);
        assert_eq!(c.first().map(String::as_str), Some("/usr/share/icons/hicolor/256x256/apps/gedit.png"));
        assert_eq!(c.last().map(String::as_str), Some("/usr/share/pixmaps/gedit.png"));
        assert_eq!(icon_candidates("/opt/app/icon.svg", &[]), Vec::<String>::new());
    }

    #[test]
    fn wayland_vai_pelo_xwayland() {
        assert!(prefer_x11(true, true, false, false));
        assert!(!prefer_x11(true, false, false, false));
        assert!(!prefer_x11(true, true, true, false));
        assert!(!prefer_x11(true, true, false, true));
        assert!(!prefer_x11(false, true, false, false));
    }
}
