use crate::{
    app::{
        Action::{self, *},
        App, Page,
    },
    draw::*,
    library::{now, Game},
    sky,
};
const WHITE: Color = 0xffffffff;
const PLAY: &str = "\u{e768}";
const STAR: &str = "\u{e734}";
const FULL: &str = "\u{e735}";
const FOLDER: &str = "folder";
const RIGHT: &str = "\u{e72a}";
const LEFT: &str = "\u{e72b}";
const CLOCK: &str = "\u{e823}";
const THEME_NAMES: [&str; 9] = [
    "Purple", "Red", "Green", "Blue", "Pink", "Maroon", "White", "Black", "OLED",
];
const PALETTES: [(Color, Color); 9] = [
    (0xff100d1b, 0xff9254ff),
    (0xff180d11, 0xffed435f),
    (0xff091610, 0xff21ba78),
    (0xff0a1120, 0xff477fff),
    (0xff1a0e19, 0xffe952a5),
    (0xff1b090f, 0xffad2c51),
    (0xfff4f4fa, 0xff7041d8),
    (0xff111113, 0xff656576),
    (0xff000000, 0xff8141ee),
];
#[derive(Clone, Copy)]
struct Theme {
    bg: Color,
    surface: Color,
    panel: Color,
    edge: Color,
    fg: Color,
    soft: Color,
    hot: Color,
    accent: Color,
}
impl Theme {
    fn new(i: usize) -> Self {
        let (bg, accent) = PALETTES[i];
        let light = i == 6;
        let fg = if light { 0xff181529 } else { 0xfff8f6ff };
        let oled = i == 8;
        Self {
            bg,
            accent,
            fg,
            surface: if light {
                WHITE
            } else if oled {
                bg
            } else {
                mix(bg, fg, 0.034)
            },
            panel: mix(bg, fg, if oled { 0.035 } else { 0.074 }),
            edge: mix(bg, fg, 0.132),
            soft: mix(bg, fg, if light { 0.69 } else { 0.77 }),
            hot: if light {
                accent
            } else {
                mix(accent, WHITE, 0.39)
            },
        }
    }
}
fn duration(s: u64) -> String {
    match s {
        0 => "0 min".into(),
        1..=59 => format!("{s} sec"),
        60..=3599 => format!("{} min", s / 60),
        _ if s % 3600 < 60 => format!("{} h", s / 3600),
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}
fn last(s: u64) -> String {
    if s == 0 {
        return "Never".into();
    }
    match now().saturating_sub(s) {
        0..=59 => "Just now".into(),
        x @ 60..=3599 => format!("{} min ago", x / 60),
        x @ 3600..=86399 => format!("{} h ago", x / 3600),
        86400..=172799 => "1 day ago".into(),
        x => format!("{} days ago", x / 86400),
    }
}

pub fn render(app: &mut App, c: &Canvas) {
    let t = Theme::new(app.cfg.theme);
    let mut ui = Ui {
        c,
        t,
        hover: app.hover,
        hits: vec![],
    };
    c.clear(t.bg);
    match app.page {
        Page::Folder | Page::Artwork => ui.setup(app),
        Page::Settings => ui.settings(app),
        Page::Library => ui.library(app),
    }
    if let Some((msg, _)) = &app.message {
        let w = (msg.chars().count() as i32 * 8 + 48).clamp(265, c.w - 60);
        let b = r((c.w - w) / 2, c.h - 64, w, 44);
        c.fill(b, 11, mix(t.bg, t.fg, 0.115));
        c.stroke(b, 11, t.edge, 1.);
        c.center(b, msg, 14, t.fg, true);
    }
    app.hits = ui.hits;
}
struct Ui<'a> {
    c: &'a Canvas,
    t: Theme,
    hover: Action,
    hits: Vec<(R, Action)>,
}
impl Ui<'_> {
    fn button(&mut self, b: R, a: Action, label: &str, icon: &str, primary: bool) {
        let c = self.c;
        let t = self.t;
        let hot = self.hover == a;
        self.hits.push((b, a));
        let fg = if primary { WHITE } else { t.fg };
        if primary {
            c.grad(
                b,
                10,
                mix(t.accent, WHITE, if hot { 0.22 } else { 0.09 }),
                mix(t.accent, 0xff130043, if hot { 0.0 } else { 0.16 }),
                true,
            )
        } else {
            c.fill(b, 10, if hot { t.edge } else { t.panel });
            c.stroke(b, 10, if hot { t.hot } else { t.edge }, 1.);
        }
        let delta = if icon.is_empty() { 0 } else { 13 };
        if delta > 0 {
            let x = b.x + (b.w - label.chars().count() as i32 * 8) / 2 - 21;
            c.icon(r(x, b.y, 20, b.h), icon, 16, fg);
        }
        c.center(
            r(b.x + delta, b.y, b.w - 2 * delta + delta, b.h),
            label,
            15,
            fg,
            true,
        );
    }
    fn tool(&mut self, b: R, a: Action, s: &str, enabled: bool) {
        let t = self.t;
        self.hits.push((b, a));
        if enabled || self.hover == a {
            self.c.fill(
                b,
                8,
                if enabled {
                    mix(t.panel, t.accent, 0.35)
                } else {
                    t.edge
                },
            );
        }
        self.c.icon(
            b,
            s,
            18,
            if enabled {
                t.hot
            } else if self.hover == a {
                t.fg
            } else {
                t.soft
            },
        );
    }
    fn brand(&self, x: i32, y: i32, white: bool) {
        let c = self.c;
        let fg = if white { WHITE } else { self.t.fg };
        let tint = if white { 0xffceabff } else { self.t.hot };
        c.grad(
            r(x + 6, y + 6, 22, 22),
            11,
            tint,
            if white { 0xff9256f8 } else { self.t.accent },
            false,
        );
        for i in 0..30 {
            let point = |i: i32| {
                let a = i as f32 * std::f32::consts::PI / 29.;
                let (u, v) = (a.cos() * 17., a.sin() * 5.8);
                (
                    x + 17 + (u * 0.88 + v * 0.47).round() as i32,
                    y + 17 + (v * 0.88 - u * 0.47).round() as i32,
                )
            };
            c.line(point(i), point(i + 1), fg, 2.2);
        }
        c.fill(r(x + 3, y + 4, 4, 4), 2, tint);
        c.label(r(x + 41, y - 3, 98, 39), "Orbit", 24, fg, true);
    }
    fn sources(&mut self, x: i32, y: i32, w: i32, source: usize, compact: bool) {
        let c = self.c;
        let t = self.t;
        let h = if compact { 57 } else { 72 };
        for (i, (symbol, label, info)) in [
            (
                "\u{e753}",
                "Automatic",
                "Search Lutris and Steam by title. No account needed.",
            ),
            (
                "\u{e7fc}",
                "Lutris only",
                "Find covers, banners and icons by title on Lutris.",
            ),
            (
                "\u{e8bb}",
                "Offline",
                "Use initials and custom covers. No online lookups.",
            ),
        ]
        .iter()
        .enumerate()
        {
            let b = r(x, y + i as i32 * (h + 10), w, h);
            let chosen = i == source;
            let a = Source(i);
            self.hits.push((b, a));
            c.fill(
                b,
                11,
                if chosen {
                    mix(t.surface, t.accent, 0.14)
                } else if self.hover == a {
                    t.panel
                } else {
                    t.surface
                },
            );
            c.stroke(
                b,
                11,
                if chosen {
                    t.accent
                } else if self.hover == a {
                    t.hot
                } else {
                    t.edge
                },
                if chosen { 1.6 } else { 1. },
            );
            c.icon(
                r(x + 9, b.y, 36, h),
                symbol,
                21,
                if chosen { t.hot } else { t.soft },
            );
            c.label(
                r(x + 50, b.y + h / 2 - 23, w - 90, 22),
                label,
                15,
                t.fg,
                true,
            );
            c.label(
                r(x + 50, b.y + h / 2 - 1, w - 82, 22),
                info,
                13,
                t.soft,
                false,
            );
            let radio = r(x + w - 32, b.y + h / 2 - 8, 16, 16);
            c.stroke(radio, 8, if chosen { t.hot } else { t.soft }, 1.5);
            if chosen {
                c.fill(radio.grow(-4), 4, t.hot)
            }
        }
    }
    fn setup(&mut self, app: &mut App) {
        let c = self.c;
        let t = self.t;
        let w = 1000.min(c.w - 62);
        let h = 570.min(c.h - 48);
        let x = (c.w - w) / 2;
        let y = (c.h - h) / 2;
        let left = (w - 556).clamp(260, 430);
        let outer = r(x, y, w, h);
        c.grad(r(0, 0, c.w, c.h), 0, 0xff1c1335, t.bg, false);
        for i in 1..18 {
            c.fill(r(x, y + 9, w, h).grow(i * 2), 20 + i * 2, 0x05000000)
        }
        let clip = c.clip(outer, 22);
        c.fill(outer, 0, t.surface);
        let picture = app.cache.scene.get_or_insert_with(sky::scene);
        c.image(r(x, y, left, h), picture, 0);
        self.brand(x + 28, y + 24, true);
        c.restore(clip);
        c.stroke(outer, 22, t.edge, 1.);
        let margin = if w - left > 530 { 46 } else { 23 };
        let x = x + left + margin;
        let width = w - left - 2 * margin;
        let first = app.page == Page::Folder;
        let top = y + (h - if first { 390 } else { 460 }) / 2;
        c.label(
            r(x, top, 150, 20),
            if first {
                "STEP  1  OF  2"
            } else {
                "STEP  2  OF  2"
            },
            12,
            t.hot,
            true,
        );
        c.fill(r(x + width - 76, top + 9, 35, 4), 2, t.accent);
        c.fill(
            r(x + width - 35, top + 9, 35, 4),
            2,
            if first { t.edge } else { t.accent },
        );
        c.label(
            r(x - 3, top + 31, width + 8, 51),
            if first {
                "Where are your games?"
            } else {
                "Choose your artwork"
            },
            if width < 420 { 29 } else { 34 },
            t.fg,
            true,
        );
        if first {
            c.body(r(x,top+89,width,54),"Select the folder where you keep your games. Orbit will look for installed titles inside it.",16,t.soft);
            let b = r(x, top + 167, width, 84);
            self.hits.push((b, PickFolder));
            let hot = self.hover == PickFolder;
            c.fill(
                b,
                13,
                if hot {
                    mix(t.panel, t.accent, 0.15)
                } else {
                    t.panel
                },
            );
            c.stroke(b, 13, if hot { t.hot } else { t.edge }, 1.);
            c.fill(
                r(x + 16, b.y + 18, 48, 48),
                11,
                mix(t.panel, t.accent, 0.19),
            );
            c.icon(r(x + 16, b.y + 18, 48, 48), FOLDER, 24, t.hot);
            let picked = app.cfg.folders.first();
            c.label(
                r(x + 78, b.y + 15, width - 122, 29),
                if picked.is_some() {
                    "Games folder"
                } else {
                    "Choose a folder"
                },
                17,
                t.fg,
                true,
            );
            let path = picked
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Browse this PC".into());
            c.label(
                r(x + 78, b.y + 42, width - 122, 23),
                &path,
                14,
                t.soft,
                false,
            );
            c.icon(r(x + width - 46, b.y, 38, b.h), "\u{e76c}", 15, t.soft);
            c.icon(r(x, top + 267, 20, 25), "\u{e946}", 15, t.soft);
            c.label(
                r(x + 26, top + 267, width - 26, 25),
                "You can add more folders later in Settings.",
                14,
                t.soft,
                false,
            );
            let b = r(x, top + 338, width, 50);
            if picked.is_none() {
                self.button(b, PickFolder, "Select folder", "", true)
            } else {
                self.button(b, Next, "Continue", "", true)
            }
            c.icon(r(x + width - 50, b.y, 42, 50), RIGHT, 16, WHITE);
        } else {
            c.label(
                r(x, top + 84, width, 28),
                if app.cfg.review_art {
                    "Choose a source for your existing games."
                } else {
                    "Choose how Orbit finds covers, banners and icons."
                },
                15,
                t.soft,
                false,
            );
            self.sources(x, top + 133, width, app.cfg.source, false);
            if app.cfg.review_art {
                self.button(r(x, top + 408, width, 50), Finish, "Open library", "", true);
                return;
            }
            self.button(r(x, top + 408, 110, 50), Back, "Back", LEFT, false);
            self.button(
                r(x + 124, top + 408, width - 124, 50),
                Finish,
                "Open library",
                "",
                true,
            );
        }
    }
    fn settings(&mut self, app: &mut App) {
        let c = self.c;
        let t = self.t;
        let w = (c.w - 80).min(1080);
        let x = (c.w - w) / 2;
        let y = (c.h - 574).max(0) / 2 + 10;
        self.tool(r(x, y, 40, 40), Done, LEFT, false);
        c.label(r(x + 53, y - 5, 300, 48), "Settings", 30, t.fg, true);
        self.button(r(x + w - 108, y, 108, 40), Done, "Done", "", true);
        c.label(r(x, y + 68, w, 32), "Color theme", 18, t.fg, true);
        let step = (w + 10) / 9;
        for (i, label) in THEME_NAMES.iter().enumerate() {
            let b = r(x + i as i32 * step, y + 113, step - 10, 82);
            let chosen = app.cfg.theme == i;
            self.hits.push((b, Action::Theme(i)));
            c.fill(
                b,
                12,
                if self.hover == Action::Theme(i) {
                    t.panel
                } else {
                    t.surface
                },
            );
            c.stroke(
                b,
                12,
                if chosen { t.hot } else { t.edge },
                if chosen { 2. } else { 1. },
            );
            let circle = r(b.center().0 - 14, b.y + 12, 28, 28);
            let color = if i == 6 {
                WHITE
            } else if i == 8 {
                0xff000000
            } else {
                PALETTES[i].1
            };
            c.fill(circle, 14, color);
            c.stroke(
                circle,
                14,
                if i == 8 { 0xff4b4956 } else { alpha(t.fg, 46) },
                1.,
            );
            if chosen {
                c.icon(
                    circle,
                    "\u{e73e}",
                    13,
                    if i == 6 { 0xff171526 } else { WHITE },
                );
            }
            c.center(r(b.x, b.y + 43, b.w, 30), label, 14, t.fg, true);
        }
        let half = (w - 38) / 2;
        c.label(r(x, y + 229, half, 29), "Game folders", 18, t.fg, true);
        if app.cfg.folders.len() > 3 {
            self.tool(r(x + half - 80, y + 225, 34, 33), Prev, "\u{e70e}", false);
            self.tool(r(x + half - 40, y + 225, 34, 33), More, "\u{e70d}", false);
        }
        for (j, (i, path)) in app
            .cfg
            .folders
            .iter()
            .enumerate()
            .skip(app.folders_offset)
            .take(3)
            .enumerate()
        {
            let b = r(x, y + 276 + j as i32 * 56, half, 48);
            c.fill(b, 10, t.panel);
            c.icon(r(x + 7, b.y, 35, b.h), FOLDER, 17, t.hot);
            c.label(
                r(x + 45, b.y, half - 91, b.h),
                &path.display().to_string(),
                14,
                t.fg,
                false,
            );
            if app.cfg.folders.len() > 1 {
                self.tool(
                    r(x + half - 42, b.y + 5, 36, 37),
                    Remove(i),
                    "\u{e74d}",
                    false,
                )
            }
        }
        self.button(
            r(
                x,
                y + 276 + app.cfg.folders.len().min(3) as i32 * 56,
                half,
                44,
            ),
            Add,
            "Add folder",
            "\u{e710}",
            false,
        );
        c.label(
            r(x + half + 38, y + 229, half, 29),
            "Artwork source",
            18,
            t.fg,
            true,
        );
        self.sources(x + half + 38, y + 276, half, app.cfg.source, true);
        c.label(
            r(x, y + 508, w, 30),
            "Changes save automatically. Removing a folder keeps your games and play history.",
            13,
            t.soft,
            false,
        );
    }

    fn library(&mut self, app: &mut App) {
        let c = self.c;
        let t = self.t;
        let w = c.w;
        let h = c.h;
        c.fill(r(0, 0, w, 78), 0, t.surface);
        c.fill(r(0, 77, w, 1), 0, t.edge);
        self.brand(30, 21, false);
        c.fill(r(166, 24, 1, 29), 0, t.edge);
        c.label(r(190, 16, 140, 45), "Library", 18, t.fg, true);
        let search = r(
            w - (w / 3).clamp(242, 380) - 206,
            19,
            (w / 3).clamp(242, 380),
            40,
        );
        c.fill(search, 10, t.panel);
        c.stroke(search, 10, if app.typing { t.hot } else { t.edge }, 1.);
        self.hits.push((search, Search));
        c.icon(r(search.x + 6, search.y, 36, 40), "\u{e721}", 16, t.soft);
        let query = if app.typing {
            format!("{}│", app.query)
        } else if app.query.is_empty() {
            "Search games".into()
        } else {
            app.query.clone()
        };
        c.label(
            r(search.x + 41, search.y, search.w - 89, 40),
            &query,
            14,
            if app.query.is_empty() && !app.typing {
                t.soft
            } else {
                t.fg
            },
            false,
        );
        if app.query.is_empty() {
            c.center(
                r(search.x + search.w - 60, search.y, 54, 40),
                "Ctrl K",
                12,
                t.soft,
                false,
            );
        } else {
            self.tool(
                r(search.x + search.w - 37, search.y + 3, 34, 34),
                Clear,
                "\u{e711}",
                false,
            )
        }
        c.fill(r(w - 184, 18, 94, 42), 11, t.panel);
        self.tool(r(w - 181, 21, 43, 36), List(true), "\u{ea37}", app.cfg.list);
        self.tool(
            r(w - 136, 21, 43, 36),
            List(false),
            "\u{e80a}",
            !app.cfg.list,
        );
        self.tool(r(w - 68, 18, 42, 42), Settings, "\u{e713}", false);
        if app.grid_focus && !app.order.is_empty() {
            self.detail(app, r(0, 78, w, h - 78), true);
            return;
        }
        let pane = if app.cfg.list {
            (w * 28 / 100).clamp(276, 390)
        } else {
            w
        };
        let pad = if app.cfg.list { 21 } else { 34 };
        let header = if app.cfg.list { 86 } else { 88 };
        if app.cfg.list {
            c.fill(r(0, 78, pane, h - 78), 0, t.surface);
            c.fill(r(pane, 78, 1, h - 78), 0, t.edge);
        }
        let title = if app.starred {
            "Favorites"
        } else {
            "All games"
        };
        let title_size = if app.cfg.list { 19 } else { 26 };
        let yy = if app.cfg.list { 84 } else { 99 };
        c.label(r(pad, yy, 150, 42), title, title_size, t.fg, true);
        let count = r(pad + if app.cfg.list { 100 } else { 139 }, yy + 9, 42, 25);
        c.fill(count, 9, mix(t.panel, t.accent, 0.18));
        c.center(count, &app.order.len().to_string(), 13, t.hot, true);
        let controls = if app.cfg.list { 127 } else { 101 };
        let sort_x = if app.cfg.list { pad - 5 } else { w - pad - 245 };
        let sort = r(sort_x, controls, 149, 36);
        if self.hover == Sort {
            c.fill(sort, 8, t.panel)
        }
        self.hits.push((sort, Sort));
        c.icon(r(sort.x, sort.y, 32, sort.h), "\u{e8cb}", 15, t.soft);
        c.label(
            r(sort.x + 32, sort.y, 115, sort.h),
            ["Name (A–Z)", "Last played", "Playtime"][app.cfg.sort],
            14,
            t.soft,
            true,
        );
        self.tool(
            r(pane - pad - 80, controls, 36, 36),
            Starred,
            if app.starred { FULL } else { STAR },
            app.starred,
        );
        self.tool(
            r(pane - pad - 36, controls, 36, 36),
            Scan,
            "\u{e72c}",
            app.busy,
        );
        if app.online || app.busy {
            let msg = if app.busy {
                "Scanning folders…"
            } else {
                "Fetching artwork…"
            };
            if app.cfg.list {
                c.label(r(pane + 16, h - 31, 190, 26), msg, 12, t.soft, false)
            } else {
                c.label(r(236, yy, 190, 42), msg, 13, t.soft, false)
            }
        }
        if app.order.is_empty() {
            let y = h / 2 - 22;
            c.icon(
                r(0, y - 61, w, 56),
                if app.games.is_empty() {
                    FOLDER
                } else {
                    "\u{e721}"
                },
                46,
                t.hot,
            );
            c.center(
                r(0, y + 8, w, 45),
                if app.busy {
                    "Finding games…"
                } else if app.games.is_empty() {
                    "No games found"
                } else {
                    "No matching games"
                },
                26,
                t.fg,
                true,
            );
            if !app.busy {
                if app.games.is_empty() {
                    c.center(
                        r(0, y + 58, w, 34),
                        "Select a parent folder containing games or a Steam library.",
                        15,
                        t.soft,
                        false,
                    );
                    self.button(
                        r(w / 2 - 91, y + 112, 182, 44),
                        Settings,
                        "Manage folders",
                        "",
                        true,
                    );
                } else {
                    self.button(
                        r(w / 2 - 91, y + 78, 182, 44),
                        if app.query.is_empty() { Starred } else { Clear },
                        if app.query.is_empty() {
                            "Show all games"
                        } else {
                            "Clear search"
                        },
                        "",
                        true,
                    );
                }
            }
            return;
        }
        let top = 78 + header;
        app.viewport = h - top;
        if app.cfg.list {
            app.cols = 1;
            app.row = 56;
        } else {
            app.cols = ((w - 40) / 213).max(3) as usize;
            app.row = ((w - 2 * pad + 22) / app.cols as i32 - 22) * 3 / 2 + 84;
        }
        app.max_scroll =
            (app.order.len().div_ceil(app.cols) as i32 * app.row - app.viewport + 12).max(0);
        app.scroll = app.scroll.clamp(0, app.max_scroll);
        let state = c.clip(r(0, top, pane, h - top), 0);
        let y = top - app.scroll + 5;
        if app.cfg.list {
            let b = r(
                12,
                y + (app.highlight.value() * app.row as f32) as i32,
                pane - 24,
                52,
            );
            c.grad(
                b,
                10,
                mix(t.surface, t.accent, 0.36),
                mix(t.surface, t.accent, 0.12),
                true,
            );
            c.fill(r(b.x, b.y + 10, 4, 32), 2, t.hot);
            for (j, &i) in app.order.iter().enumerate() {
                let g = &app.games[i];
                let b = r(12, y + j as i32 * app.row, pane - 24, 52);
                if b.y + 52 < top || b.y >= h {
                    continue;
                }
                self.hits.push((
                    r(b.x, b.y.max(top), b.w, b.h - (top - b.y).max(0)),
                    Select(i),
                ));
                if self.hover == Select(i) && i != app.selected {
                    c.fill(b, 10, t.panel)
                }
                let icon = r(b.x + 13, b.y + 9, 34, 34);
                let art = g
                    .art
                    .icon
                    .as_deref()
                    .or(g.cover())
                    .or(g.art.hero.as_deref());
                if let Some(img) = app.cache.get(art, 72) {
                    c.image(icon, img, 7)
                } else {
                    c.fill(icon, 8, t.panel);
                    c.center(icon, &initials(&g.name), 14, t.hot, true)
                }
                c.label(
                    r(b.x + 57, b.y, b.w - 88, b.h),
                    &g.name,
                    15,
                    if app.selected == i {
                        t.fg
                    } else {
                        mix(t.fg, t.soft, 0.42)
                    },
                    true,
                );
                if app.status(i).is_some() {
                    c.fill(r(pane - 39, b.y + 22, 8, 8), 4, 0xff43db94)
                } else if g.record.star {
                    c.icon(r(pane - 46, b.y, 26, b.h), FULL, 14, t.hot)
                }
            }
        } else {
            let step = (w - 2 * pad + 22) / app.cols as i32;
            for (j, &i) in app.order.iter().enumerate() {
                let b = r(
                    pad + (j % app.cols) as i32 * step,
                    y + 7 + (j / app.cols) as i32 * app.row,
                    step - 22,
                    app.row - 84,
                );
                if b.y + b.h + 65 < top || b.y >= h + 10 {
                    continue;
                }
                let amt = app.lift.get(&i).map_or(0., |m| m.value());
                let card = b.grow((amt * 6.) as i32);
                let g = &app.games[i];
                let area = r(
                    b.x - 6,
                    (b.y - 7).max(top),
                    b.w + 12,
                    b.h + 66 - (top - b.y + 7).max(0),
                );
                self.hits.push((area, Select(i)));
                if amt > 0. {
                    for k in 1..=6 {
                        c.fill(
                            card.grow(k * 2),
                            14 + k * 2,
                            alpha(t.accent, (amt * 11.) as u32),
                        )
                    }
                }
                if let Some(img) = app.cache.get(g.cover().or(g.art.hero.as_deref()), 432) {
                    c.image(card, img, 13)
                } else {
                    self.placeholder(card, g, &mut app.cache, false);
                }
                c.stroke(
                    card,
                    13,
                    if amt > 0. {
                        alpha(t.hot, (amt * 255.) as u32)
                    } else {
                        alpha(t.fg, 29)
                    },
                    if amt > 0. { 2. } else { 1. },
                );
                let playing = app.status(i);
                if amt > 0.02 || playing.is_some() {
                    let clip = c.clip(card, 13);
                    c.grad(
                        r(card.x, card.y + card.h / 2, card.w, card.h / 2 + 2),
                        0,
                        0,
                        alpha(0, (180. * amt) as u32),
                        false,
                    );
                    c.restore(clip);
                    let button = r(card.x + card.w - 62, card.y + card.h - 62, 46, 46);
                    if playing.is_some() {
                        c.fill(r(card.x + 12, card.y + card.h - 44, 111, 31), 9, 0xff123328);
                        c.center(
                            r(card.x + 12, card.y + card.h - 44, 111, 31),
                            playing.unwrap_or(""),
                            13,
                            0xff83ffd0,
                            true,
                        );
                    } else {
                        if button.y >= top {
                            self.hits.push((button, Play(i)))
                        }
                        c.fill(
                            button,
                            23,
                            alpha(
                                if self.hover == Play(i) {
                                    t.hot
                                } else {
                                    t.accent
                                },
                                (amt * 255.) as u32,
                            ),
                        );
                        c.icon(button, PLAY, 22, alpha(WHITE, (amt * 255.) as u32));
                    }
                }
                c.label(r(b.x, b.y + b.h + 9, b.w - 29, 28), &g.name, 16, t.fg, true);
                let fav = r(b.x + b.w - 29, b.y + b.h + 9, 30, 30);
                if fav.y >= top {
                    self.hits.push((fav, Star(i)))
                }
                c.icon(
                    fav,
                    if g.record.star { FULL } else { STAR },
                    15,
                    if g.record.star || self.hover == Star(i) {
                        t.hot
                    } else {
                        t.soft
                    },
                );
                c.icon(r(b.x, b.y + b.h + 38, 17, 19), CLOCK, 12, t.soft);
                let time = if g.record.sessions == 0 {
                    "Not played".into()
                } else {
                    duration(g.record.seconds)
                };
                c.label(
                    r(b.x + 21, b.y + b.h + 36, b.w - 30, 23),
                    &time,
                    13,
                    t.soft,
                    false,
                );
            }
        }
        c.restore(state);
        if app.max_scroll > 0 {
            let height = app.viewport;
            let size = (height * height / (height + app.max_scroll)).max(28);
            let start = top + (height - size) * app.scroll / app.max_scroll;
            c.fill(r(pane - 6, start, 4, size), 2, alpha(t.soft, 105));
        }
        if app.cfg.list {
            self.detail(app, r(pane + 1, 78, w - pane - 1, h - 78), false)
        }
    }
    fn placeholder(&self, b: R, g: &Game, cache: &mut Cache, wide: bool) {
        let c = self.c;
        let hash = g
            .name
            .bytes()
            .fold(1usize, |a, i| a.wrapping_mul(31).wrapping_add(i as usize));
        let (a, z) = [
            (0xff6e30ba, 0xff1b103b),
            (0xff9e446a, 0xff210e31),
            (0xff176f84, 0xff0e1936),
            (0xff31519d, 0xff130e32),
            (0xff8b5638, 0xff250e2c),
            (0xff383a7c, 0xff130e24),
        ][hash % 6];
        let state = c.clip(b, 13);
        c.grad(b, 0, a, z, false);
        let (x, y) = if wide {
            (b.x + b.w * 73 / 100, b.y + b.h * 42 / 100)
        } else {
            (b.center().0, b.y + b.h * 40 / 100)
        };
        for k in 0..8 {
            let d = 54 + k * 21;
            c.stroke(r(x - d, y - d, d * 2, d * 2), d, 0x25ffffff, 1.);
        }
        for k in 0..38 {
            let n = hash.wrapping_add(k * 1205227);
            c.fill(
                r(
                    b.x + (n % b.w as usize) as i32,
                    b.y + ((n / 17) % b.h as usize) as i32,
                    2,
                    2,
                ),
                1,
                0x75ffffff,
            );
        }
        c.fill(r(x - 43, y - 43, 86, 86), 43, 0x28ffffff);
        if let Some(img) = cache.get(g.art.icon.as_deref(), 72) {
            c.image(r(x - 28, y - 28, 56, 56), img, 10)
        } else {
            c.center(
                r(x - 42, y - 42, 84, 84),
                &initials(&g.name),
                33,
                WHITE,
                true,
            )
        }
        if !wide {
            c.center(
                r(b.x + 8, b.y + b.h * 67 / 100, b.w - 16, 48),
                &g.name,
                20,
                WHITE,
                true,
            )
        }
        c.restore(state);
    }

    fn detail(&mut self, app: &mut App, b: R, back: bool) {
        let c = self.c;
        let t = self.t;
        let i = app.selected;
        let g = &app.games[i];
        let x = b.x + 34;
        let width = b.w - 68;
        let hh = (b.h * 52 / 100).min(b.h - 275).max(190);
        let hero = r(b.x, b.y, b.w, hh);
        if let Some(img) = app.cache.get(g.art.hero.as_deref().or(g.cover()), 1440) {
            c.image(hero, img, 0);
        } else {
            self.placeholder(hero, g, &mut app.cache, true)
        }
        c.grad(hero, 0, 0x38100523, 0x02000000, true);
        c.grad(
            r(hero.x, hero.y + hh / 5, hero.w, hh - hh / 5),
            0,
            0,
            0xfb090611,
            false,
        );
        if back {
            let bb = r(x, b.y + 24, 139, 38);
            self.hits.push((bb, GridBack));
            c.fill(
                bb,
                10,
                if self.hover == GridBack {
                    0xed241e35
                } else {
                    0xb6120c20
                },
            );
            c.icon(r(x + 6, bb.y, 32, 38), LEFT, 16, WHITE);
            c.label(r(x + 39, bb.y, 94, 38), "Back to grid", 14, WHITE, true);
        }
        let y = b.y + hh;
        let source = if g.target().is_some() {
            "WINDOWS"
        } else {
            "STEAM"
        };
        c.label(r(x, y - 110, width, 27), source, 13, 0xffe1d9ff, true);
        let fs = if g.name.chars().count() > 27 || width < 625 {
            31
        } else {
            41
        };
        c.label(r(x - 3, y - 86, width + 6, 64), &g.name, fs, WHITE, true);
        let action_y = y + 22;
        self.button(
            r(x, action_y, 149, 48),
            Play(i),
            app.status(i).unwrap_or("Play"),
            PLAY,
            true,
        );
        self.tool(
            r(x + 161, action_y, 48, 48),
            Star(i),
            if g.record.star { FULL } else { STAR },
            g.record.star,
        );
        self.tool(
            r(x + width - 46, action_y, 46, 48),
            Options,
            "\u{e712}",
            app.options,
        );
        let col = width / 3;
        for (j, (icon, k, v)) in [
            (CLOCK, "Playtime", duration(g.record.seconds)),
            ("\u{e787}", "Last played", last(g.record.last)),
            ("\u{e7fc}", "Sessions", g.record.sessions.to_string()),
        ]
        .iter()
        .enumerate()
        {
            let sx = x + j as i32 * col;
            if j != 0 {
                c.fill(r(sx - 18, y + 99, 1, 46), 0, t.edge)
            }
            c.icon(r(sx, y + 93, 19, 25), icon, 14, t.soft);
            c.label(r(sx + 23, y + 93, col - 37, 25), k, 14, t.soft, false);
            c.label(r(sx, y + 118, col - 12, 32), v, 19, t.fg, true);
        }
        c.fill(r(x, y + 170, width, 1), 0, t.edge);
        if !g.art.description.is_empty() {
            c.label(r(x, y + 187, width, 28), "About this game", 17, t.fg, true);
            c.body(
                r(x, y + 222, width.min(940), b.h - hh - 235),
                &g.art.description,
                15,
                t.soft,
            );
        } else {
            c.label(r(x, y + 187, width, 28), "Installation", 17, t.fg, true);
            c.icon(r(x, y + 221, 22, 24), FOLDER, 17, t.soft);
            c.label(
                r(x + 27, y + 221, width - 30, 24),
                &g.target().unwrap_or(&g.dir).display().to_string(),
                14,
                t.soft,
                false,
            );
        }
        if let Some(value) = &app.edit_title {
            self.hits.clear();
            let panel = r(c.w / 2 - 250, c.h / 2 - 139, 500, 278);
            let x = panel.x + 30;
            let y = panel.y + 23;
            c.fill(r(0, 0, c.w, c.h), 0, 0xae05030e);
            c.fill(panel, 16, mix(t.bg, t.fg, 0.055));
            c.stroke(panel, 16, t.edge, 1.);
            c.label(r(x, y, 440, 36), "Match artwork by title", 24, t.fg, true);
            c.label(r(x, y + 46, 440, 26), &g.name, 15, t.soft, true);
            let input = r(x, y + 84, 440, 44);
            c.fill(input, 8, t.bg);
            c.stroke(input, 8, t.hot, 1.5);
            c.label(
                r(x + 12, y + 84, 414, 44),
                &if value.is_empty() {
                    "Type a game title…".to_string()
                } else {
                    format!("{value}│")
                },
                16,
                if value.is_empty() { t.soft } else { t.fg },
                false,
            );
            c.label(
                r(x, y + 136, 440, 28),
                "Replaces custom covers. Leave blank to use the original title.",
                14,
                t.soft,
                false,
            );
            self.button(r(x, y + 187, 130, 43), CancelTitle, "Cancel", "", false);
            self.button(
                r(x + 144, y + 187, 296, 43),
                ApplyTitle,
                "Find artwork",
                "\u{e721}",
                true,
            );
        } else if app.options {
            self.hits.clear();
            self.hits.push((r(0, 0, c.w, c.h), Options));
            let menu_h = if app.cfg.source == 2 { 193 } else { 238 };
            let menu = r(
                x + width - 254,
                (action_y + 49).min(c.h - menu_h - 12),
                254,
                menu_h,
            );
            c.fill(menu.grow(4), 15, 0x30000000);
            c.fill(menu, 12, mix(t.bg, t.fg, 0.08));
            c.stroke(menu, 12, t.edge, 1.);
            for (n, (a, label, icon)) in [
                (MatchTitle, "Match artwork by title…", "\u{e721}"),
                (Cover, "Choose cover…", "\u{eb9f}"),
                (Exe, "Choose executable…", "\u{e8a5}"),
                (Explore, "Open game folder", FOLDER),
                (Reset, "Reset game overrides", "\u{e777}"),
            ]
            .iter()
            .filter(|(a, _, _)| *a != MatchTitle || app.cfg.source != 2)
            .enumerate()
            {
                let row = r(menu.x + 6, menu.y + 7 + n as i32 * 45, 242, 43);
                self.hits.push((row, *a));
                if self.hover == *a {
                    c.fill(row, 7, t.edge)
                }
                c.icon(r(row.x, row.y, 37, row.h), icon, 16, t.hot);
                c.label(r(row.x + 39, row.y, 200, row.h), label, 14, t.fg, true);
            }
        }
    }
}
fn initials(name: &str) -> String {
    name.split_whitespace()
        .take(2)
        .filter_map(|s| s.chars().next())
        .collect::<String>()
        .to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Config;
    #[test]
    #[ignore = "Local visual review using generated placeholders"]
    fn previews() {
        let _engine = Engine::start();
        let mut app = App::new(std::ptr::null_mut(), Config::default());
        let c = Canvas::new(1220, 760, 1.);
        render(&mut app, &c);
        c.png("target/folder.png");
        for (factor, name) in [(1.25, "125"), (1.5, "150")] {
            let scaled = Canvas::new((1220. * factor) as i32, (760. * factor) as i32, factor);
            render(&mut app, &scaled);
            scaled.png(&format!("target/folder-{name}.png"));
        }
        app.cfg.folders.push(r"D:\Games".into());
        app.page = Page::Artwork;
        render(&mut app, &c);
        c.png("target/artwork.png");
        app.page = Page::Settings;
        render(&mut app, &c);
        c.png("target/settings.png");
        app.page = Page::Library;
        for (id, name) in [
            (1086940, "Baldur’s Gate 3"),
            (730, "Counter-Strike 2"),
            (1091500, "Cyberpunk 2077"),
            (1245620, "Elden Ring"),
            (1145360, "Hades"),
            (367520, "Hollow Knight"),
            (275850, "No Man’s Sky"),
            (620, "Portal 2"),
            (1174180, "Red Dead Redemption 2"),
            (413150, "Stardew Valley"),
            (105600, "Terraria"),
            (292030, "The Witcher 3"),
        ] {
            let mut g = Game {
                name: name.into(),
                steam: Some(id),
                ..Default::default()
            };
            g.record.star = id % 4 != 0 || id == 1091500;
            g.record.seconds = (id % 300000) as u64;
            g.record.sessions = 13;
            g.record.last = now() - 90000;
            g.art.description="Explore a vast city, meet its people and discover a story shaped by your decisions. Choose your own path through the world.".into();
            app.games.push(g);
        }
        app.reorder();
        app.selected = 2;
        app.lift.entry(2).or_default().to(1., false);
        render(&mut app, &c);
        c.png("target/grid.png");
        app.cfg.list = true;
        app.focus(2, false);
        render(&mut app, &c);
        c.png("target/list.png");
        app.act(MatchTitle);
        render(&mut app, &c);
        c.png("target/match.png");
        app.act(CancelTitle);
        let c = Canvas::new(920, 590, 1.);
        app.cfg.theme = 6;
        app.page = Page::Settings;
        render(&mut app, &c);
        c.png("target/small.png");
        app.page = Page::Library;
        render(&mut app, &c);
        c.png("target/light.png");
    }
}
