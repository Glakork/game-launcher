use super::*;
use std::time::{Duration, Instant};

/// Distances and pinned edges are logical pixels. Moving snapshots in whole
/// device pixels keeps text sharp even at fractional Windows scaling.
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    pub duration: Duration,
    pub pinned: (i32, i32),
    pub rise: i32,
    pub dismiss: bool,
}

impl Transition {
    // Translation settles a little later than opacity. No delay or bounce.
    // Dismissal moves the old page down, revealing the stationary grid.
    fn pose(&self, t: f32) -> (f32, f32) {
        if self.dismiss {
            let distance = t * (0.5 + 0.5 * t);
            (self.rise as f32 * distance, (1. - t) * (1. - 0.35 * t))
        } else if self.rise == 0 {
            (0., t)
        } else {
            let remaining = 1. - t;
            let offset = remaining * remaining * (1. - 0.45 * t);
            let fade = (1. - t / 0.78).max(0.);
            (self.rise as f32 * offset, 1. - fade * fade)
        }
    }
}

pub struct Slide {
    previous: Canvas,
    buffer: Canvas,
    start: Instant,
    effect: Transition,
}

impl Slide {
    pub fn new(previous: Canvas, next: &Canvas, effect: Transition) -> Self {
        let (w, h) = next.pixels;
        let buffer = Canvas::new(w, h, next.scale);
        // Image decoding and the initial paint shouldn't eat the animation.
        unsafe {
            GdipFlush(previous.g, FlushIntentionSync);
            GdipFlush(next.g, FlushIntentionSync);
        }
        Self {
            previous,
            buffer,
            start: Instant::now(),
            effect,
        }
    }

    pub fn finished(&self, next: &Canvas) -> bool {
        self.start.elapsed() >= self.effect.duration
            || next.pixels != self.previous.pixels
            || next.scale != self.buffer.scale
    }

    pub fn present(&self, next: &Canvas, dc: HDC) {
        let t = self.start.elapsed().as_secs_f32() / self.effect.duration.as_secs_f32();
        self.compose(next, t.min(1.));
        self.buffer.present(dc);
    }

    // Reversing direction mid-transition should start from the last visible
    // frame, even when another selection is still sliding in.
    pub fn into_frame(self) -> Canvas {
        self.buffer
    }

    #[cfg(test)]
    pub fn preview(&self, next: &Canvas, t: f32) -> &Canvas {
        self.compose(next, t);
        &self.buffer
    }

    fn compose(&self, next: &Canvas, t: f32) {
        let (w, h) = next.pixels;
        let px = |n: i32| (n as f32 * next.scale).round() as i32;
        let (x, y) = (px(self.effect.pinned.0), px(self.effect.pinned.1));
        let (distance, opacity) = self.effect.pose(t);
        let shift = (next.scale * distance).round() as i32;
        let (base, layer) = if self.effect.dismiss {
            (next, &self.previous)
        } else {
            (&self.previous, next)
        };
        let weight = (opacity * 256.).round() as u32;
        // The three owned top-down DIBs have the same physical dimensions.
        // Finish pending GDI writes before accessing their pixel storage.
        assert_eq!(self.previous.pixels, next.pixels);
        assert_ne!(self.buffer.bits, next.bits);
        let len = w as usize * h as usize;
        let (dest, old, new) = unsafe {
            GdipFlush(next.g, FlushIntentionSync);
            Gdi::GdiFlush();
            (
                std::slice::from_raw_parts_mut(self.buffer.bits, len),
                std::slice::from_raw_parts(base.bits, len),
                std::slice::from_raw_parts(layer.bits, len),
            )
        };
        let pitch = w as usize;
        let pinned = x as usize;
        for (i, row) in dest.chunks_exact_mut(pitch).enumerate() {
            let k = i * pitch;
            let source = i as i32 - shift;
            let under = &old[k..k + pitch];
            if i < y as usize || pinned > 0 {
                let chrome = if self.effect.dismiss {
                    under
                } else {
                    &new[k..k + pitch]
                };
                if i < y as usize {
                    row.copy_from_slice(chrome);
                    continue;
                }
                row[..pinned].copy_from_slice(&chrome[..pinned]);
            }
            if weight == 0 || source < y || source >= h {
                row[pinned..].copy_from_slice(&under[pinned..]);
            } else {
                let start = source as usize * pitch;
                let over = &new[start + pinned..start + pitch];
                if weight == 256 {
                    row[pinned..].copy_from_slice(over);
                } else {
                    blend_row(&mut row[pinned..], &under[pinned..], over, weight);
                }
            }
        }
    }
}

// Interpolate both snapshots in one pass. GDI only displays RGB, so
// the scalar tail can ignore the unused alpha byte.
fn blend_row(dest: &mut [u32], base: &[u32], layer: &[u32], weight: u32) {
    #[cfg(target_arch = "x86_64")]
    let n = {
        use std::arch::x86_64::*;
        // SSE2 is baseline on Windows x64. Unpack four BGRA pixels into
        // 16-bit lanes. The weighted sum never exceeds 255 * 256.
        let count = dest.len() / 4 * 4;
        assert_eq!(base.len(), dest.len());
        assert_eq!(layer.len(), dest.len());
        unsafe {
            let zero = _mm_setzero_si128();
            let amount = _mm_set1_epi16(weight as i16);
            let mix = |a, b| {
                _mm_srli_epi16::<8>(_mm_add_epi16(
                    _mm_slli_epi16::<8>(a),
                    _mm_mullo_epi16(_mm_sub_epi16(b, a), amount),
                ))
            };
            for i in (0..count).step_by(4) {
                let a = _mm_loadu_si128(base.as_ptr().add(i).cast());
                let b = _mm_loadu_si128(layer.as_ptr().add(i).cast());
                let lo = mix(_mm_unpacklo_epi8(a, zero), _mm_unpacklo_epi8(b, zero));
                let hi = mix(_mm_unpackhi_epi8(a, zero), _mm_unpackhi_epi8(b, zero));
                _mm_storeu_si128(dest.as_mut_ptr().add(i).cast(), _mm_packus_epi16(lo, hi));
            }
        }
        count
    };
    #[cfg(not(target_arch = "x86_64"))]
    let n = 0;
    for ((out, &a), &b) in dest[n..].iter_mut().zip(&base[n..]).zip(&layer[n..]) {
        let blend = |mask| (((a & mask) * (256 - weight) + (b & mask) * weight) >> 8) & mask;
        *out = blend(0xff00ff) | blend(0x00ff00);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(c: &Canvas, x: i32, y: i32) -> u32 {
        unsafe {
            GdipFlush(c.g, FlushIntentionSync);
            Gdi::GetPixel(c.dc, x, y)
        }
    }

    #[test]
    fn blend_matches_integer_interpolation_including_odd_widths() {
        let a = [
            0x00ff00ff, 0xff010307, 0xffffff00, 0xffeeee00, 0x00f17413, 0, 0xffffffff,
        ];
        let b = [
            0xff00ff00, 0xffafe5d3, 0x000067ff, 0x05030400, 0x0bff00cc, 0xffffffff, 0,
        ];
        for weight in 0..=256 {
            let mut dest = [0; 7];
            blend_row(&mut dest, &a, &b, weight);
            for i in 0..dest.len() {
                for shift in [0, 8, 16] {
                    let component = |n: u32| (n >> shift) & 255u32;
                    assert_eq!(
                        component(dest[i]),
                        (component(a[i]) * (256 - weight) + component(b[i]) * weight) / 256
                    );
                }
            }
        }
    }
    #[test]
    fn focus_rises_on_entry_and_drops_on_dismissal() {
        let effect = Transition {
            duration: Duration::from_millis(185),
            pinned: (0, 78),
            rise: 40,
            dismiss: false,
        };
        let back = Transition {
            dismiss: true,
            ..effect
        };
        assert_eq!(effect.pose(0.), (40., 0.));
        assert_eq!(effect.pose(1.), (0., 1.));
        assert_eq!(back.pose(0.), (0., 1.));
        assert_eq!(back.pose(1.), (40., 0.));
        for i in 1..=100 {
            let t = i as f32 / 100.;
            let prev = (i - 1) as f32 / 100.;
            assert!(effect.pose(t).0 < effect.pose(prev).0);
            assert!(effect.pose(t).1 >= effect.pose(prev).1);
            assert!(back.pose(t).0 > back.pose(prev).0);
            assert!(back.pose(t).1 < back.pose(prev).1);
        }
        let (height, alpha) = effect.pose(0.5);
        assert!(height < 10. && alpha > 0.8);
    }

    #[test]
    fn slides_pin_chrome_blend_frames_and_reverse_from_visible_pixels() {
        let _engine = Engine::start();
        let canvas = || Canvas::new(510, 310, 1.25);
        let original = canvas();
        let next = canvas();
        original.clear(0xff21375d);
        next.clear(0xff973425);
        let effect = Transition {
            duration: Duration::from_millis(300),
            pinned: (80, 50),
            rise: 40,
            dismiss: false,
        };
        let point = |c: &Canvas| pixel(c, 250, 180);
        let before = point(&original);
        let after = point(&next);
        assert_ne!(before, after);
        let slide = Slide::new(original, &next, effect);
        let start = slide.preview(&next, 0.);
        assert_eq!(point(start), before);
        assert_eq!(pixel(start, 175, 60), after);
        assert_eq!(pixel(start, 98, 220), after);
        let halfway = slide.preview(&next, 0.5);
        let visible = point(halfway);
        assert!(visible != before && visible != after && visible != 0);
        let back = canvas();
        back.clear(0xff21375d);
        let reversed = Slide::new(
            slide.into_frame(),
            &back,
            Transition {
                dismiss: true,
                ..effect
            },
        );
        assert_eq!(point(reversed.preview(&back, 0.)), visible);
        assert_eq!(point(reversed.preview(&back, 1.)), before);
        assert!(reversed.finished(&Canvas::new(500, 310, 1.25)));
        let fade = Slide::new(back, &next, Transition { rise: 0, ..effect });
        assert_eq!(point(fade.preview(&next, 0.)), before);
        assert_eq!(point(fade.preview(&next, 1.)), after);
    }
}
