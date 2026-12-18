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
//!
//! Os recentes, frequentes e fixados ficam em `AutomaticDestinations`, num
//! arquivo composto do OLE (o formato antigo do Office) com um fluxo
//! `DestList`: a lista dos arquivos, do mais novo para o mais velho, com a
//! posição de cada fixado e quantas vezes foi aberto. Os dois arquivos de um
//! app têm o mesmo nome: o CRC-64 do AppUserModelID dele (ver `app_id`).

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
/// FMTID de System.AppUserModel.ID, propriedade 5: o nome do app para a barra de tarefas.
const AUMID: [u8; 16] = [0x55, 0x28, 0x4C, 0x9F, 0x79, 0x9F, 0x39, 0x4B, 0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3];
const FOOTER: usize = 0xBABF_FBAB;
/// Quantos itens de cada categoria entram no menu (as Tarefas vão todas).
const PER_GROUP: usize = 5;

/// Uma parte do menu: ações do arquivo do app, ou o lugar de uma categoria do
/// sistema (1 = frequentes, 2 = recentes), que vem dos `AutomaticDestinations`.
#[derive(Debug, PartialEq)]
enum Part {
    Jump(Jump),
    Known(u32),
}

/// Lê um arquivo inteiro. Item que não dá para ler encerra a leitura com o que já veio.
#[cfg(test)]
fn parse(b: &[u8]) -> Vec<Jump> {
    parts(b).into_iter().filter_map(|p| if let Part::Jump(j) = p { Some(j) } else { None }).collect()
}

fn parts(b: &[u8]) -> Vec<Part> {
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
                if let Some(id) = u32_at(b, i) {
                    out.push(Part::Known(id as u32));
                }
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
                out.push(Part::Jump(Jump { group: group.clone(), title, target, args: link.args.unwrap_or_default(), dir: link.dir.unwrap_or_default() }));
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
    aumid: Option<String>,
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
            Some(0xA000_0009) => {
                l.title = prop(&block[8..], &TITLE, 2);
                l.aumid = prop(&block[8..], &AUMID, 5);
            }
            _ => {}
        }
        i += size;
    }
    Some((l, i))
}

/// Uma propriedade de texto (`fmtid`, `pid`) dentro dos armazenamentos de
/// propriedades serializados: System.Title, System.AppUserModel.ID.
fn prop(b: &[u8], fmtid: &[u8; 16], pid: usize) -> Option<String> {
    let mut i = 0;
    while let Some(size) = u32_at(b, i).filter(|&s| s >= 24) {
        let storage = b.get(i..i + size)?;
        if storage.get(8..24) == Some(&fmtid[..]) {
            let mut v = 24;
            while let Some(vs) = u32_at(storage, v).filter(|&s| s >= 13) {
                // Tamanho, id, reservado, tipo (VT_LPWSTR = 0x1F), comprimento, texto.
                if u32_at(storage, v + 4) == Some(pid) && u16_at(storage, v + 9) == Some(0x1F) {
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

/// O nome dos arquivos de Jump List de um app: CRC-64 (polinômio 0x92C64265D32139A4,
/// refletido, começando em todos os bits ligados) do AppUserModelID em maiúsculas,
/// em UTF-16. App sem AppUserModelID usa o caminho do .exe, com a pasta conhecida
/// trocada pelo GUID dela (`{1AC14E77-…}\NOTEPAD.EXE`).
pub fn app_id(s: &str) -> String {
    let mut crc = u64::MAX;
    for b in s.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        crc ^= b as u64;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x92C6_4265_D321_39A4 } else { crc >> 1 };
        }
    }
    format!("{crc:016x}")
}

/// Os nomes possíveis para o .exe em `exe`: com cada pasta conhecida que o
/// contém trocada pelo GUID dela, e ele inteiro.
fn exe_ids(exe: &str, folders: &[(String, &str)]) -> Vec<String> {
    let low = exe.to_lowercase();
    let mut out: Vec<String> = folders
        .iter()
        .filter_map(|(dir, guid)| {
            let d = dir.trim_end_matches('\\').to_lowercase();
            let rest = low.strip_prefix(&d)?.strip_prefix('\\')?;
            Some(app_id(&format!("{guid}\\{}", &exe[exe.len() - rest.len()..])))
        })
        .collect();
    out.push(app_id(exe));
    out
}

/// Um fluxo de um arquivo composto do OLE ([MS-CFB]), pelo nome. Arquivo
/// estranho ou cortado devolve `None`; os laços têm teto para não girar à toa.
fn cfb_stream(b: &[u8], name: &str) -> Option<Vec<u8>> {
    if b.get(..8)? != [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        return None;
    }
    // Só os tamanhos que o formato admite: setor de 512 ou 4096 bytes, mini de 64.
    // Um arquivo estragado com outro valor fazia contas sem fim mais abaixo.
    let ss = match u16_at(b, 0x1E)? {
        9 => 512usize,
        12 => 4096,
        _ => return None,
    };
    if u16_at(b, 0x20)? != 6 {
        return None;
    }
    let ms = 64usize;
    let sector = |n: usize| b.get(ss.max(512) + n * ss..ss.max(512) + (n + 1) * ss);
    let mut difat: Vec<usize> = (0..109).filter_map(|k| u32_at(b, 0x4C + 4 * k)).collect();
    let mut d = u32_at(b, 0x44)?;
    for _ in 0..u32_at(b, 0x48)?.min(64) {
        let s = sector(d)?;
        difat.extend((0..ss / 4 - 1).filter_map(|k| u32_at(s, 4 * k)));
        d = u32_at(s, ss - 4)?;
    }
    let mut fat = Vec::new();
    for &f in difat.iter().take(u32_at(b, 0x2C)?.min(4096)) {
        let s = sector(f)?;
        fat.extend((0..ss / 4).filter_map(|k| u32_at(s, 4 * k)));
    }
    let chain = |mut n: usize| -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..fat.len() {
            // Uma corrente em ciclo (arquivo estragado) não passa do tamanho do arquivo.
            if n >= 0xFFFF_FFFA || out.len() > b.len() {
                break;
            }
            let Some(s) = sector(n) else { break };
            out.extend_from_slice(s);
            n = fat.get(n).copied().unwrap_or(0xFFFF_FFFE);
        }
        out
    };
    let dirs = chain(u32_at(b, 0x30)?);
    let cutoff = u32_at(b, 0x38)?;
    let want: Vec<u16> = name.encode_utf16().collect();
    let entry = |k: usize| dirs.get(k * 128..(k + 1) * 128);
    let root = entry(0)?;
    for k in 1..dirs.len() / 128 {
        let e = entry(k)?;
        let n = u16_at(e, 64)?;
        if e[66] != 2 || n < 2 || n > 64 {
            continue;
        }
        let units: Vec<u16> = e[..n - 2].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        if units != want {
            continue;
        }
        let (start, size) = (u32_at(e, 116)?, u32_at(e, 120)?);
        let mut data = if size >= cutoff {
            chain(start)
        } else {
            // Fluxo pequeno: mora no "mini fluxo" da raiz, em blocos de `ms`.
            let mini = chain(u32_at(root, 116)?);
            let mf = if u32_at(b, 0x40)? > 0 { chain(u32_at(b, 0x3C)?) } else { Vec::new() };
            let mut out = Vec::new();
            let mut n = start;
            for _ in 0..mf.len() / 4 + 1 {
                if n >= 0xFFFF_FFFA {
                    break;
                }
                out.extend_from_slice(mini.get(n * ms..(n + 1) * ms)?);
                n = u32_at(&mf, n * 4)?;
            }
            out
        };
        if data.len() < size {
            return None;
        }
        data.truncate(size);
        return Some(data);
    }
    None
}

/// Um arquivo da lista do sistema.
#[derive(Debug, PartialEq)]
struct Dest {
    path: String,
    /// Posição entre os fixados.
    pin: Option<u32>,
    count: u32,
}

/// O fluxo `DestList`: cabeçalho de 32 bytes e as entradas, do uso mais novo
/// para o mais velho. A partir da versão 3 cada entrada tem a contagem de
/// usos e 4 bytes a mais no fim.
fn dest_list(d: &[u8]) -> Vec<Dest> {
    let mut out = Vec::new();
    let (Some(ver), Some(n)) = (u32_at(d, 0), u32_at(d, 4)) else { return out };
    let mut o = 32;
    for _ in 0..n.min(512) {
        let Some(pin) = u32_at(d, o + 108) else { break };
        let (count, at) = if ver >= 3 { (u32_at(d, o + 116).unwrap_or(0) as u32, o + 128) } else { (0, o + 112) };
        let Some(len) = u16_at(d, at) else { break };
        let Some(path) = d.get(at + 2..at + 2 + len * 2).map(utf16) else { break };
        o = at + 2 + len * 2 + if ver >= 3 { 4 } else { 0 };
        out.push(Dest { path, pin: (pin != 0xFFFF_FFFF).then_some(pin as u32), count });
    }
    out
}

/// Itens de lista (fixados, recentes, frequentes) que entram no menu.
const PER_LIST: usize = 8;

/// Os fixados e a categoria `known` (1 = frequentes, 2 = recentes) da lista
/// do sistema. `open` diz se o caminho dá para abrir (existe, não é programa).
fn system_lists(list: Vec<Dest>, known: &[u32], exists: impl Fn(&str) -> bool) -> Vec<Jump> {
    let item = |group: &str, path: &str| Jump {
        group: group.into(),
        title: std::path::Path::new(path.trim_end_matches('\\')).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.into()),
        target: String::new(),
        args: path.into(),
        dir: String::new(),
    };
    let list: Vec<Dest> = list.into_iter().filter(|d| exists(&d.path)).collect();
    let mut pinned: Vec<&Dest> = list.iter().filter(|d| d.pin.is_some()).collect();
    pinned.sort_by_key(|d| d.pin);
    let mut out: Vec<Jump> = pinned.iter().take(PER_LIST).map(|d| item("Fixados", &d.path)).collect();
    for &k in known {
        let mut rest: Vec<&Dest> = list.iter().filter(|d| d.pin.is_none()).collect();
        let group = if k == 1 {
            rest.sort_by(|a, b| b.count.cmp(&a.count));
            "Frequentes"
        } else {
            "Recentes"
        };
        out.extend(rest.iter().take(PER_LIST).map(|d| item(group, &d.path)));
    }
    out
}

/// Programa, script ou atalho: abrir pelo Windows rodaria em vez de abrir.
fn runs(path: &str) -> bool {
    let ext = std::path::Path::new(path).extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    ["exe", "com", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "msi", "msc", "scr", "lnk", "reg", "py", "pyw", "hta", "cpl", "jar"].contains(&ext.as_str())
}

/// As ações do app `path` (o que está na Dock: atalho, .exe ou app da Loja),
/// cujo programa é `target` (o .exe em minúsculas, ou "pkg:" para a Loja).
/// Primeiro pelo nome certo do arquivo; sem ele, procura o arquivo que cita o
/// programa (vale o mais recente).
/// `hwnds`: as janelas abertas do app, que podem dizer o nome dele.
#[cfg(windows)]
pub fn for_app(path: &str, target: &str, hwnds: &[isize]) -> Vec<Jump> {
    let Some(root) = std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join(r"Microsoft\Windows\Recent")) else { return Vec::new() };
    let mut ids: Vec<String> = hwnds.iter().filter_map(|&h| crate::system::window_app_id(h)).map(|a| app_id(&a)).collect();
    ids.extend(ids_for(path, target));
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    let custom = ids.iter().find_map(|id| std::fs::read(root.join(format!(r"CustomDestinations\{id}.customDestinations-ms"))).ok()).map(|b| parts(&b)).or_else(|| scan(&root.join("CustomDestinations"), target));
    let auto = ids.iter().find_map(|id| std::fs::read(root.join(format!(r"AutomaticDestinations\{id}.automaticDestinations-ms"))).ok()).and_then(|b| cfb_stream(&b, "DestList")).map(|d| dest_list(&d)).unwrap_or_default();
    // Sem arquivo próprio, o Windows mostra os recentes.
    let custom = custom.unwrap_or_else(|| vec![Part::Known(2)]);
    let known: Vec<u32> = custom.iter().filter_map(|p| if let Part::Known(k) = p { Some(*k) } else { None }).collect();
    let store = !target.ends_with(".exe");
    let open = |p: &str| {
        let local = p.as_bytes().get(1) == Some(&b':');
        // Pasta de rede fora do ar travaria: só unidades locais.
        local && (!store || !runs(p)) && std::path::Path::new(p).exists()
    };
    let resolved: Vec<Dest> = auto.into_iter().filter_map(|mut d| {
        if let Some(guid) = d.path.strip_prefix("knownfolder:") {
            d.path = known_folder(guid)?;
        }
        Some(d)
    }).collect();
    let mut lists = system_lists(resolved, &known, open);
    let app = if store { String::new() } else { target.to_string() };
    for j in &mut lists {
        // Abre com o próprio app (não com quem o Windows acha que abre aquele tipo).
        j.target = app.clone();
        if !store {
            j.args = format!("\"{}\"", j.args);
        }
    }
    // Fixados primeiro, depois as categorias do app no lugar em que ele as pôs.
    let (pinned, mut rest): (Vec<Jump>, Vec<Jump>) = lists.into_iter().partition(|j| j.group == "Fixados");
    let mut out = pinned;
    for p in custom {
        match p {
            Part::Jump(mut j) => {
                j.title = crate::system::indirect(&j.title);
                out.push(j);
            }
            Part::Known(k) => {
                let g = if k == 1 { "Frequentes" } else { "Recentes" };
                out.extend(rest.extract_if(.., |j| j.group == g));
            }
        }
    }
    out
}

/// Os AppUserModelIDs prováveis do app, já como nome de arquivo.
#[cfg(windows)]
fn ids_for(path: &str, target: &str) -> Vec<String> {
    use std::{collections::HashMap, sync::Mutex};
    // Procurar o atalho no Menu Iniciar custa: uma vez por app basta.
    static SEEN: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);
    let key = format!("{path}|{target}");
    if let Some(v) = SEEN.lock().ok().and_then(|m| m.as_ref()?.get(&key).cloned()) {
        return v;
    }
    let ids = find_ids(path, target);
    if let Ok(mut m) = SEEN.lock() {
        m.get_or_insert_with(HashMap::new).insert(key, ids.clone());
    }
    ids
}

#[cfg(windows)]
fn find_ids(path: &str, target: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let aumid = |p: &str| std::fs::read(p).ok().and_then(|b| link(&b, 0)).and_then(|(l, _)| l.aumid);
    if let Some(id) = path.strip_prefix(crate::start::STORE) {
        ids.push(app_id(id));
    } else if path.to_lowercase().ends_with(".lnk") {
        ids.extend(aumid(path).map(|a| app_id(&a)));
    } else if target.ends_with(r"\explorer.exe") {
        // O atalho do Explorador não aponta para o .exe: o nome dele é fixo.
        ids.push(app_id("Microsoft.Windows.Explorer"));
    } else if target.ends_with(".exe") {
        // App aberto sem estar na Dock: o atalho do Menu Iniciar que leva a ele diz o nome.
        for app in crate::dock::installed() {
            if app.path.to_lowercase().ends_with(".lnk") && crate::dock::target(&app.path).as_deref() == Some(target) {
                ids.extend(aumid(&app.path).map(|a| app_id(&a)));
            }
        }
    }
    if target.ends_with(".exe")
        && let Some(exe) = crate::dock::target(path).filter(|t| t.ends_with(".exe")).or(Some(target.to_string()))
    {
        let env = |k: &str| std::env::var(k).unwrap_or_default();
        let win = env("SystemRoot");
        let folders = [
            (format!(r"{win}\System32"), "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"),
            (format!(r"{win}\SysWOW64"), "{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}"),
            (env("ProgramFiles"), "{6D809377-6AF0-444B-8957-A3773F02200E}"),
            (env("ProgramFiles(x86)"), "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}"),
            (format!(r"{}\Programs", env("LOCALAPPDATA")), "{5CD7AEE2-2219-4A67-B85D-6C9CE15660CB}"),
            (env("LOCALAPPDATA"), "{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}"),
            (env("APPDATA"), "{3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}"),
            (win, "{F38BF404-1D43-42F2-9305-67DE0B28FC23}"),
        ];
        let folders: Vec<_> = folders.into_iter().filter(|(d, _)| !d.is_empty()).collect();
        ids.extend(exe_ids(&exe, &folders));
    }
    ids.dedup();
    ids
}

/// O arquivo de ações mais novo que cita o programa (apps cujo nome não deu certo).
#[cfg(windows)]
fn scan(dir: &std::path::Path, target: &str) -> Option<Vec<Part>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("customDestinations-ms")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().find_map(|(_, path)| {
        let p = parts(&std::fs::read(&path).ok()?);
        // O app é o dono do arquivo se as Tarefas (ou, sem elas, o primeiro item) apontam para ele.
        let jumps: Vec<&Jump> = p.iter().filter_map(|x| if let Part::Jump(j) = x { Some(j) } else { None }).collect();
        let owner = jumps.iter().find(|j| j.group.is_empty()).or(jumps.first())?;
        crate::start::same(target, &owner.target.to_lowercase()).then_some(p)
    })
}

/// "{GUID}" de uma pasta conhecida (Downloads, Documentos…) para o caminho dela.
#[cfg(windows)]
fn known_folder(guid: &str) -> Option<String> {
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;
    let g = guid.trim_matches(|c| c == '{' || c == '}');
    let hex = |r: std::ops::Range<usize>| u64::from_str_radix(g.get(r)?, 16).ok();
    let d4: Vec<u8> = [19..21, 21..23, 24..26, 26..28, 28..30, 30..32, 32..34, 34..36].into_iter().map(|r| hex(r).map(|v| v as u8)).collect::<Option<_>>()?;
    let id = windows_sys::core::GUID { data1: hex(0..8)? as u32, data2: hex(9..13)? as u16, data3: hex(14..18)? as u16, data4: d4.try_into().ok()? };
    let mut p = std::ptr::null_mut();
    // SAFETY: `id` vive durante a chamada; o texto devolvido é liberado por `take_text`.
    let ok = unsafe { SHGetKnownFolderPath(&id, 0, std::ptr::null_mut(), &mut p) } >= 0;
    let s = crate::com::take_text(p);
    (ok && !s.is_empty()).then_some(s)
}

#[cfg(not(windows))]
pub fn for_app(_: &str, _: &str, _: &[isize]) -> Vec<Jump> {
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
    #[test]
    fn nome_do_arquivo_e_o_crc_do_app() {
        assert_eq!(app_id(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe"), "9b9cdc69c1c24e2b");
        assert_eq!(app_id("Microsoft.Office.WINWORD.EXE.15"), "fb3b0dbfee58fac8");
        assert_eq!(app_id("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
        let folders = [(r"C:\Windows\System32".to_string(), "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"), (r"C:\Windows".to_string(), "{F38BF404-1D43-42F2-9305-67DE0B28FC23}")];
        let ids = exe_ids(r"C:\Windows\System32\notepad.exe", &folders);
        assert_eq!(ids[0], "9b9cdc69c1c24e2b");
        assert_eq!(ids.len(), 3);
        assert_eq!(exe_ids(r"C:\Windows\explorer.exe", &folders)[0], "1b4dd67f29cb1962");
    }

    fn dest(path: &str, pin: i32, count: u32) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[108..112].copy_from_slice(&pin.to_le_bytes());
        e[116..120].copy_from_slice(&count.to_le_bytes());
        e.extend((path.encode_utf16().count() as u16).to_le_bytes());
        e.extend(w(path));
        e.extend([0u8; 4]);
        e
    }

    fn destlist(items: &[(&str, i32, u32)]) -> Vec<u8> {
        let mut d = vec![0u8; 32];
        d[0..4].copy_from_slice(&6u32.to_le_bytes());
        d[4..8].copy_from_slice(&(items.len() as u32).to_le_bytes());
        for (p, pin, c) in items {
            d.extend(dest(p, *pin, *c));
        }
        d
    }

    /// Um arquivo composto mínimo (setores de 512) com um fluxo só.
    fn cfb(name: &str, data: &[u8], mini: bool) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
        h[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes());
        h[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
        h[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
        h[0x30..0x34].copy_from_slice(&1u32.to_le_bytes());
        h[0x38..0x3C].copy_from_slice(&4096u32.to_le_bytes());
        h[0x44..0x48].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
        for k in 0..109 {
            h[0x4C + 4 * k..0x50 + 4 * k].copy_from_slice(&if k == 0 { 0u32 } else { 0xFFFF_FFFF }.to_le_bytes());
        }
        // Setores: 0 FAT, 1 diretório, 2 MiniFAT (se houver), depois os dados.
        let body: Vec<u8> = data.iter().copied().chain(std::iter::repeat(0).take((512 - data.len() % 512) % 512)).collect();
        let n = body.len() / 512;
        let mut fat = vec![0xFFFF_FFFFu32; 128];
        fat[0] = 0xFFFF_FFFD;
        fat[1] = 0xFFFF_FFFE;
        let first = if mini { 3 } else { 2 };
        if mini {
            fat[2] = 0xFFFF_FFFE;
            h[0x3C..0x40].copy_from_slice(&2u32.to_le_bytes());
            h[0x40..0x44].copy_from_slice(&1u32.to_le_bytes());
        }
        for k in 0..n {
            fat[first + k] = if k + 1 == n { 0xFFFF_FFFE } else { (first + k + 1) as u32 };
        }
        let mut out = h;
        out.extend(fat.iter().flat_map(|v| v.to_le_bytes()));
        let entry = |nm: &str, kind: u8, start: u32, size: u32| {
            let mut e = vec![0u8; 128];
            let u = w(nm);
            e[..u.len()].copy_from_slice(&u);
            e[64..66].copy_from_slice(&((u.len() + 2) as u16).to_le_bytes());
            e[66] = kind;
            e[116..120].copy_from_slice(&start.to_le_bytes());
            e[120..124].copy_from_slice(&size.to_le_bytes());
            e
        };
        let mut dir = entry("Root Entry", 5, if mini { first as u32 } else { 0xFFFF_FFFE }, if mini { body.len() as u32 } else { 0 });
        dir.extend(entry(name, 2, if mini { 0 } else { first as u32 }, data.len() as u32));
        dir.resize(512, 0);
        out.extend(dir);
        if mini {
            let blocks = data.len().div_ceil(64);
            let mut mf = vec![0xFFFF_FFFFu32; 128];
            for k in 0..blocks {
                mf[k] = if k + 1 == blocks { 0xFFFF_FFFE } else { (k + 1) as u32 };
            }
            out.extend(mf.iter().flat_map(|v| v.to_le_bytes()));
        }
        out.extend(body);
        out
    }

    #[test]
    fn arquivo_estragado_nao_trava() {
        let data = vec![7u8; 5000];
        let good = cfb("DestList", &data, false);
        // Tamanho de setor que o formato não tem.
        for shift in [0u16, 1, 8, 16] {
            let mut bad = good.clone();
            bad[0x1E..0x20].copy_from_slice(&shift.to_le_bytes());
            assert!(cfb_stream(&bad, "DestList").is_none(), "setor {shift}");
        }
        // A corrente dos dados volta para o começo: termina, sem crescer além do arquivo.
        let mut cycle = good.clone();
        let fat_at = 512 + 4 * (2 + 9);
        cycle[fat_at..fat_at + 4].copy_from_slice(&2u32.to_le_bytes());
        let read = cfb_stream(&cycle, "DestList").unwrap_or_default();
        assert!(read.len() <= cycle.len());
        // Arquivo cortado no meio.
        assert!(cfb_stream(&good[..700], "DestList").is_none());
    }

    // Caminhos do Windows: fora dele `C:\docs\a.docx` não tem pasta.
    #[cfg(windows)]
    #[test]
    fn le_a_lista_do_sistema() {
        let d = destlist(&[(r"C:\docs\b.docx", -1, 1), (r"C:\docs\a.docx", 0, 9), (r"C:\docs\c.docx", -1, 5)]);
        for mini in [true, false] {
            let mut data = d.clone();
            if !mini {
                data.resize(5000, 0);
            }
            let read = cfb_stream(&cfb("DestList", &data, mini), "DestList").expect("fluxo");
            assert_eq!(read, data);
            assert!(cfb_stream(&cfb("DestList", &data, mini), "Outro").is_none());
        }
        let list = dest_list(&d);
        assert_eq!(list.len(), 3);
        assert_eq!(list[1], Dest { path: r"C:\docs\a.docx".into(), pin: Some(0), count: 9 });
        let all = |_: &str| true;
        let recent = system_lists(dest_list(&d), &[2], all);
        let names: Vec<_> = recent.iter().map(|j| (j.group.as_str(), j.title.as_str())).collect();
        assert_eq!(names, [("Fixados", "a.docx"), ("Recentes", "b.docx"), ("Recentes", "c.docx")]);
        let freq = system_lists(dest_list(&d), &[1], |p: &str| !p.ends_with("b.docx"));
        let names: Vec<_> = freq.iter().map(|j| j.title.as_str()).collect();
        assert_eq!(names, ["a.docx", "c.docx"]);
        assert!(cfb_stream(&[0u8; 600], "DestList").is_none());
        assert!(dest_list(&d[..60]).is_empty());
    }

    #[test]
    fn programa_na_lista_nao_abre_sozinho() {
        assert!(runs(r"C:\x\script.py") && runs(r"C:\x\setup.EXE"));
        assert!(!runs(r"C:\x\nota.txt") && !runs(r"C:\x\pasta"));
    }
}
