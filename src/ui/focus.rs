use super::*;
use std::path::Path;

pub(super) const HERO_LIMIT: i32 = 1920;
const MORE: &str = "\u{e712}";

// A single set of bounds for pointer targets and artwork in both library modes.
struct Layout {
    hero: R,
    text: R,
    poster: R,
    stats: R,
    files: R,
    back: R,
    large: bool,
    compact: bool,
    button_height: i32,
}
impl Layout {
    fn new(b: R, back: bool) -> Self {
        let compact = b.w < 1000 || b.h < 610;
        let large = b.w >= 1370 && b.h >= 810;
        let inset = (b.w / 15).clamp(28, 128).max((b.w - 1540) / 2);
        let x = b.x + inset;
        let w = b.w - 2 * inset;
        let margin = (b.h / 20).clamp(16, 60);
        let fh = if large {
            108
        } else if compact {
            72
        } else {
            88
        };
        let files = r(x, b.y + b.h - margin - fh, w, fh);
        let sh = if large { 82 } else { 64 };
        let hero_end = files.y - if compact { sh + margin } else { 0 };
        let hero = r(b.x, b.y, b.w, hero_end - b.y);
        let back_rect = r(x, b.y + margin.min(40), 145, 38);
        let top = if back {
            back_rect.y + back_rect.h + 12
        } else {
            b.y + margin
        };
        let bottom = hero_end - margin;
        let text_w = (w * 56 / 100).min(850);
        let text = r(x, top, text_w, bottom - top);
        let poster = r(
            x + w * 60 / 100,
            b.y + margin,
            w * 40 / 100,
            hero.h - 2 * margin,
        );
        let stats = r(x, hero_end, if compact { w } else { text_w.min(700) }, sh);
        let button_height = if large {
            60
        } else if compact {
            46
        } else {
            52
        };
        Self {
            hero,
            text,
            poster,
            stats,
            files,
            back: back_rect,
            large,
            compact,
            button_height,
        }
    }
}

impl Ui<'_> {
    pub(super) fn detail(&mut self, app: &mut App, b: R, back: bool) {
        let c = self.c;
        let t = self.t;
        let i = app.selected;
        let g = &app.games[i];
        app.targets.push((b, i));
        let layout = Layout::new(b, back);
        self.focus_art(&layout, g, &mut app.cache);
        if back {
            let bb = layout.back;
            self.hits.push((bb, GridBack));
            let hot = self.hover == GridBack;
            c.fill(bb, 10, alpha(t.fg, if hot { 34 } else { 14 }));
            c.stroke(bb, 10, alpha(t.fg, if hot { 80 } else { 32 }), 1.);
            c.icon(r(bb.x + 10, bb.y, 28, bb.h), LEFT, 16, t.fg);
            c.label(r(bb.x + 43, bb.y, 98, bb.h), "Back to grid", 14, t.fg, true);
        }

        let text = layout.text;
        let x = text.x;
        let bh = layout.button_height;
        let gap = if layout.large {
            34
        } else if layout.compact {
            16
        } else {
            23
        };
        let stat_gap = if layout.large { 56 } else { 32 };
        let inline_stats = if layout.compact {
            0
        } else {
            stat_gap + layout.stats.h
        };
        let platform_h = if layout.large { 34 } else { 26 };
        let title_pad = if layout.large { 12 } else { 6 };
        let fixed = platform_h + title_pad + gap + bh + inline_stats;
        let remaining = text.h - fixed;
        let title = g.display();
        let font = (text.w / 10).clamp(
            32,
            if layout.large {
                78
            } else if layout.compact {
                45
            } else {
                60
            },
        );
        let (title_size, title_height) = fit_title(c, title, font, text.w, remaining);
        let desc_size = if layout.large {
            19
        } else if layout.compact {
            14
        } else {
            16
        };
        let desc_gap = if layout.large { 17 } else { 10 };
        let mut desc_height = c.measure(&g.art.description, desc_size, false, text.w).1;
        desc_height = desc_height.min((remaining - title_height - desc_gap).max(0));
        let desc = if desc_height >= desc_size * 4 / 3 {
            desc_gap + desc_height
        } else {
            0
        };
        let stack = fixed + title_height + desc;
        let y = text.y + ((text.h - stack) / 2).max(0);
        let platform = if g.target().is_some() {
            "Windows"
        } else {
            "Steam"
        };
        let icon = r(x, y, platform_h, platform_h);
        if let Some(img) = app.cache.get(g.image(Slot::Icon), 72) {
            c.image(icon, img, 6);
            c.stroke(icon, 6, alpha(t.fg, 40), 1.);
        } else if g.target().is_some() {
            let d = if layout.large { 10 } else { 8 };
            let (cx, cy) = icon.center();
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                c.fill(
                    r(cx - d - 1 + dx * (d + 2), cy - d - 1 + dy * (d + 2), d, d),
                    0,
                    t.soft,
                );
            }
        } else {
            c.icon(icon, "\u{e7fc}", platform_h - 4, t.soft);
        }
        c.label(
            r(x + platform_h + 10, y, text.w - platform_h - 10, platform_h),
            platform,
            if layout.large { 18 } else { 15 },
            t.soft,
            true,
        );

        let ty = y + platform_h + title_pad;
        c.heading(
            r(x - 2, ty, text.w + 2, title_height + 1),
            title,
            title_size,
            t.fg,
        );
        if desc > 0 {
            c.body(
                r(x, ty + title_height + desc_gap, text.w, desc_height + 1),
                &g.art.description,
                desc_size,
                t.soft,
            );
        }
        let actions_y = ty + title_height + desc + gap;
        let play = r(
            x,
            actions_y,
            if layout.large {
                206
            } else if layout.compact {
                148
            } else {
                176
            },
            bh,
        );
        self.play_button(play, i, app.status(i));
        let menu = r(play.x + play.w + 12, play.y, bh, bh);
        self.hits.push((menu, Options));
        let hot = self.hover == Options || app.menu.is_some();
        c.fill(menu, 12, alpha(t.fg, if hot { 48 } else { 22 }));
        c.stroke(menu, 12, alpha(t.fg, if hot { 88 } else { 38 }), 1.);
        c.icon(menu, MORE, 22, t.fg);
        let mut stats = layout.stats;
        if !layout.compact {
            stats.y = play.y + bh + stat_gap;
        }
        self.play_stats(stats, g, layout.large);
        self.game_files(layout.files, g, layout.large);
    }

    fn play_button(&mut self, b: R, i: usize, status: Option<&str>) {
        let t = self.t;
        let c = self.c;
        let color = if status.is_some() {
            0xff207657
        } else {
            t.accent
        };
        let hot = self.hover == Play(i);
        self.hits.push((b, Play(i)));
        for n in 1..=6 {
            c.fill(
                r(b.x, b.y + 3, b.w, b.h).grow(n * 2),
                12 + n * 2,
                alpha(color, if hot { 12 } else { 6 }),
            );
        }
        c.grad(
            b,
            12,
            mix(color, WHITE, if hot { 0.22 } else { 0.09 }),
            mix(color, 0xff180831, 0.13),
            true,
        );
        c.stroke(b, 12, alpha(WHITE, 60), 1.);
        let label = status.unwrap_or("Play");
        let size = if b.h > 54 { 20 } else { 17 };
        let tw = c.measure(label, size, true, b.w).0;
        let (cx, cy) = b.center();
        let ix = cx - (tw + 28) / 2;
        if status.is_none() {
            c.triangle(r(ix, cy - 8, 14, 16), WHITE);
        } else {
            c.fill(r(ix + 1, cy - 5, 10, 10), 5, WHITE);
        }
        c.label(r(ix + 26, b.y, tw + 6, b.h), label, size, WHITE, true);
    }
    fn play_stats(&self, b: R, g: &Game, large: bool) {
        let t = self.t;
        let c = self.c;
        let col = b.w / 3;
        let small = col < 160;
        let size = if large {
            24
        } else if small {
            17
        } else {
            20
        };
        for (i, (glyph, label, value)) in [
            (CLOCK, "Playtime", duration(g.record.seconds)),
            ("\u{e787}", "Last played", last(g.record.last)),
            ("\u{e7fc}", "Sessions", g.record.sessions.to_string()),
        ]
        .iter()
        .enumerate()
        {
            let x = b.x + col * i as i32;
            let y = b.center().1 - if large { 31 } else { 26 };
            if i != 0 {
                c.fill(
                    r(x - col / 8, y + 4, 1, if large { 54 } else { 44 }),
                    0,
                    alpha(t.fg, 46),
                );
            }
            c.icon(r(x, y, 20, 22), glyph, if large { 18 } else { 15 }, t.hot);
            c.label(
                r(x + 27, y, col - 37, 22),
                label,
                if large { 16 } else { 14 },
                t.soft,
                false,
            );
            let max_width = col - col / 8 - 4;
            let fs = if c.measure(value, size, true, 600).0 > max_width {
                size - 3
            } else {
                size
            };
            c.label(
                r(x, y + if large { 28 } else { 23 }, max_width, size + 10),
                value,
                fs,
                t.fg,
                true,
            );
        }
    }
    fn game_files(&mut self, b: R, g: &Game, large: bool) {
        let c = self.c;
        let t = self.t;
        let hot = self.hover == Explore;
        self.hits.push((b, Explore));
        c.fill(b, 16, mix(t.bg, t.fg, if hot { 0.083 } else { 0.043 }));
        c.stroke(b, 16, if hot { t.hot } else { t.edge }, 1.);
        let cy = b.center().1;
        let pad = if large { 28 } else { 18 };
        let side = if large { 54 } else { 42 };
        let folder = r(b.x + pad, cy - side / 2, side, side);
        c.fill(folder, 12, mix(t.panel, t.accent, 0.17));
        c.icon(folder, FOLDER, if large { 25 } else { 21 }, t.hot);
        let button = r(b.x + b.w - pad - 146, cy - 20, 146, 40);
        let x = folder.x + side + pad - 3;
        let width = button.x - x - 16;
        c.label(
            r(x, cy - 25, width, 25),
            "Game files",
            if large { 18 } else { 16 },
            t.fg,
            true,
        );
        let path = g.target().unwrap_or(&g.dir).to_string_lossy();
        c.path(
            r(x, cy + 2, width, 23),
            &path,
            if large { 15 } else { 13 },
            t.soft,
        );
        c.fill(button, 10, if hot { t.edge } else { t.panel });
        c.stroke(button, 10, alpha(t.fg, 30), 1.);
        c.label(
            r(button.x + 17, button.y, 99, 40),
            "Open folder",
            15,
            t.fg,
            true,
        );
        c.icon(r(button.x + 111, button.y, 22, 40), "\u{e8a7}", 15, t.fg);
    }

    fn focus_art(&self, layout: &Layout, g: &Game, cache: &mut Cache) {
        let c = self.c;
        let t = self.t;
        let b = layout.hero;
        let state = c.clip(b, 0);
        if let Some((slot, path, ratio)) = focus_image(g, cache) {
            if slot == Slot::Banner || ratio >= 1.45 {
                if let Some(img) = cache.get(Some(path), HERO_LIMIT) {
                    self.banner(layout, img);
                }
            } else {
                if let Some(img) = cache.ambient(path, HERO_LIMIT) {
                    c.image(b, img, 0);
                    self.shade_text(layout, b);
                    c.grad(b, 0, alpha(t.bg, 46), t.bg, false);
                }
                let area = layout.poster;
                let h = (area.h * 88 / 100)
                    .min((area.w as f32 / ratio) as i32)
                    .clamp(1, 730);
                let w = ((h as f32 * ratio).round() as i32).max(1);
                let (cx, cy) = area.center();
                let card = r(cx - w / 2, cy - h / 2, w, h);
                let rad = (w / 18).clamp(9, 22);
                for n in 1..=12 {
                    c.fill(
                        r(card.x, card.y + 8, w, h).grow(n * 3),
                        rad + n * 3,
                        0x08000000,
                    );
                }
                if let Some(img) = cache.get(Some(path), HERO_LIMIT) {
                    c.image(card, img, rad);
                }
                c.stroke(card, rad, 0x4affffff, 1.25);
            }
        } else {
            c.grad(b, 0, t.bg, mix(t.bg, t.accent, 0.26), true);
            c.grad(b, 0, alpha(t.bg, 0), t.bg, false);
            let (cx, cy) = layout.poster.center();
            let d = (layout.poster.w * 62 / 100)
                .min(layout.poster.h * 55 / 100)
                .min(360);
            let orb = r(cx - d / 2, cy - d / 2, d, d);
            let glow = mix(t.accent, WHITE, 0.5);
            for k in 0..7 {
                let rad = d * 3 / 5 + k * d / 7;
                c.stroke(
                    r(cx - rad, cy - rad, rad * 2, rad * 2),
                    rad,
                    alpha(t.hot, 37 - k as u32 * 5),
                    1.,
                );
            }
            for k in 0..105 {
                let x = b.x + b.w / 2 + (k * 523 % 239) * b.w / 478;
                let y = b.y + (k * 89 % 257) * b.h / 257;
                let s = if k % 10 == 0 { 3 } else { 1 };
                c.fill(r(x, y, s, s), 1, alpha(t.fg, 96));
            }
            c.ring(orb, -18., false, alpha(t.hot, 155), 2.);
            c.grad(orb, d / 2, glow, mix(t.accent, t.bg, 0.8), false);
            c.grad(orb, d / 2, alpha(t.bg, 0), alpha(t.bg, 186), true);
            c.stroke(orb, d / 2, alpha(glow, 130), 1.);
            c.ring(orb, -18., true, alpha(glow, 90), 8.);
            c.ring(orb, -18., true, alpha(glow, 228), 2.);
        }
        c.restore(state);
    }
    // Even white artwork needs enough contrast behind the end of each line.
    // Fade more quickly once we're clear of the text column.
    fn shade_text(&self, layout: &Layout, frame: R) {
        let bg = self.t.bg;
        // Paint a single gradient across the boundary to avoid seams at fractional DPI.
        let area = frame.grow(2);
        let end =
            ((layout.text.x + layout.text.w - area.x) as f32 / area.w as f32).clamp(0.04, 0.65);
        let clear = alpha(bg, 0);
        self.c.gradient(
            area,
            0,
            [bg, alpha(bg, 205), clear, clear],
            [0., end, end + 0.3, 1.],
            true,
        );
    }

    fn banner(&self, layout: &Layout, img: &Image) {
        let c = self.c;
        let b = layout.hero;
        let bg = self.t.bg;
        let ratio = img.aspect();
        // Give the banner the full height whenever possible. Limit cropping
        // near the edges of unusually narrow or panoramic artwork.
        let visible = ((b.h as f32 * ratio * 1.12).round() as i32).clamp(1, b.w * 9 / 10);
        let h = ((b.w as f32 * 1.19 / ratio).round() as i32).clamp(1, b.h);
        // Pan wide key art slightly right to keep its midpoint clear of the title.
        let w = ((h as f32 * ratio).round() as i32).clamp(visible, visible + b.w / 8);
        let frame = r(b.x + b.w - visible, b.y + (b.h - h) / 2, w, h);
        c.image(frame, img, 0);
        self.shade_text(layout, frame);
        let clear = alpha(bg, 0);
        let top = if frame.y > b.y { bg } else { clear };
        c.gradient(
            frame.grow(2),
            0,
            [top, clear, clear, bg],
            [0., 0.25, 0.66, 1.],
            false,
        );
    }
}

// The slot is the user's intent. Aspect ratio alone would turn a 4:3
// banner into a small poster. Try cached artwork if a custom file is broken.
fn focus_image<'a>(game: &'a Game, cache: &mut Cache) -> Option<(Slot, &'a Path, f32)> {
    for (slot, cached) in [
        (Slot::Banner, game.art.hero.as_deref()),
        (Slot::Capsule, game.art.cover.as_deref()),
    ] {
        let custom = game.record.image(slot);
        for path in [(!custom.as_os_str().is_empty()).then_some(custom), cached]
            .into_iter()
            .flatten()
        {
            if let Some(img) = cache.get(Some(path), HERO_LIMIT) {
                return Some((slot, path, img.aspect()));
            }
        }
    }
    Option::None
}

fn fit_title(c: &Canvas, name: &str, ideal: i32, width: i32, available: i32) -> (i32, i32) {
    let mut size = ideal;
    loop {
        let (w, h) = c.measure(name, size, true, width);
        let line = c.measure("Ag", size, true, width).1;
        if (h <= line * 2 && h <= available && w <= width) || size <= 25 {
            return (size, h.min(line * 2).min(available.max(line)));
        }
        size = (size - 3).max(25);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_banner_beats_a_capsule_and_missing_files_fall_back() {
        let _engine = Engine::start();
        let dir =
            std::env::temp_dir().join(format!("orbit-banners-{}-{}", std::process::id(), now()));
        std::fs::create_dir(&dir).unwrap();
        let mut cache = Cache::default();
        let mut game = Game::default();
        let file = |name: &str, w, h| {
            let path = dir.join(name);
            let art = Canvas::new(w, h, 1.);
            art.clear(0xff22ccaa);
            art.png(path.to_str().unwrap());
            path
        };
        let custom = file("user.png", 160, 120);
        let online = file("online.png", 250, 100);
        let poster = file("cover.png", 100, 150);
        game.record.icon = poster.clone();
        game.record.cover = poster.clone();
        game.record.banner = custom.clone();
        game.art.hero = Some(online.clone());
        let mut chosen =
            |g: &Game| focus_image(g, &mut cache).map(|(slot, path, _)| (slot, path.to_path_buf()));
        assert_eq!(chosen(&game), Some((Slot::Banner, custom)));
        game.record.banner = dir.join("missing.png");
        assert_eq!(chosen(&game), Some((Slot::Banner, online.clone())));
        game.record.banner.clear();
        assert_eq!(chosen(&game), Some((Slot::Banner, online)));
        game.art.hero = Option::None;
        assert_eq!(chosen(&game), Some((Slot::Capsule, poster)));
        game.record.cover.clear();
        assert!(chosen(&game).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
