//! O que a Dock do macOS mostra em cima dos ícones e que a da Oficina copia:
//! contagem (o número vermelho), app com tudo minimizado e os apps usados há
//! pouco (a seção de recentes). Só a lógica pura fica aqui; quem lê janelas é
//! o `system`, e quem junta tudo é o laço do `main`.

use serde::{Deserialize, Serialize};

/// O número que o app põe no título para dizer quantas coisas esperam por você:
/// "(3) WhatsApp", "[12] Discord", "Telegram (5)", "(99+) Caixa de entrada".
/// Só no começo do título, ou no fim dele: "(1)" no meio costuma ser nome de
/// arquivo ("foto (1).png - Fotos"). Zero não conta.
pub fn title_count(title: &str) -> Option<u32> {
    let t = title.trim();
    let num = |inner: &str| -> Option<u32> {
        let digits = inner.strip_suffix('+').unwrap_or(inner);
        if digits.is_empty() || digits.len() > 5 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u32>().ok().filter(|n| *n > 0)
    };
    let lead = |open: char, close: char| t.strip_prefix(open).and_then(|r| r.split_once(close)).filter(|(_, rest)| rest.starts_with(' ')).and_then(|(inner, _)| num(inner));
    lead('(', ')').or_else(|| lead('[', ']')).or_else(|| {
        let r = t.strip_suffix(')')?;
        let (before, inner) = r.rsplit_once('(')?;
        before.ends_with(' ').then(|| num(inner)).flatten()
    })
}

/// Um app na seção de recentes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Recent {
    pub name: String,
    pub path: String,
}

/// Quantos recentes a Dock mostra, como no macOS.
pub const RECENTS: usize = 3;

/// Um app fechou: entra na frente da lista (sem repetir) e a lista guarda só
/// os `RECENTS` mais novos. Fixados não entram, porque já estão na Dock.
pub fn push_recent(list: &mut Vec<Recent>, app: Recent, pinned: &dyn Fn(&str) -> bool) {
    if app.path.is_empty() || pinned(&app.path) {
        return;
    }
    list.retain(|r| !r.path.eq_ignore_ascii_case(&app.path));
    list.insert(0, app);
    list.truncate(RECENTS);
}

/// Os que saíram: estavam abertos antes e não estão agora (pelo caminho, sem
/// ligar para maiúsculas).
pub fn closed<'a>(before: &'a [Recent], now: &[Recent]) -> Vec<&'a Recent> {
    before.iter().filter(|b| !now.iter().any(|n| n.path.eq_ignore_ascii_case(&b.path))).collect()
}

/// Os recentes que a barra desenha: nem abertos, nem fixados (o app pode ter
/// sido fixado ou reaberto depois de entrar na lista).
pub fn shown<'a>(list: &'a [Recent], open: &dyn Fn(&str) -> bool, pinned: &dyn Fn(&str) -> bool) -> Vec<&'a Recent> {
    list.iter().filter(|r| !open(&r.path) && !pinned(&r.path)).collect()
}

/// O app está com todas as janelas minimizadas (e tem alguma).
pub fn all_minimized(minimized: &[bool]) -> bool {
    !minimized.is_empty() && minimized.iter().all(|m| *m)
}

/// A soma das contagens das janelas de um app, com teto de 999 (a Dock mostra "99+").
pub fn sum_counts(counts: impl IntoIterator<Item = Option<u32>>) -> Option<u32> {
    let total: u32 = counts.into_iter().flatten().fold(0u32, |a, b| a.saturating_add(b));
    (total > 0).then_some(total.min(999))
}

/// A contagem no título de uma janela. O título não sai daqui: só o número.
pub fn window_count(hwnd: isize) -> Option<u32> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW;
        let mut buf = [0u16; 256];
        // SAFETY: buffer com o tamanho informado; janela que fechou devolve 0.
        let n = unsafe { GetWindowTextW(hwnd as _, buf.as_mut_ptr(), buf.len() as i32) };
        title_count(&String::from_utf16_lossy(&buf[..n.max(0) as usize]))
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(p: &str) -> Recent {
        Recent { name: p.to_uppercase(), path: p.to_string() }
    }

    #[test]
    fn contagem_no_titulo() {
        assert_eq!(title_count("(3) WhatsApp"), Some(3));
        assert_eq!(title_count("[12] Discord"), Some(12));
        assert_eq!(title_count("Telegram (5)"), Some(5));
        assert_eq!(title_count("(99+) Caixa de entrada - Outlook"), Some(99));
        // Nome de arquivo no meio do título, zero e texto não contam.
        assert_eq!(title_count("foto (1).png - Fotos"), None);
        assert_eq!(title_count("Relatório (1) - Word"), None);
        assert_eq!(title_count("(0) Slack"), None);
        assert_eq!(title_count("(beta) App"), None);
        assert_eq!(title_count("Calculadora"), None);
        assert_eq!(title_count("App(3)"), None);
        assert_eq!(title_count("(3)"), None);
        assert_eq!(title_count("(1234567) Spam"), None);
    }

    #[test]
    fn recentes_em_ordem_sem_repetir_nem_fixados() {
        let mut l = Vec::new();
        let pinned = |p: &str| p == "fixo";
        for p in ["a", "b", "fixo", "c", "d"] {
            push_recent(&mut l, app(p), &pinned);
        }
        assert_eq!(l.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), ["d", "c", "b"]);
        // O mesmo app de novo sobe para a frente (o caminho vale sem maiúsculas).
        push_recent(&mut l, app("B"), &pinned);
        assert_eq!(l.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), ["B", "d", "c"]);
        push_recent(&mut l, app(""), &pinned);
        assert_eq!(l.len(), 3);
    }

    #[test]
    fn quem_fechou_e_quem_aparece() {
        let before = [app("a"), app("b"), app("c")];
        let now = [app("B")];
        let gone: Vec<_> = closed(&before, &now).iter().map(|r| r.path.as_str()).collect();
        assert_eq!(gone, ["a", "c"]);
        let list = [app("a"), app("b"), app("c")];
        let seen: Vec<_> = shown(&list, &|p| p == "a", &|p| p == "c").iter().map(|r| r.path.as_str()).collect();
        assert_eq!(seen, ["b"]);
    }

    #[test]
    fn minimizado_e_soma() {
        assert!(all_minimized(&[true, true]));
        assert!(!all_minimized(&[true, false]));
        assert!(!all_minimized(&[]));
        assert_eq!(sum_counts([Some(2), None, Some(3)]), Some(5));
        assert_eq!(sum_counts([None, None]), None);
        assert_eq!(sum_counts([Some(800), Some(800)]), Some(999));
    }
}
