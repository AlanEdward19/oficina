//! O papel de parede em miniatura, para o vidro da Dock. A janela dela é
//! transparente e a página não enxerga o que está atrás: em vez de vidro sujo,
//! a barra ganha uma amostra desfocada do papel de parede, como o Mica do
//! Windows 11. É uma imagem parada: não custa nada por quadro.

use std::{path::PathBuf, time::SystemTime};
#[cfg(windows)]
use std::path::Path;

/// Largura da miniatura. A página ainda desfoca: mais que isso não aparece.
#[cfg(windows)]
const WIDTH: u32 = 320;

/// O que identifica o papel de parede de agora; mudou, é hora de outra amostra.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Stamp {
    path: Option<PathBuf>,
    at: Option<SystemTime>,
    color: u32,
    /// Como o Windows encaixa a foto: 0 centro, 1 lado a lado, 2 esticar,
    /// 3 ajustar, 4 preencher, 5 uma foto só por todos os monitores.
    fit: i32,
}

/// Um monitor, em pixels: (x, y, largura, altura).
pub type Area = (f64, f64, f64, f64);

/// O papel de parede de cada monitor (o Windows aceita um por monitor, rodízio
/// de fotos e os Destaques, que trocam sozinhos).
#[cfg(windows)]
pub fn stamps(areas: &[Area]) -> Vec<Stamp> {
    use crate::com::{Com, take_text};
    use std::ffi::c_void;
    use windows_sys::{Win32::Foundation::RECT, core::GUID};
    const WALLPAPER: GUID = GUID::from_u128(0xc2cf3110_460e_4fc1_b9d0_8a1c0c9cc4bd);
    const IID_WALLPAPER: GUID = GUID::from_u128(0xb92b56a9_8b55_4e14_9a89_0199bbb6f93b);
    let whole = stamp();
    let mut out = vec![whole.clone(); areas.len()];
    crate::dock::com_init();
    let Some(w) = Com::create(WALLPAPER, IID_WALLPAPER) else { return out };
    // SAFETY: posições dos métodos de IDesktopWallpaper: GetWallpaper 4,
    // GetMonitorDevicePathAt 5, GetMonitorDevicePathCount 6, GetMonitorRECT 7 e GetPosition 11.
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut u16) -> i32 = w.method(4);
        let at: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32 = w.method(5);
        let count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 = w.method(6);
        let rect: unsafe extern "system" fn(*mut c_void, *const u16, *mut RECT) -> i32 = w.method(7);
        let position: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 = w.method(11);
        let (mut n, mut fit) = (0u32, 4i32);
        if count(w.raw(), &mut n) < 0 || position(w.raw(), &mut fit) < 0 {
            return out;
        }
        for s in &mut out {
            s.fit = fit;
        }
        for i in 0..n.min(16) {
            let mut id = std::ptr::null_mut();
            if at(w.raw(), i, &mut id) < 0 {
                continue;
            }
            let id = crate::com::wide(&take_text(id));
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // S_FALSE: monitor que o Windows lembra, mas não está ligado.
            if rect(w.raw(), id.as_ptr(), &mut r) != 0 {
                continue;
            }
            let Some(k) = areas.iter().position(|a| a.0 as i32 == r.left && a.1 as i32 == r.top) else { continue };
            let mut file = std::ptr::null_mut();
            if get(w.raw(), id.as_ptr(), &mut file) < 0 {
                continue;
            }
            let file = PathBuf::from(take_text(file));
            if file.as_os_str().is_empty() {
                // Cor lisa neste monitor.
                out[k].path = None;
                out[k].at = None;
            } else if file.is_file() {
                out[k].at = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
                out[k].path = Some(file);
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn stamps(areas: &[Area]) -> Vec<Stamp> {
    vec![Stamp::default(); areas.len()]
}

/// A chamada que entrega a amostra à página: imagem, encaixe, cor de fundo,
/// tamanho da foto e, numa foto só por todos os monitores, onde ela começa.
pub fn script(s: &Stamp, area: Area, all: &[Area], scale: f64) -> Option<String> {
    // Formato que o GDI+ não lê (WebP, HEIC): vale a cópia em JPEG que o Windows mostra.
    let (png, w, h) = sample(s).or_else(|| sample(&stamp()))?;
    let [r, g, b, _] = s.color.to_le_bytes();
    let left = all.iter().map(|a| a.0).fold(area.0, f64::min);
    let top = all.iter().map(|a| a.1).fold(area.1, f64::min);
    let right = all.iter().map(|a| a.0 + a.2).fold(area.0 + area.2, f64::max);
    let bottom = all.iter().map(|a| a.1 + a.3).fold(area.1 + area.3, f64::max);
    let info = serde_json::json!({
        "fit": if s.path.is_some() { s.fit } else { 2 }, "color": format!("#{r:02x}{g:02x}{b:02x}"), "w": w as f64 / scale, "h": h as f64 / scale,
        "span": [(left - area.0) / scale, (top - area.1) / scale, (right - left) / scale, (bottom - top) / scale],
    });
    Some(format!("Dock.wall(\"data:image/png;base64,{}\",{info})", crate::dock::base64(&png)))
}

#[cfg(windows)]
fn stamp() -> Stamp {
    use windows_sys::Win32::{
        Graphics::Gdi::{COLOR_DESKTOP, GetSysColor},
        UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW},
    };
    let mut buf = [0u16; 520];
    // SAFETY: o tamanho informado é o do buffer; GetSysColor só lê.
    let (ok, color) = unsafe { (SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr() as _, 0) != 0, GetSysColor(COLOR_DESKTOP)) };
    let len = buf.iter().position(|c| *c == 0).unwrap_or(0);
    if !ok || len == 0 {
        return Stamp { path: None, at: None, color, fit: 4 };
    }
    // A cópia que o próprio Windows mostra vale mais: segue o rodízio de fotos
    // e já vem em JPEG, seja qual for o formato do original.
    let copy = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"));
    let path = copy.filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])));
    let at = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    Stamp { path: Some(path), at, color, fit: 4 }
}

#[cfg(not(windows))]
fn stamp() -> Stamp {
    Stamp::default()
}

/// A miniatura em PNG e o tamanho da foto original. Sem imagem (cor lisa), um ponto da cor da área de trabalho.
#[cfg(windows)]
fn sample(s: &Stamp) -> Option<(Vec<u8>, u32, u32)> {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let Some(path) = &s.path else {
        let [r, g, b, _] = s.color.to_le_bytes();
        return Some((crate::dock::png(1, 1, &[r, g, b, 255]), 1, 1));
    };
    thumb(path, WIDTH)
}

/// Uma imagem do disco reduzida para `max` de largura (no máximo), em PNG, e o tamanho original.
#[cfg(windows)]
pub fn thumb(path: &Path, max: u32) -> Option<(Vec<u8>, u32, u32)> {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: cada objeto do GDI+ é solto antes de desligá-lo, e o buffer da
    // miniatura vive mais que o bitmap que escreve nele.
    unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != 0 {
            return None;
        }
        let mut png = None;
        let mut src = std::ptr::null_mut();
        if GdipCreateBitmapFromFile(wide.as_ptr(), &mut src) == 0 {
            let (mut w, mut h) = (0u32, 0u32);
            GdipGetImageWidth(src as _, &mut w);
            GdipGetImageHeight(src as _, &mut h);
            if w > 0 && h > 0 {
                let tw = max.min(w);
                let th = ((h as u64 * tw as u64 / w as u64) as u32).clamp(1, max * 2);
                let mut px = vec![0u8; (tw * th * 4) as usize];
                const ARGB32: i32 = 0x0026_200A;
                let mut size = None;
                let mut dst = std::ptr::null_mut();
                if GdipCreateBitmapFromScan0(tw as i32, th as i32, (tw * 4) as i32, ARGB32, px.as_mut_ptr(), &mut dst) == 0 {
                    let mut g = std::ptr::null_mut();
                    if GdipGetImageGraphicsContext(dst as _, &mut g) == 0 {
                        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
                        let drawn = GdipDrawImageRectI(g, src as _, 0, 0, tw as i32, th as i32) == 0;
                        GdipDeleteGraphics(g);
                        size = drawn.then_some((tw, th));
                    }
                    GdipDisposeImage(dst as _);
                }
                // BGRA para RGBA, sem transparência.
                for p in px.chunks_exact_mut(4) {
                    p.swap(0, 2);
                    p[3] = 255;
                }
                png = size.map(|(tw, th)| (crate::dock::png(tw, th, &px), w, h));
            }
            GdipDisposeImage(src as _);
        }
        GdiplusShutdown(token);
        png
    }
}

#[cfg(not(windows))]
fn sample(_s: &Stamp) -> Option<(Vec<u8>, u32, u32)> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn amostra_de_cor_lisa_e_de_arquivo_que_nao_existe() {
        let lisa = Stamp { path: None, at: None, color: 0x0000_80FF, fit: 4 };
        assert!(sample(&lisa).is_some_and(|(p, ..)| p.starts_with(&[0x89, b'P', b'N', b'G'])));
        let falta = Stamp { path: Some(PathBuf::from(r"C:\nao\existe.jpg")), at: None, color: 0, fit: 4 };
        assert!(sample(&falta).is_none());
    }

    #[test]
    fn reduz_uma_imagem_de_verdade() {
        let file = std::env::temp_dir().join(format!("oficina-papel-{}.png", std::process::id()));
        let px = [200u8, 40, 10, 255].repeat(640 * 180);
        std::fs::write(&file, crate::dock::png(640, 180, &px)).unwrap();
        let (out, w, h) = sample(&Stamp { path: Some(file.clone()), at: None, color: 0, fit: 4 }).unwrap();
        assert_eq!((w, h), (640, 180));
        let _ = std::fs::remove_file(file);
        assert_eq!(u32::from_be_bytes(out[16..20].try_into().unwrap()), 320);
        assert_eq!(u32::from_be_bytes(out[20..24].try_into().unwrap()), 90);
    }

    #[test]
    fn foto_por_todos_os_monitores_comeca_no_primeiro() {
        let s = Stamp { path: None, at: None, color: 0x0030_2010, fit: 5 };
        let all = [(0.0, 0.0, 1920.0, 1080.0), (1920.0, 0.0, 2560.0, 1440.0)];
        let js = script(&s, all[1], &all, 1.0).unwrap();
        assert!(js.contains("[-1920.0,0.0,4480.0,1440.0]"), "{js}");
        assert!(js.contains("#102030"));
    }
}
