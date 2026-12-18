//! As ações extras que os apps põem no botão direito da barra de tarefas (a "Jump
//! List" do Windows): "Nova janela InPrivate" do Edge, as pastas recentes do VS
//! Code, as conversas do Claude. Cada app grava as suas num arquivo em
//! `%APPDATA%\Microsoft\Windows\Recent\CustomDestinations`; aqui só lemos.
//!
//! O arquivo (`.customDestinations-ms`): cabeçalho (versão, nº de categorias),
//! depois as categorias. Uma categoria é tipo 0 (com nome), 1 (do sistema: os
//! recentes e frequentes, que ficam em outro arquivo) ou 2 (Tarefas). Cada item
//! é o CLSID do ShellLink seguido de um atalho comum ([MS-SHLLINK]), com o nome
//! que aparece no menu na propriedade System.Title.

use crate::dock::{cstr, expand_env, u16_at, u32_at, wstr};
use serde::Serialize;

/// Uma ação: o programa e os argumentos dela.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Jump {
    /// O título da categoria; vazio nas Tarefas do app.
    pub group: String,
    pub title: String,
    #[serde(skip)]
    pub target: String,
    #[serde(skip)]
    pub args: String,
    #[serde(skip)]
    pub dir: String,
}

const SHELL_LINK: [u8; 16] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
/// FMTID de System.Title (o nome mostrado), propriedade 2.
const TITLE: [u8; 16] = [0xE0, 0x85, 0x9F, 0xF2, 0xF9, 0x4F, 0x68, 0x10, 0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9];
const FOOTER: usize = 0xBABF_FBAB;
/// Quantos itens de cada categoria entram no menu (as Tarefas vão todas).
const PER_GROUP: usize = 5;

/// Lê um arquivo inteiro. Item que não dá para ler encerra a leitura com o que já veio.
pub fn parse(b: &[u8]) -> Vec<Jump> {
    let mut out = Vec::new();
    let Some(count) = u32_at(b, 4) else { return out };
    let mut i = 12;
    for _ in 0..count.min(64) {
        let Some(kind) = u32_at(b, i) else { break };
        i += 4;
        let group = match kind {
            0 => {
                let Some(n) = u16_at(b, i) else { break };
                let name = b.get(i + 2..i + 2 + n * 2).map(utf16).unwrap_or_default();
                i += 2 + n * 2;
                name
            }
            1 => {
                // Recentes/frequentes do sistema: só o número da categoria.
                i += 4;
                if u32_at(b, i) == Some(FOOTER) {
                    i += 4;
                }
                continue;
            }
            2 => String::new(),
            _ => break,
        };
        let Some(n) = u32_at(b, i) else { break };
        i += 4;
        let mut taken = 0;
        for _ in 0..n.min(256) {
            if b.get(i..i + 16) != Some(&SHELL_LINK[..]) {
                return out;
            }
            let Some((link, end)) = link(b, i + 16) else { return out };
            i = end;
            let Some(title) = link.title.clone().or(link.name.clone()).filter(|t| !t.trim().is_empty()) else { continue };
            let Some(target) = link.target.clone() else { continue };
            if group.is_empty() || taken < PER_GROUP {
                taken += 1;
                out.push(Jump { group: group.clone(), title, target, args: link.args.unwrap_or_default(), dir: link.dir.unwrap_or_default() });
            }
        }
        if u32_at(b, i) == Some(FOOTER) {
            i += 4;
        }
    }
    out
}

#[derive(Default)]
struct Link {
    target: Option<String>,
    name: Option<String>,
    args: Option<String>,
    dir: Option<String>,
    title: Option<String>,
}

/// Um atalho a partir de `start`; devolve onde ele termina.
fn link(b: &[u8], start: usize) -> Option<(Link, usize)> {
    if u32_at(b, start)? != 0x4C {
        return None;
    }
    let flags = u32_at(b, start + 0x14)?;
    let unicode = flags & 0x80 != 0;
    let mut i = start + 0x4C;
    let mut l = Link::default();
    if flags & 0x1 != 0 {
        i += 2 + u16_at(b, i)?;
    }
    if flags & 0x2 != 0 {
        let size = u32_at(b, i)?;
        let header = u32_at(b, i + 4)?;
        if u32_at(b, i + 8)? & 1 != 0 {
            let base = if header >= 0x24 { u32_at(b, i + 28).filter(|&o| o > 0).and_then(|o| wstr(b, i + o)) } else { None }.or_else(|| cstr(b, i + u32_at(b, i + 16)?));
            let suffix = if header >= 0x24 { u32_at(b, i + 32).filter(|&o| o > 0).and_then(|o| wstr(b, i + o)) } else { None }
                .or_else(|| cstr(b, i + u32_at(b, i + 24)?))
                .unwrap_or_default();
            l.target = base.filter(|s| !s.is_empty()).map(|s| s + &suffix);
        }
        i += size;
    }
    let text = |i: &mut usize| -> Option<String> {
        let n = u16_at(b, *i)?;
        let s = if unicode { b.get(*i + 2..*i + 2 + n * 2).map(utf16)? } else { b.get(*i + 2..*i + 2 + n)?.iter().map(|&c| c as char).collect() };
        *i += 2 + if unicode { n * 2 } else { n };
        Some(s)
    };
    for bit in [0x4, 0x8, 0x10, 0x20, 0x40] {
        if flags & bit != 0 {
            let s = text(&mut i)?;
            match bit {
                0x4 => l.name = Some(s),
                0x10 => l.dir = Some(s),
                0x20 => l.args = Some(s),
                _ => {}
            }
        }
    }
    // Blocos extras até o terminador (tamanho < 4).
    loop {
        let size = u32_at(b, i)?;
        if size < 4 {
            i += 4;
            break;
        }
        let block = b.get(i..i + size)?;
        match u32_at(block, 4) {
            Some(0xA000_0001) if l.target.is_none() => l.target = wstr(block, 8 + 260).filter(|s| !s.is_empty()).map(|s| expand_env(&s)),
            Some(0xA000_0009) => l.title = title(&block[8..]),
            _ => {}
        }
        i += size;
    }
    Some((l, i))
}

/// System.Title dentro dos armazenamentos de propriedades serializados.
fn title(b: &[u8]) -> Option<String> {
    let mut i = 0;
    while let Some(size) = u32_at(b, i).filter(|&s| s >= 24) {
        let storage = b.get(i..i + size)?;
        if storage.get(8..24) == Some(&TITLE[..]) {
            let mut v = 24;
            while let Some(vs) = u32_at(storage, v).filter(|&s| s >= 13) {
                // Tamanho, id, reservado, tipo (VT_LPWSTR = 0x1F), comprimento, texto.
                if u32_at(storage, v + 4) == Some(2) && u16_at(storage, v + 9) == Some(0x1F) {
                    let n = u32_at(storage, v + 13)?;
                    let s = utf16(storage.get(v + 17..v + 17 + n * 2)?);
                    return Some(s.trim_end_matches('\0').to_string());
                }
                v += vs;
            }
        }
        i += size;
    }
    None
}

fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

/// As ações do app cujo alvo é `target` (o caminho do .exe em minúsculas, ou
/// "pkg:" para apps da Loja). Vários arquivos podem citar o mesmo programa
/// (versões antigas): vale o mais recente.
#[cfg(windows)]
pub fn for_app(target: &str) -> Vec<Jump> {
    let Some(dir) = std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join(r"Microsoft\Windows\Recent\CustomDestinations")) else { return Vec::new() };
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("customDestinations-ms")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files {
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let jumps = parse(&bytes);
        // O app é o dono do arquivo se as Tarefas (ou, sem elas, o primeiro item) apontam para ele.
        let owner = jumps.iter().find(|j| j.group.is_empty()).or(jumps.first());
        if owner.is_some_and(|j| crate::start::same(target, &j.target.to_lowercase())) {
            return jumps.into_iter().map(|mut j| {
                j.title = crate::system::indirect(&j.title);
                j
            }).collect();
        }
    }
    Vec::new()
}

#[cfg(not(windows))]
pub fn for_app(_: &str) -> Vec<Jump> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    /// Um atalho mínimo: alvo no LinkInfo, argumentos e System.Title.
    fn lnk(target: &str, args: &str, title: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[0x14..0x18].copy_from_slice(&(0x2u32 | 0x20 | 0x80).to_le_bytes());
        // LinkInfo com só o caminho local (ANSI).
        let mut info = vec![0u8; 0x1C];
        info[4..8].copy_from_slice(&0x1Cu32.to_le_bytes());
        info[8..12].copy_from_slice(&1u32.to_le_bytes());
        info[0x10..0x14].copy_from_slice(&0x1Cu32.to_le_bytes());
        info.extend(target.bytes().chain([0]));
        let suffix = info.len() as u32;
        info.push(0);
        info[0x18..0x1C].copy_from_slice(&suffix.to_le_bytes());
        let n = info.len() as u32;
        info[0..4].copy_from_slice(&n.to_le_bytes());
        b.extend(info);
        b.extend((args.encode_utf16().count() as u16).to_le_bytes());
        b.extend(w(args));
        // Bloco de propriedades com System.Title.
        let text: Vec<u8> = w(title).into_iter().chain([0, 0]).collect();
        let mut value = Vec::new();
        let vs = 17 + text.len() as u32;
        value.extend(vs.to_le_bytes());
        value.extend(2u32.to_le_bytes());
        value.push(0);
        value.extend(0x1Fu16.to_le_bytes());
        value.extend(0u16.to_le_bytes());
        value.extend(((text.len() / 2) as u32).to_le_bytes());
        value.extend(&text);
        let mut storage = Vec::new();
        storage.extend((24 + value.len() as u32 + 4).to_le_bytes());
        storage.extend(0x5350_5331u32.to_le_bytes());
        storage.extend(TITLE);
        storage.extend(value);
        storage.extend(0u32.to_le_bytes());
        let mut block = Vec::new();
        block.extend((8 + storage.len() as u32 + 4).to_le_bytes());
        block.extend(0xA000_0009u32.to_le_bytes());
        block.extend(storage);
        block.extend(0u32.to_le_bytes());
        b.extend(block);
        b.extend(0u32.to_le_bytes());
        b
    }

    fn file(groups: &[(u32, &str, Vec<Vec<u8>>)]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(2u32.to_le_bytes());
        b.extend((groups.len() as u32).to_le_bytes());
        b.extend(0u32.to_le_bytes());
        for (kind, name, items) in groups {
            b.extend(kind.to_le_bytes());
            if *kind == 0 {
                b.extend((name.encode_utf16().count() as u16).to_le_bytes());
                b.extend(w(name));
            }
            if *kind == 1 {
                b.extend(2u32.to_le_bytes());
            } else {
                b.extend((items.len() as u32).to_le_bytes());
                for it in items {
                    b.extend(SHELL_LINK);
                    b.extend(it);
                }
            }
            b.extend((FOOTER as u32).to_le_bytes());
        }
        b
    }

    #[test]
    fn le_as_acoes_do_edge() {
        let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
        let b = file(&[
            (0, "Fechadas recentemente", vec![lnk(edge, "--win-jumplist-action=recently-closed https://exemplo.com", "Exemplo")]),
            (1, "", vec![]),
            (2, "", vec![lnk(edge, "--edge-jumplist-new-window", "Nova janela"), lnk(edge, "--inprivate", "Nova janela InPrivate")]),
        ]);
        let j = parse(&b);
        assert_eq!(j.len(), 3);
        assert_eq!((j[0].group.as_str(), j[0].title.as_str()), ("Fechadas recentemente", "Exemplo"));
        assert_eq!((j[2].group.as_str(), j[2].title.as_str(), j[2].args.as_str()), ("", "Nova janela InPrivate", "--inprivate"));
        assert_eq!(j[2].target, edge);
    }

    #[test]
    fn categoria_longa_mostra_so_as_primeiras() {
        let items = (0..9).map(|n| lnk(r"C:\a.exe", "", &format!("Pasta {n}"))).collect();
        let j = parse(&file(&[(0, "Pastas recentes", items)]));
        assert_eq!(j.len(), PER_GROUP);
    }

    #[test]
    fn arquivo_quebrado_nao_derruba() {
        let mut b = file(&[(2, "", vec![lnk(r"C:\a.exe", "-n", "Nova")])]);
        b.truncate(b.len() - 30);
        assert!(parse(&b).len() <= 1);
        assert!(parse(&[1, 2, 3]).is_empty());
    }
}
