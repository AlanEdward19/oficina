//! Sobreposição de captura de tela de outro app (Lightshot, ShareX, Recorte…).
//!
//! Enquanto ela está aberta, a Dock não sobe, não aparece pela borda, não
//! rouba o foco e sai do topo: senão ela aparece no meio do recorte. Aqui só a
//! regra, pura e testável; quem olha as janelas (por eventos, sem consultar de
//! tempos em tempos) é o `vigia`.

#![cfg_attr(not(windows), allow(dead_code))]

pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_MAXIMIZE: u32 = 0x0100_0000;
pub const WS_EX_TOPMOST: u32 = 0x8;
pub const WS_EX_TRANSPARENT: u32 = 0x20;

/// Retângulo em pixels de tela: esquerda, cima, direita, baixo.
pub type Rect = (i32, i32, i32, i32);

/// Programas de captura conhecidos (nome do executável, em minúsculas).
const KNOWN: &[&str] = &[
    "lightshot.exe",
    "sharex.exe",
    "greenshot.exe",
    "snippingtool.exe",
    "screenclippinghost.exe",
    "screensketch.exe",
    "flameshot.exe",
    "picpick.exe",
    "snagit32.exe",
    "snagitcapture.exe",
    "snagiteditor.exe",
];

/// Janelas do próprio Windows que cobrem a tela sem ser captura.
const SHELL: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

/// O executável (caminho inteiro ou só o nome) é de um programa de captura conhecido?
pub fn known(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_ascii_lowercase();
    KNOWN.contains(&name.as_str())
}

/// A janela cobre o monitor inteiro (ou mais: a tela virtual de vários monitores).
pub fn covers(r: Rect, monitor: Rect) -> bool {
    r.0 <= monitor.0 && r.1 <= monitor.1 && r.2 >= monitor.2 && r.3 >= monitor.3
}

/// Os dois retângulos se tocam (para saber em que monitores a sobreposição está).
pub fn meets(a: Rect, b: Rect) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// O formato já basta para descartar: visível, de primeiro nível, sem título nem
/// maximizada, que recebe o mouse e cobre o monitor. Vem antes de ler o nome do
/// programa, que custa mais.
pub fn shape(style: u32, ex: u32, r: Rect, monitor: Rect) -> bool {
    style & WS_VISIBLE != 0
        && style & WS_CHILD == 0
        && style & WS_CAPTION != WS_CAPTION
        && style & WS_MAXIMIZE == 0
        // Atravessada pelo mouse (camada de jogo, filtro de cor): não é recorte.
        && ex & WS_EX_TRANSPARENT == 0
        && covers(r, monitor)
}

/// É uma sobreposição de captura? Um programa conhecido cobrindo o monitor, ou
/// qualquer janela solta (popup), sempre no topo, sem borda, cobrindo o monitor.
pub fn overlay(class: &str, exe: &str, style: u32, ex: u32, r: Rect, monitor: Rect) -> bool {
    if SHELL.contains(&class) || !shape(style, ex, r, monitor) {
        return false;
    }
    known(exe) || (ex & WS_EX_TOPMOST != 0 && style & WS_POPUP != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TELA: Rect = (0, 0, 1920, 1080);
    const SOLTA: u32 = WS_POPUP | WS_VISIBLE;

    #[test]
    fn lightshot_cobrindo_a_tela() {
        assert!(overlay("Lightshot", r"C:\Program Files (x86)\Skillbrains\lightshot\Lightshot.exe", SOLTA, WS_EX_TOPMOST, TELA, TELA));
        // Cobrindo dois monitores lado a lado conta para os dois.
        assert!(overlay("Qualquer", "lightshot.exe", SOLTA, WS_EX_TOPMOST, (-1920, 0, 1920, 1080), TELA));
        assert!(overlay("Qualquer", "lightshot.exe", SOLTA, WS_EX_TOPMOST, (-1920, 0, 1920, 1080), (-1920, 0, 0, 1080)));
    }

    #[test]
    fn conhecidos_mesmo_sem_topo() {
        for exe in ["ShareX.exe", "Greenshot.exe", r"C:\Windows\SystemApps\ScreenClippingHost.exe", "/usr/bin/flameshot.exe", "SnippingTool.exe", "PicPick.exe", "Snagit32.exe"] {
            assert!(overlay("Janela", exe, SOLTA, 0, TELA, TELA), "{exe}");
        }
    }

    #[test]
    fn janela_comum_dos_mesmos_programas_nao() {
        // A janela principal do ShareX, maximizada (passa um pouco da tela) e com título.
        assert!(!overlay("WindowsForms10", "ShareX.exe", WS_VISIBLE | WS_CAPTION | WS_MAXIMIZE, 0, (-8, -8, 1928, 1088), TELA));
        // A barrinha do Recorte, pequena e sempre no topo.
        assert!(!overlay("Barra", "SnippingTool.exe", SOLTA, WS_EX_TOPMOST, (700, 0, 1220, 60), TELA));
    }

    #[test]
    fn sobreposicao_desconhecida_pela_forma() {
        assert!(overlay("NovoRecorte", "recortador.exe", SOLTA, WS_EX_TOPMOST, TELA, TELA));
        // Sem estar no topo, um programa qualquer em tela cheia não conta.
        assert!(!overlay("Video", "player.exe", SOLTA, 0, TELA, TELA));
    }

    #[test]
    fn camadas_que_o_mouse_atravessa_nao() {
        // Camada de jogo ou filtro de cor: cobre tudo, mas o clique passa.
        assert!(!overlay("CEF-OSC-WIDGET", "overlay.exe", SOLTA, WS_EX_TOPMOST | WS_EX_TRANSPARENT, TELA, TELA));
        assert!(!overlay("Filtro", "lightshot.exe", SOLTA, WS_EX_TOPMOST | WS_EX_TRANSPARENT, TELA, TELA));
    }

    #[test]
    fn o_proprio_windows_nao() {
        for class in ["Progman", "WorkerW", "Shell_TrayWnd"] {
            assert!(!overlay(class, "explorer.exe", SOLTA, WS_EX_TOPMOST, TELA, TELA), "{class}");
        }
    }

    #[test]
    fn escondida_filha_ou_menor_nao() {
        assert!(!overlay("X", "lightshot.exe", WS_POPUP, WS_EX_TOPMOST, TELA, TELA));
        assert!(!overlay("X", "lightshot.exe", SOLTA | WS_CHILD, WS_EX_TOPMOST, TELA, TELA));
        assert!(!overlay("X", "lightshot.exe", SOLTA, WS_EX_TOPMOST, (0, 0, 1920, 1000), TELA));
    }

    #[test]
    fn monitores_que_a_sobreposicao_toca() {
        assert!(meets(TELA, (0, 0, 800, 600)));
        assert!(!meets(TELA, (1920, 0, 3840, 1080)));
        assert!(meets((-1920, 0, 1920, 1080), (1919, 0, 3840, 1080)));
    }
}
