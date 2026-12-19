use super::*;
use std::time::{Duration, Instant};

/// Distances and pinned edges are logical pixels. Moving snapshots in whole
/// device pixels keeps text sharp even at fractional Windows scaling.
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    pub duration: Duration,
    pub pinned: (i32, i32),
    pub travel: (i32, i32),
    pub background: Color,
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
        let out = self.buffer.dc;
        let px = |n: i32| (n as f32 * next.scale).round() as i32;
        let (x, y) = (px(self.effect.pinned.0), px(self.effect.pinned.1));
        let (dx, dy) = self.effect.travel;
        let smooth = |p: f32| {
            let p = p.clamp(0., 1.);
            p * p * (3. - 2. * p)
        };
        let layer = |src: &Canvas, offset: f32, opacity: f32| {
            let ox = (px(dx) as f32 * offset).round() as i32;
            let oy = (px(dy) as f32 * offset).round() as i32;
            let width = w - x - ox.abs();
            let height = h - y - oy.abs();
            let alpha = (opacity * 255.).round() as u8;
            if alpha == 0 || width <= 0 || height <= 0 {
                return;
            }
            let fade = Gdi::BLENDFUNCTION {
                BlendOp: Gdi::AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: 0,
            };
            unsafe {
                Gdi::GdiAlphaBlend(
                    out,
                    x + ox.max(0),
                    y + oy.max(0),
                    width,
                    height,
                    src.dc,
                    x + (-ox).max(0),
                    y + (-oy).max(0),
                    width,
                    height,
                    fade,
                );
            }
        };
        unsafe {
            GdipFlush(next.g, FlushIntentionSync);
        }
        if (dx, dy) == (0, 0) {
            // Overlay fades keep the unchanged pixels behind the popup steady.
            self.previous.present(out);
            layer(next, 0., smooth(t));
        } else {
            self.buffer.clear(self.effect.background);
            unsafe {
                GdipFlush(self.buffer.g, FlushIntentionSync);
            }
            layer(&self.previous, -0.60 * t, 1. - smooth(t / 0.77));
            layer(next, (1. - t).powi(2), smooth((t - 0.08) / 0.92));
        }
        unsafe {
            if y > 0 {
                Gdi::BitBlt(out, 0, 0, w, y, next.dc, 0, 0, Gdi::SRCCOPY);
            }
            if x > 0 {
                Gdi::BitBlt(out, 0, y, x, h - y, next.dc, 0, y, Gdi::SRCCOPY);
            }
        }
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
            travel: (56, 0),
            background: 0xff000000,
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
                travel: (-56, 0),
                ..effect
            },
        );
        assert_eq!(point(reversed.preview(&back, 0.)), visible);
        assert_eq!(point(reversed.preview(&back, 1.)), before);
        assert!(reversed.finished(&Canvas::new(500, 310, 1.25)));
        let fade = Slide::new(
            back,
            &next,
            Transition {
                travel: (0, 0),
                ..effect
            },
        );
        assert_eq!(point(fade.preview(&next, 0.)), before);
        assert_eq!(point(fade.preview(&next, 1.)), after);
    }
}
