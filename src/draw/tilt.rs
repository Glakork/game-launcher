//! Perspective sampling is limited to the moving card, including its outline
//! and play glyph. Text in the rest of the window stays on the pixel grid.
use super::*;

#[inline]
fn blend(a: u32, b: u32, weight: u32) -> u32 {
    let part = |mask| ((a & mask) * (256 - weight) + (b & mask) * weight) >> 8 & mask;
    part(0xff00ff) | part(0x00ff00)
}

impl Canvas {
    pub fn tilt(&self, card: R, top: i32, x: f32, y: f32, lift: f32) {
        if lift < 0.015 {
            return;
        }
        let px = |v: i32| (v as f32 * self.scale).round() as i32;
        let (cw, ch) = self.pixels;
        let pad = px(8);
        let left = (px(card.x) - pad).max(0);
        let right = (px(card.x + card.w) + pad).min(cw);
        let upper = (px(card.y) - pad).max(px(top)).max(0);
        let lower = (px(card.y + card.h) + pad).min(ch);
        if right - left < 2 || lower - upper < 2 {
            return;
        }
        let w = (right - left) as usize;
        let h = (lower - upper) as usize;
        let pitch = cw as usize;
        // SAFETY: Canvas owns this top-down, 32-bit DIB. Synchronize GDI
        // before borrowing its pixel storage and do not draw until released.
        let pixels = unsafe {
            GdipFlush(self.g, FlushIntentionSync);
            Gdi::GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, pitch * ch as usize)
        };
        let start = upper as usize * pitch + left as usize;
        let mut source = Vec::with_capacity(w * h);
        for row in 0..h {
            let i = start + row * pitch;
            source.extend_from_slice(&pixels[i..i + w]);
        }
        let rx = self.scale * card.w as f32 * 0.5;
        let ry = self.scale * card.h as f32 * 0.5;
        let cx = px(card.x) as f32 + rx - left as f32 - 0.5;
        let cy = px(card.y) as f32 + ry - upper as f32 - 0.5;
        // The local depth plane increases towards the pointer. Limit the
        // nearest corner's displacement so the card cannot obscure its title.
        let depth = lift * (12.5 / card.h as f32).min(0.065) / (x.abs() + y.abs()).max(1.);
        let ax = depth * x;
        let ay = depth * y;
        let sx = 1. + lift * 0.014 * x * x;
        let sy = 1. + lift * 0.012 * y * y;
        for row in 0..h {
            let dy = row as f32 - cy;
            let v = dy / ry;
            let dy2 = (v - y) * (v - y);
            let dst = &mut pixels[start + row * pitch..start + row * pitch + w];
            for (col, out) in dst.iter_mut().enumerate() {
                let dx = col as f32 - cx;
                let u = dx / rx;
                let z = 1. / (1. + ax * u + ay * v);
                let a = (cx + dx * sx * z).clamp(0., (w - 1) as f32);
                let b = (cy + dy * sy * z).clamp(0., (h - 1) as f32);
                let ix = (a as usize).min(w - 2);
                let iy = (b as usize).min(h - 2);
                let wx = ((a - ix as f32) * 256.) as u32;
                let wy = ((b - iy as f32) * 256.) as u32;
                let i = iy * w + ix;
                let sample = blend(
                    blend(source[i], source[i + 1], wx),
                    blend(source[i + w], source[i + w + 1], wx),
                    wy,
                );
                let shine = (1. - 0.68 * ((u - x) * (u - x) + dy2)).max(0.);
                let edge = ((rx - (a - cx).abs()).min(ry - (b - cy).abs()) / (12. * self.scale))
                    .clamp(0., 1.);
                *out = blend(sample, 0xf0f5ff, (38. * shine * shine * edge * lift) as u32);
            }
        }
    }
}
