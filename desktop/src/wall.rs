//! O papel de parede em miniatura, para o vidro da Dock. A janela dela é
//! transparente e a página não enxerga o que está atrás: em vez de vidro sujo,
//! a barra ganha uma amostra desfocada do papel de parede, como o Mica do
//! Windows 11. É uma imagem parada: não custa nada por quadro.

use std::{path::PathBuf, time::SystemTime};

/// Largura da miniatura. A página ainda desfoca: mais que isso não aparece.
#[cfg(windows)]
const WIDTH: u32 = 320;

/// O que identifica o papel de parede de agora; mudou, é hora de outra amostra.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Stamp {
    path: Option<PathBuf>,
    at: Option<SystemTime>,
    color: u32,
}

#[cfg(windows)]
pub fn stamp() -> Stamp {
    use windows_sys::Win32::{
        Graphics::Gdi::{COLOR_DESKTOP, GetSysColor},
        UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW},
    };
    let mut buf = [0u16; 520];
    // SAFETY: o tamanho informado é o do buffer; GetSysColor só lê.
    let (ok, color) = unsafe { (SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr() as _, 0) != 0, GetSysColor(COLOR_DESKTOP)) };
    let len = buf.iter().position(|c| *c == 0).unwrap_or(0);
    if !ok || len == 0 {
        return Stamp { path: None, at: None, color };
    }
    // A cópia que o próprio Windows mostra vale mais: segue o rodízio de fotos
    // e já vem em JPEG, seja qual for o formato do original.
    let copy = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"));
    let path = copy.filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])));
    let at = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    Stamp { path: Some(path), at, color }
}

#[cfg(not(windows))]
pub fn stamp() -> Stamp {
    Stamp::default()
}

/// A miniatura em PNG. Sem imagem (cor lisa), um ponto da cor da área de trabalho.
#[cfg(windows)]
pub fn sample(s: &Stamp) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let Some(path) = &s.path else {
        let [r, g, b, _] = s.color.to_le_bytes();
        return Some(crate::dock::png(1, 1, &[r, g, b, 255]));
    };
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
                let tw = WIDTH.min(w);
                let th = ((h as u64 * tw as u64 / w as u64) as u32).clamp(1, WIDTH * 2);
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
                png = size.map(|(w, h)| crate::dock::png(w, h, &px));
            }
            GdipDisposeImage(src as _);
        }
        GdiplusShutdown(token);
        png
    }
}

#[cfg(not(windows))]
pub fn sample(_s: &Stamp) -> Option<Vec<u8>> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn amostra_de_cor_lisa_e_de_arquivo_que_nao_existe() {
        let lisa = Stamp { path: None, at: None, color: 0x0000_80FF };
        assert!(sample(&lisa).is_some_and(|p| p.starts_with(&[0x89, b'P', b'N', b'G'])));
        let falta = Stamp { path: Some(PathBuf::from(r"C:\nao\existe.jpg")), at: None, color: 0 };
        assert!(sample(&falta).is_none());
    }

    #[test]
    fn reduz_uma_imagem_de_verdade() {
        let file = std::env::temp_dir().join(format!("oficina-papel-{}.png", std::process::id()));
        let px = [200u8, 40, 10, 255].repeat(640 * 180);
        std::fs::write(&file, crate::dock::png(640, 180, &px)).unwrap();
        let out = sample(&Stamp { path: Some(file.clone()), at: None, color: 0 }).unwrap();
        let _ = std::fs::remove_file(file);
        assert_eq!(u32::from_be_bytes(out[16..20].try_into().unwrap()), 320);
        assert_eq!(u32::from_be_bytes(out[20..24].try_into().unwrap()), 90);
    }
}
