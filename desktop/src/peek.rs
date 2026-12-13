//! Prévia das janelas ao passar o mouse num app aberto da Dock: miniaturas
//! vivas do próprio Windows (DWM), como as da barra de tarefas. Nada é
//! capturado nem guardado, e o título das janelas não é lido.

/// Retângulo (esquerda, topo, direita, baixo) em px físicos.
pub type Rect = (i32, i32, i32, i32);

/// Até quantas janelas de um app a prévia mostra.
pub const MAX: usize = 6;

/// Onde cada miniatura fica dentro da prévia e o tamanho da prévia, em px
/// físicos. `sizes` são os tamanhos das janelas; cada uma cabe numa caixa de
/// `max_w` × `max_h` sem distorcer. De lado (`vertical`), empilha.
pub fn layout(sizes: &[(f64, f64)], max_w: f64, max_h: f64, gap: f64, pad: f64, vertical: bool) -> (Vec<Rect>, (i32, i32)) {
    let fit: Vec<(f64, f64)> = sizes
        .iter()
        .map(|&(w, h)| {
            let (w, h) = (w.max(1.0), h.max(1.0));
            let k = (max_w / w).min(max_h / h).min(1.0);
            ((w * k).round(), (h * k).round())
        })
        .collect();
    let cross = fit.iter().map(|&(w, h)| if vertical { w } else { h }).fold(0.0, f64::max);
    let mut at = pad;
    let mut rects = Vec::with_capacity(fit.len());
    for &(w, h) in &fit {
        let (x, y) = if vertical { (pad + (cross - w) / 2.0, at) } else { (at, pad + (cross - h) / 2.0) };
        rects.push((x as i32, y as i32, (x + w) as i32, (y + h) as i32));
        at += if vertical { h } else { w } + gap;
    }
    let along = (at - gap + pad).max(2.0 * pad) as i32;
    let across = (cross + 2.0 * pad) as i32;
    (rects, if vertical { (across, along) } else { (along, across) })
}

/// Qual miniatura está sob o ponto (px físicos, na área da prévia).
pub fn hit(rects: &[Rect], x: f64, y: f64) -> Option<usize> {
    rects.iter().position(|&(l, t, r, b)| x >= l as f64 && x < r as f64 && y >= t as f64 && y < b as f64)
}

/// A prévia aberta: as miniaturas registradas e onde estão.
#[derive(Default)]
pub struct Peek {
    /// (miniatura do DWM, janela de origem)
    thumbs: Vec<(isize, isize)>,
    pub rects: Vec<Rect>,
    hovered: Option<usize>,
    pub shown: bool,
}

impl Peek {
    /// A janela sob o ponto, se houver.
    pub fn window_at(&self, x: f64, y: f64) -> Option<isize> {
        hit(&self.rects, x, y).and_then(|i| self.thumbs.get(i)).map(|t| t.1)
    }
}

#[cfg(windows)]
mod imp {
    use super::{Peek, layout};
    use windows_sys::Win32::{
        Foundation::{HWND, RECT, SIZE},
        Graphics::Dwm::{
            DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmExtendFrameIntoClientArea,
            DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmSetWindowAttribute, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
        },
        UI::{
            Controls::MARGINS,
            WindowsAndMessaging::{HWND_TOPMOST, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow},
        },
    };

    /// Prepara a janela da prévia: vidro do sistema (Windows 11) e cantos
    /// arredondados. Em versões sem isso, fica escura, o que também serve.
    pub fn prepare(dest: isize) {
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_ROUND: u32 = 2;
        const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
        const DWMSBT_TRANSIENTWINDOW: u32 = 3;
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        // SAFETY: hwnd da nossa própria janela; atributos que a versão do
        // Windows não conhece só fazem a chamada falhar.
        unsafe {
            let margins = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            DwmExtendFrameIntoClientArea(dest as HWND, &margins);
            for (attr, v) in [(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND), (DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW), (DWMWA_USE_IMMERSIVE_DARK_MODE, 1)] {
                DwmSetWindowAttribute(dest as HWND, attr, &v as *const u32 as _, 4);
            }
        }
    }

    fn props(rect: super::Rect, opacity: u8) -> DWM_THUMBNAIL_PROPERTIES {
        DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT { left: rect.0, top: rect.1, right: rect.2, bottom: rect.3 },
            rcSource: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            opacity,
            fVisible: 1,
            fSourceClientAreaOnly: 0,
        }
    }

    impl Peek {
        /// Mostra as janelas `hwnds` na prévia `dest`, perto de `anchor` (o
        /// ícone, em px físicos da tela). `side`: 0 embaixo, 1 esquerda, 2 direita, 3 em cima.
        /// `bounds` é a área do monitor, para não sair dela.
        pub fn show(&mut self, dest: isize, hwnds: &[isize], scale: f64, anchor: (f64, f64, f64, f64), side: u8, bounds: (f64, f64, f64, f64)) {
            self.clear();
            let mut sizes = Vec::new();
            for &h in hwnds.iter().take(super::MAX) {
                let mut id: isize = 0;
                // SAFETY: as duas janelas existem (a de origem pode fechar a
                // qualquer momento: aí o registro só falha).
                if unsafe { DwmRegisterThumbnail(dest as HWND, h as HWND, &mut id) } != 0 {
                    continue;
                }
                let mut s = SIZE { cx: 0, cy: 0 };
                // SAFETY: id acabou de ser registrado.
                unsafe { DwmQueryThumbnailSourceSize(id, &mut s) };
                if s.cx <= 0 || s.cy <= 0 {
                    // SAFETY: id registrado acima.
                    unsafe { DwmUnregisterThumbnail(id) };
                    continue;
                }
                self.thumbs.push((id, h));
                sizes.push((s.cx as f64, s.cy as f64));
            }
            if self.thumbs.is_empty() {
                self.hide(dest);
                return;
            }
            let (rects, (w, h)) = layout(&sizes, 220.0 * scale, 140.0 * scale, 10.0 * scale, 10.0 * scale, side == 1 || side == 2);
            for (i, r) in rects.iter().enumerate() {
                let p = props(*r, 255);
                // SAFETY: miniatura registrada nesta mesma chamada.
                unsafe { DwmUpdateThumbnailProperties(self.thumbs[i].0, &p) };
            }
            self.rects = rects;
            self.hovered = None;
            let (ax, ay, aw, ah) = anchor;
            let gap = 8.0 * scale;
            let (w, h) = (w as f64, h as f64);
            let (x, y) = match side {
                1 => (ax + aw + gap, ay + ah / 2.0 - h / 2.0),
                2 => (ax - w - gap, ay + ah / 2.0 - h / 2.0),
                3 => (ax + aw / 2.0 - w / 2.0, ay + ah + gap),
                _ => (ax + aw / 2.0 - w / 2.0, ay - h - gap),
            };
            let (bx, by, bw, bh) = bounds;
            let x = x.clamp(bx + 4.0, (bx + bw - w - 4.0).max(bx + 4.0));
            let y = y.clamp(by + 4.0, (by + bh - h - 4.0).max(by + 4.0));
            // SAFETY: nossa janela; mostra por cima sem roubar o foco do app.
            unsafe { SetWindowPos(dest as HWND, HWND_TOPMOST, x as i32, y as i32, w as i32, h as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW) };
            self.shown = true;
        }

        /// Destaca a miniatura sob o mouse apagando um pouco as outras.
        pub fn hover(&mut self, i: Option<usize>) {
            if i == self.hovered || self.thumbs.len() < 2 {
                return;
            }
            self.hovered = i;
            for (j, (id, _)) in self.thumbs.iter().enumerate() {
                let p = props(self.rects[j], if i.is_none() || i == Some(j) { 255 } else { 170 });
                // SAFETY: miniaturas registradas enquanto a prévia está aberta.
                unsafe { DwmUpdateThumbnailProperties(*id, &p) };
            }
        }

        fn clear(&mut self) {
            for (id, _) in self.thumbs.drain(..) {
                // SAFETY: cada id foi registrado e ainda não foi desfeito.
                unsafe { DwmUnregisterThumbnail(id) };
            }
            self.rects.clear();
        }

        pub fn hide(&mut self, dest: isize) {
            self.clear();
            if self.shown {
                // SAFETY: nossa janela.
                unsafe { ShowWindow(dest as HWND, SW_HIDE) };
            }
            self.shown = false;
        }
    }
}

#[cfg(windows)]
pub use imp::prepare;

#[cfg(not(windows))]
pub fn prepare(_dest: isize) {}

#[cfg(not(windows))]
impl Peek {
    pub fn show(&mut self, _dest: isize, _hwnds: &[isize], _scale: f64, _anchor: (f64, f64, f64, f64), _side: u8, _bounds: (f64, f64, f64, f64)) {}
    pub fn hover(&mut self, _i: Option<usize>) {}
    pub fn hide(&mut self, _dest: isize) {
        self.shown = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn miniaturas_lado_a_lado() {
        // Uma janela larga e uma em pé, numa caixa de 220×140 com folga de 10.
        let (r, size) = layout(&[(1920.0, 1080.0), (600.0, 900.0)], 220.0, 140.0, 10.0, 10.0, false);
        assert_eq!(r[0], (10, 18, 230, 142)); // 220×124, centrada nos 140 da outra
        assert_eq!(r[1], (240, 10, 333, 150)); // 93×140
        assert_eq!(size, (343, 160));
        assert_eq!(hit(&r, 100.0, 50.0), Some(0));
        assert_eq!(hit(&r, 235.0, 50.0), None);
    }

    #[test]
    fn miniaturas_empilhadas_de_lado() {
        let (r, size) = layout(&[(800.0, 600.0), (800.0, 600.0)], 220.0, 140.0, 10.0, 10.0, true);
        assert_eq!(r[0], (10, 10, 197, 150));
        assert_eq!(r[1], (10, 160, 197, 300));
        assert_eq!(size, (207, 310));
    }

    #[test]
    fn janela_pequena_nao_cresce() {
        let (r, _) = layout(&[(100.0, 50.0)], 220.0, 140.0, 10.0, 10.0, false);
        assert_eq!(r[0], (10, 10, 110, 60));
    }
}
