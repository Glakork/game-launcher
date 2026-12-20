mod focus;
mod game_menu;
mod settings;
mod transition;
use crate::{
    app::{
        Action::{self, *},
        App, Page, Pref, Tab,
    },
    draw::*,
    editor::{self, Field},
    library::{now, Game, Slot},
    sky,
};
pub use transition::Scene;
const WHITE: Color = 0xffffffff;
const PLAY: &str = "\u{e768}";
const SORT_NAMES: [&str; 4] = ["Name (A–Z)", "Last played", "Playtime", "Sessions"];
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

fn list_width(w: i32) -> i32 {
    (w * 28 / 100).clamp(276, 390)
}
fn settings_rail(w: i32) -> i32 {
    (w * 22 / 100).clamp(213, 316)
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
    app.targets.clear();
    app.cards.clear();
    app.slider = Option::None;
    match app.page {
        Page::Folder | Page::Artwork => ui.setup(app),
        Page::Settings => ui.settings(app),
        Page::Library => ui.library(app),
    }
    if app.page == Page::Library && app.sort_open {
        ui.sort_menu(app);
    }
    if app.page == Page::Library && !app.order.is_empty() {
        if let Some(anchor) = app.menu {
            ui.context_menu(app, anchor)
        }
        if app.custom_art {
            ui.artwork(app)
        }
        if app.editor.is_some() {
            ui.editor(app)
        }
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
// Only repaint the moving selection. The detail artwork and scroll bar
// stay in the destination canvas throughout the transition.
pub fn animate_list(app: &mut App, c: &Canvas) -> bool {
    if !matches!(Scene::capture(app), Scene::List(..))
        || app.order.is_empty()
        || app.message.is_some()
    {
        return false;
    }
    let pane = list_width(c.w);
    let top = c.h - app.viewport;
    let rows = r(0, top, pane - 8, app.viewport);
    let mut ui = Ui {
        c,
        t: Theme::new(app.cfg.theme),
        hover: app.hover,
        hits: vec![],
    };
    let state = c.clip(rows, 0);
    c.fill(rows, 0, ui.t.surface);
    ui.list_rows(app, pane, top, top - app.scroll + 5, false);
    c.restore(state);
    true
}

// Keep desktop transfers small while a cover moves. Include the old card
// as it settles and the new card as it rises, with space for glow and tilt.
pub fn cover_damage(app: &App) -> Option<R> {
    if !matches!(Scene::capture(app), Scene::Grid) || app.message.is_some() || app.lift.is_empty() {
        return Option::None;
    }
    app.cards
        .iter()
        .filter(|(_, i)| app.lift.contains_key(i))
        .map(|(b, _)| b.grow(14))
        .reduce(|a, b| {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            r(
                x,
                y,
                (a.x + a.w).max(b.x + b.w) - x,
                (a.y + a.h).max(b.y + b.h) - y,
            )
        })
}

// On animation ticks the back buffer already contains the static grid.
pub fn animate_covers(app: &mut App, c: &Canvas) -> bool {
    if app.page != Page::Library
        || app.cfg.list
        || app.grid_focus
        || app.menu_open()
        || app.custom_art
        || app.editor.is_some()
        || app.message.is_some()
        || app.lift.is_empty()
        || app.cards.is_empty()
    {
        return false;
    }
    let mut ui = Ui {
        c,
        t: Theme::new(app.cfg.theme),
        hover: app.hover,
        hits: std::mem::take(&mut app.hits),
    };
    ui.hits.retain(|(_, action)| !matches!(action, Play(_)));
    let top = c.h - app.viewport;
    let clip = c.clip(r(0, top, c.w, app.viewport), 0);
    for n in 0..app.cards.len() {
        let (b, i) = app.cards[n];
        if app.lift.contains_key(&i) {
            c.fill(b.grow(12), 0, ui.t.bg);
            ui.cover(app, b, i, top);
        }
    }
    c.restore(clip);
    app.hits = ui.hits;
    true
}

// One extra row on each edge covers clipped labels and lifted cards.
fn visible_range(app: &App) -> std::ops::Range<usize> {
    let row = app.row.max(1) as usize;
    let top = app.scroll.max(0) as usize;
    let bottom = top + app.viewport.max(0) as usize;
    let first = (top / row).saturating_sub(1) * app.cols;
    let end = (bottom / row + 2) * app.cols;
    first..end.min(app.order.len())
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
    fn zoom_slider(&mut self, app: &mut App, b: R) {
        let c = self.c;
        let t = self.t;
        let y = b.center().1;
        let track = r(b.x + 37, y - 14, b.w - 133, 28);
        app.slider = Some(track);
        let knob = track.x + (app.cfg.zoom + 40) * track.w / 100;
        let hot = app.dragging || self.hover == Scale;
        self.hits.push((track.grow(6), Scale));
        self.tool(
            r(b.x, y - 14, 28, 28),
            Zoom(app.cfg.zoom - 10),
            "\u{e738}",
            false,
        );
        self.tool(
            r(b.x + b.w - 86, y - 14, 28, 28),
            Zoom(app.cfg.zoom + 10),
            "\u{e710}",
            false,
        );
        c.fill(r(track.x, y - 2, track.w, 4), 2, mix(t.panel, t.fg, 0.18));
        c.fill(r(track.x, y - 2, knob - track.x, 4), 2, t.accent);
        if hot {
            c.fill(r(knob - 13, y - 13, 26, 26), 13, alpha(t.accent, 56));
        }
        c.fill(r(knob - 7, y - 7, 14, 14), 7, t.hot);
        c.fill(r(knob - 4, y - 4, 8, 8), 4, WHITE);
        let reset = r(b.x + b.w - 54, y - 15, 54, 30);
        self.hits.push((reset, Zoom(0)));
        c.fill(
            reset,
            8,
            if self.hover == Zoom(0) {
                t.edge
            } else {
                t.panel
            },
        );
        c.center(reset, &format!("{}%", 100 + app.cfg.zoom), 13, t.fg, true);
    }
    fn sort_menu(&mut self, app: &App) {
        let Some((anchor, _)) = self.hits.iter().find(|(_, a)| *a == Sort).copied() else {
            return;
        };
        let c = self.c;
        let t = self.t;
        let b = r(
            if app.cfg.list {
                anchor.x
            } else {
                anchor.x + anchor.w - 202
            },
            anchor.y + anchor.h + 6,
            202,
            168,
        );
        self.hits.clear();
        self.hits.push((r(0, 0, c.w, c.h), Dismiss));
        for i in 1..=6 {
            c.fill(
                r(b.x, b.y + 4, b.w, b.h).grow(i * 2),
                12 + i * 2,
                0x09000000,
            );
        }
        let surface = mix(t.surface, t.fg, 0.045);
        c.fill(b, 12, surface);
        c.stroke(b, 12, t.edge, 1.);
        for (i, name) in SORT_NAMES.iter().enumerate() {
            let row = r(b.x + 6, b.y + 6 + i as i32 * 39, b.w - 12, 39);
            self.hits.push((row, SetSort(i)));
            let selected = app.cfg.sort == i;
            if self.hover == SetSort(i) || selected {
                c.fill(
                    row,
                    8,
                    mix(
                        surface,
                        t.accent,
                        if self.hover == SetSort(i) { 0.26 } else { 0.13 },
                    ),
                );
            }
            c.label(
                r(row.x + 14, row.y, row.w - 52, row.h),
                name,
                15,
                if selected { t.hot } else { t.fg },
                true,
            );
            if selected {
                c.icon(
                    r(row.x + row.w - 35, row.y, 30, row.h),
                    "\u{e73e}",
                    15,
                    t.hot,
                );
            }
        }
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
    fn library(&mut self, app: &mut App) {
        let c = self.c;
        let t = self.t;
        let w = c.w;
        let h = c.h;
        c.fill(r(0, 0, w, 78), 0, t.surface);
        c.fill(r(0, 77, w, 1), 0, t.edge);
        self.brand(30, 21, false);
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
        let pane = if app.cfg.list { list_width(w) } else { w };
        let pad = if app.cfg.list { 21 } else { 34 };
        let header = if app.cfg.list { 86 } else { 88 };
        if app.cfg.list {
            c.fill(r(0, 78, pane, h - 78), 0, t.surface);
            c.fill(r(pane, 78, 1, h - 78), 0, t.edge);
        }
        let title = "All games";
        let title_size = if app.cfg.list { 19 } else { 26 };
        let yy = if app.cfg.list { 84 } else { 99 };
        c.label(r(pad, yy, 150, 42), title, title_size, t.fg, true);
        let count = r(pad + if app.cfg.list { 100 } else { 139 }, yy + 9, 42, 25);
        c.fill(count, 9, mix(t.panel, t.accent, 0.18));
        c.center(count, &app.order.len().to_string(), 13, t.hot, true);
        let controls = if app.cfg.list { 127 } else { 101 };
        let sort_x = if app.cfg.list { pad - 5 } else { w - pad - 213 };
        let sort = r(sort_x, controls, 161, 36);
        if !app.cfg.list {
            self.zoom_slider(app, r(sort_x - 286, controls, 260, 36));
            c.fill(r(sort_x - 13, controls + 7, 1, 22), 0, t.edge);
        }
        if self.hover == Sort || app.sort_open {
            c.fill(sort, 8, t.panel)
        }
        self.hits.push((sort, Sort));
        c.icon(r(sort.x, sort.y, 32, sort.h), "\u{e8cb}", 15, t.soft);
        c.label(
            r(sort.x + 32, sort.y, 115, sort.h),
            SORT_NAMES[app.cfg.sort],
            14,
            t.soft,
            true,
        );
        c.icon(
            r(sort.x + 128, controls, 28, 36),
            if app.sort_open {
                "\u{e70e}"
            } else {
                "\u{e70d}"
            },
            12,
            t.soft,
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
            let hidden_only = !app.games.is_empty() && app.games.iter().all(|g| g.record.hidden);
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
                } else if hidden_only {
                    "All games are hidden"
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
                if hidden_only {
                    self.button(
                        r(w / 2 - 102, y + 78, 204, 44),
                        Section(Tab::Hidden),
                        "Manage hidden games",
                        "",
                        true,
                    )
                } else if app.games.is_empty() {
                    c.center(
                        r(0, y + 58, w, 34),
                        "Select a parent folder containing games or a Steam library.",
                        15,
                        t.soft,
                        false,
                    );
                    self.button(
                        r(w / 2 - 91, y + 112, 182, 44),
                        Section(Tab::Folders),
                        "Manage folders",
                        "",
                        true,
                    );
                } else {
                    self.button(
                        r(w / 2 - 91, y + 78, 182, 44),
                        Clear,
                        "Clear search",
                        "",
                        true,
                    );
                }
            }
            return;
        }
        let top = 78 + header;
        let usable = w - 2 * pad + 22;
        let base = usable / ((w - 40) / 213).max(3) - 22;
        let step = (base * (100 + app.cfg.zoom) + 50) / 100 + 22;
        app.viewport = h - top;
        if app.cfg.list {
            app.cols = 1;
            app.row = 56;
        } else {
            app.cols = (usable / step).max(1) as usize;
            app.row = (step - 22) * 3 / 2 + if app.cfg.hide_time { 62 } else { 84 };
        }
        app.max_scroll =
            (app.order.len().div_ceil(app.cols) as i32 * app.row - app.viewport + 12).max(0);
        app.scroll = app.scroll.clamp(0, app.max_scroll);
        let state = c.clip(r(0, top, pane, h - top), 0);
        let y = top - app.scroll + 5;
        if app.cfg.list {
            self.list_rows(app, pane, top, y, true);
        } else {
            for j in visible_range(app) {
                let i = app.order[j];
                let start = j / app.cols * app.cols;
                let count = (app.order.len() - start).min(app.cols) as i32;
                let inset = (usable - count * step) / 2;
                let b = r(
                    pad + inset + (j % app.cols) as i32 * step,
                    y + 7 + (j / app.cols) as i32 * app.row,
                    step - 22,
                    app.row - if app.cfg.hide_time { 62 } else { 84 },
                );
                if b.y + b.h + 65 < top || b.y >= h + 10 {
                    continue;
                }
                let area = r(
                    b.x - 6,
                    (b.y - 7).max(top),
                    b.w + 12,
                    b.h + if app.cfg.hide_time { 44 } else { 66 } - (top - b.y + 7).max(0),
                );
                self.hits.push((area, Select(i)));
                app.targets.push((area, i));
                app.cards.push((b, i));
                self.cover(app, b, i, top);
                let g = &app.games[i];
                c.label(r(b.x, b.y + b.h + 9, b.w, 28), g.display(), 16, t.fg, true);
                if app.cfg.hide_time {
                    continue;
                }
                c.icon(r(b.x, b.y + b.h + 38, 17, 19), CLOCK, 12, t.soft);
                let time = if g.record.sessions == 0 && g.record.seconds == 0 {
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
            let height = i64::from(app.viewport);
            let max = i64::from(app.max_scroll);
            let size = (height * height / (height + max)).max(28);
            let start = top + ((height - size) * i64::from(app.scroll) / max) as i32;
            c.fill(r(pane - 6, start, 4, size as i32), 2, alpha(t.soft, 105));
        }
        if app.cfg.list {
            self.detail(app, r(pane + 1, 78, w - pane - 1, h - 78), false)
        }
    }
    fn list_rows(&mut self, app: &mut App, pane: i32, top: i32, y: i32, register: bool) {
        let c = self.c;
        let t = self.t;
        let h = c.h;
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
        for j in visible_range(app) {
            let i = app.order[j];
            let g = &app.games[i];
            let b = r(12, y + j as i32 * app.row, pane - 24, 52);
            if b.y + 52 < top || b.y >= h {
                continue;
            }
            if register {
                self.hits.push((
                    r(b.x, b.y.max(top), b.w, b.h - (top - b.y).max(0)),
                    Select(i),
                ));
                app.targets.push((self.hits.last().unwrap().0, i));
            }
            if self.hover == Select(i) && i != app.selected {
                c.fill(b, 10, t.panel)
            }
            let icon = r(b.x + 13, b.y + 9, 34, 34);
            let art = g.image(Slot::Icon).or(g.cover()).or(g.image(Slot::Banner));
            if let Some(img) = app.cache.get(art, 72) {
                c.image(icon, img, 7)
            } else {
                c.fill(icon, 8, t.panel);
                c.center(icon, &initials(g.display()), 14, t.hot, true)
            }
            c.label(
                r(b.x + 57, b.y, b.w - 88, b.h),
                g.display(),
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
            }
        }
    }
    fn cover(&mut self, app: &mut App, b: R, i: usize, top: i32) {
        let c = self.c;
        let t = self.t;
        let amt = app.lift.get(&i).map_or(0., |m| m.value());
        let card = if app.cfg.reduce_motion {
            b
        } else {
            b.grow((amt * 5.).round() as i32)
        };
        let g = &app.games[i];
        if amt > 0. {
            for k in 1..=6 {
                c.fill(card.grow(k), 14 + k, alpha(t.accent, (amt * 11.) as u32))
            }
        }
        let limit = if g.cover().is_some() {
            c.grid_image_limit(b.h)
        } else {
            432
        };
        if let Some(img) = app.cache.get(g.cover().or(g.image(Slot::Banner)), limit) {
            c.image(card, img, 13)
        } else {
            self.placeholder(card, g, &mut app.cache, app.cfg.plain_covers);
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
        if let Some((x, y)) = app.tilt.get(&i).filter(|_| !app.cfg.reduce_motion) {
            c.tilt(card, top, x.value(), y.value(), amt);
        }
    }
    fn placeholder(&self, b: R, g: &Game, cache: &mut Cache, plain: bool) {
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
        let (x, y) = (b.center().0, b.y + b.h * if plain { 50 } else { 40 } / 100);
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
        if let Some(img) = cache.get(g.image(Slot::Icon), 72) {
            c.image(r(x - 28, y - 28, 56, 56), img, 10)
        } else {
            c.center(
                r(x - 42, y - 42, 84, 84),
                &initials(g.display()),
                33,
                WHITE,
                true,
            )
        }
        if !plain {
            c.center(
                r(b.x + 8, b.y + b.h * 67 / 100, b.w - 16, 48),
                g.display(),
                20,
                WHITE,
                true,
            )
        }
        c.restore(state);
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
    fn sample_library(count: usize) -> App {
        let mut app = App::new(std::ptr::null_mut(), Config::default());
        app.page = Page::Library;
        app.games = (0..count)
            .map(|i| Game {
                name: format!("Game {i}"),
                dir: format!(r"D:\Games\Game {i}").into(),
                ..Default::default()
            })
            .collect();
        app.reorder();
        app
    }

    #[test]
    fn large_libraries_only_visit_visible_rows() {
        let _engine = Engine::start();
        let mut app = sample_library(50_000);
        let c = Canvas::new(1370, 1050, 1.);
        for list in [false, true] {
            app.cfg.list = list;
            app.scroll = 0;
            render(&mut app, &c);
            assert_eq!(app.targets.first().unwrap().1, app.order[0]);
            for scroll in [app.max_scroll / 2 + 17, app.max_scroll] {
                app.scroll = scroll;
                render(&mut app, &c);
                let range = visible_range(&app);
                assert!(range.len() < 100);
                // List also registers its fixed detail pane as a context target.
                let mut rows = app
                    .hits
                    .iter()
                    .filter_map(|(b, action)| {
                        if let Select(i) = action {
                            Some((b, i))
                        } else {
                            Option::None
                        }
                    })
                    .peekable();
                assert!(rows.peek().is_some());
                let mut last = Option::None;
                for (b, i) in rows {
                    assert!(app.order[range.clone()].contains(i));
                    last = Some(*i);
                    if b.h > 2 && b.y < c.h - 2 {
                        assert_eq!(app.hit((b.x + 3, b.y + 1)), Select(*i));
                    }
                }
                if scroll == app.max_scroll {
                    assert_eq!(last.as_ref(), app.order.last());
                }
            }
        }
    }

    #[test]
    fn transitions_follow_navigation_and_respect_reduced_motion() {
        let _engine = Engine::start();
        let mut app = sample_library(3);
        let c = Canvas::new(1220, 760, 1.);
        let grid = Scene::capture(&app);
        app.act(Select(1));
        let focus = Scene::capture(&app);
        let forward = grid.transition(focus, &app, c.w).unwrap();
        assert!(forward.rise > 0 && !forward.dismiss);
        assert_eq!(forward.pinned, (0, 78));
        app.go_back();
        let back = focus.transition(Scene::capture(&app), &app, c.w).unwrap();
        assert!(back.dismiss && back.rise > 0);
        app.cfg.list = true;
        app.order.reverse();
        render(&mut app, &c);
        let old = Scene::capture(&app);
        app.act(Select(0));
        let new = Scene::capture(&app);
        let change = old.transition(new, &app, c.w).unwrap();
        assert_eq!(change.pinned, (list_width(c.w) + 1, 78));
        assert!(change.rise > 0);
        render(&mut app, &c);
        let hits = app.hits.len();
        assert!(animate_list(&mut app, &c));
        assert_eq!(app.hits.len(), hits);
        app.games[0].art.hero = Some("banner.jpg".into());
        let loaded = Scene::capture(&app);
        assert_eq!(new.transition(loaded, &app, c.w).unwrap().rise, 0);
        app.act(Settings);
        let settings = Scene::capture(&app);
        app.act(Section(Tab::Artwork));
        let tab = Scene::capture(&app);
        assert_eq!(
            settings.transition(tab, &app, c.w).unwrap().pinned.0,
            settings_rail(c.w) + 1
        );
        app.cfg.reduce_motion = true;
        for (a, b) in [
            (grid, focus),
            (focus, grid),
            (old, new),
            (new, loaded),
            (settings, tab),
            (grid, Scene::Menu),
        ] {
            assert!(a.transition(b, &app, c.w).is_none());
        }
    }

    #[test]
    fn centered_grid_handles_partial_rows_zoom_search_and_navigation() {
        let _engine = Engine::start();
        let mut app = sample_library(7);
        let c = Canvas::new(1220, 1024, 1.);
        render(&mut app, &c);
        assert_eq!(app.cols, 5);
        assert_eq!(app.cards.len(), 7);
        for row in app.cards.chunks(app.cols) {
            let first = row[0].0;
            let last = row.last().unwrap().0;
            assert!((first.x - (c.w - last.x - last.w)).abs() <= 1);
            for &(card, i) in row {
                assert_eq!(app.hit((card.x + 10, card.y + 20)), Select(i));
            }
        }
        app.selected = 5;
        app.navigate(-5);
        assert_eq!(app.selected, 1);
        app.navigate(5);
        assert_eq!(app.selected, 5);
        app.selected = 4;
        app.navigate(5);
        assert_eq!(app.selected, 6);
        let top = app.cards[0].0.y;
        app.query = "Game 3".into();
        app.reorder();
        for zoom in [-40, 0, 60] {
            app.cfg.zoom = zoom;
            render(&mut app, &c);
            assert_eq!(app.cards.len(), 1);
            let (card, i) = app.cards[0];
            assert_eq!(i, 3);
            assert_eq!(card.y, top);
            assert!((card.center().0 - c.w / 2).abs() <= 1);
            assert_eq!(app.hit((c.w / 2, top + 20)), Select(3));
            assert_ne!(app.hit((45, top + 20)), Select(3));
        }
    }

    #[test]
    fn focus_actions_are_reachable_at_desktop_and_compact_sizes() {
        let _engine = Engine::start();
        let mut app = sample_library(1);
        let game = &mut app.games[0];
        game.name = "A long game title with an expanded subtitle and edition".into();
        game.art.description = "Additional details about this game. ".repeat(12);
        for (w, h, dpi) in [(1835, 1190, 1.), (1220, 760, 1.), (1150, 738, 1.25)] {
            let c = Canvas::new(w, h, dpi);
            for list in [false, true] {
                app.cfg.list = list;
                app.act(Select(0));
                render(&mut app, &c);
                assert_eq!(app.hits.iter().any(|(_, a)| *a == GridBack), !list);
                assert!(!app.hits.iter().any(|(_, a)| *a == Artwork));
                for action in [Play(0), Explore, Options] {
                    let b = app.hits.iter().find(|(_, a)| *a == action).unwrap().0;
                    assert!(b.x >= 0 && b.y >= 78 && b.x + b.w <= c.w && b.y + b.h <= c.h);
                    assert_eq!(app.hit(b.center()), action);
                }
                app.act(Options);
                render(&mut app, &c);
                let art = app.hits.iter().find(|(_, a)| *a == Artwork).unwrap().0;
                assert_eq!(app.hit(art.center()), Artwork);
                app.go_back();
                if !list {
                    app.go_back();
                    assert!(!app.grid_focus);
                }
            }
        }
    }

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
        let large = Canvas::new(2048, 1120, 1.25);
        render(&mut app, &large);
        large.png("target/wide.png");
        for (tab, name) in [
            (Tab::Artwork, "sources"),
            (Tab::Library, "preferences"),
            (Tab::Folders, "folders"),
            (Tab::Hidden, "hidden"),
        ] {
            app.tab = tab;
            render(&mut app, &c);
            c.png(&format!("target/{name}.png"));
        }
        app.tab = Tab::Appearance;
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
                dir: format!(r"D:\Games\{name}").into(),
                steam: Some(id),
                ..Default::default()
            };
            g.record.seconds = (id % 300000) as u64;
            g.record.sessions = 13;
            g.record.last = now() - 90000;
            g.art.description="Explore a vast city, meet its people and discover a story shaped by your decisions. Choose your own path through the world.".into();
            app.games.push(g);
        }
        app.reorder();
        app.selected = 2;
        app.lift.entry(2).or_default().to(1., false);
        let tilt = app.tilt.entry(2).or_default();
        tilt.0.to(-0.95, false);
        tilt.1.to(0.24, false);
        render(&mut app, &c);
        c.png("target/grid.png");
        app.act(Sort);
        render(&mut app, &c);
        assert_eq!(
            app.hits
                .iter()
                .filter(|(_, a)| matches!(a, SetSort(_)))
                .count(),
            4
        );
        c.png("target/sort.png");
        app.go_back();
        render(&mut app, &c);
        app.context((305, 277));
        assert_eq!(app.selected, 1);
        render(&mut app, &c);
        c.png("target/right-click.png");
        assert!(app.hits.iter().any(|(_, a)| *a == Play(1)));
        assert!(app.hits.iter().any(|(_, a)| *a == Artwork));
        app.act(Artwork);
        render(&mut app, &c);
        for slot in [Slot::Capsule, Slot::Banner, Slot::Icon] {
            assert!(app.hits.iter().any(|(_, a)| *a == ChooseImage(slot)));
        }
        app.act(CloseArtwork);
        app.cfg.list = true;
        app.focus(2, false);
        render(&mut app, &c);
        c.png("target/list.png");
        app.context((43, 307));
        assert_eq!(app.selected, 2);
        render(&mut app, &c);
        app.act(Dismiss);
        render(&mut app, &c);
        assert!(!app.hits.iter().any(|(_, a)| *a == Artwork));
        app.act(Options);
        render(&mut app, &c);
        assert!(app.hits.iter().any(|(_, a)| *a == Artwork));
        app.act(Artwork);
        render(&mut app, &c);
        c.png("target/art-editor.png");
        let art = Canvas::new(480, 720, 1.);
        art.image(r(0, 0, 480, 720), &sky::scene(), 0);
        art.png("target/sample.png");
        let record = &mut app.games[2].record;
        record.cover = "target/sample.png".into();
        record.banner = "target/sample.png".into();
        record.icon = concat!(env!("OUT_DIR"), "/orbit.ico").into();
        render(&mut app, &c);
        for slot in [Slot::Capsule, Slot::Banner, Slot::Icon] {
            assert!(app.hits.iter().any(|(_, a)| *a == ClearImage(slot)));
        }
        c.png("target/art-filled.png");
        app.act(CloseArtwork);
        app.cfg.list = false;
        app.lift.entry(2).or_default().to(1., false);
        let tilt = app.tilt.entry(2).or_default();
        tilt.0.to(1., false);
        tilt.1.to(-0.2, false);
        render(&mut app, &c);
        c.png("target/tilt.png");
        let wide_grid = Canvas::new(1844, 1185, 1.);
        let start = std::time::Instant::now();
        for _ in 0..10 {
            render(&mut app, &wide_grid);
        }
        println!(
            "Time to paint 10 full grid frames at 1844x1185 = {:?}",
            start.elapsed()
        );
        let start = std::time::Instant::now();
        for _ in 0..10 {
            assert!(animate_covers(&mut app, &wide_grid));
        }
        println!(
            "Time to paint 10 single-cover frames at 1844x1185 = {:?}",
            start.elapsed()
        );
        render(&mut app, &c);
        app.act(Select(2));
        render(&mut app, &c);
        c.png("target/detail.png");
        let original = app.games[2].clone();
        let game = &mut app.games[2];
        game.name = "Astral Vale".into();
        game.steam = Option::None;
        game.exe = Some(r"D:\Games\Astral Vale\Astral Vale.exe".into());
        game.art.description.clear();
        game.record.seconds = 3300;
        game.record.sessions = 1;
        game.record.last = now() - 2 * 86400;
        game.record.banner.clear();
        game.record.icon.clear();
        app.cfg.theme = 8;
        let oled = Canvas::new(1835, 1190, 1.);
        render(&mut app, &oled);
        oled.png("target/focus-oled.png");
        let band = Canvas::new(1440, 576, 1.);
        band.image(r(0, 0, 1440, 576), &sky::scene(), 0);
        band.png("target/banner.png");
        app.games[2].record.banner = "target/banner.png".into();
        app.games[2].art.description =
            format!("{} {}", original.art.description, original.art.description);
        render(&mut app, &c);
        c.png("target/focus-banner.png");
        let to = Scene::capture(&app);
        app.go_back();
        let grid = Canvas::new(c.w, c.h, 1.);
        render(&mut app, &grid);
        let effect = Scene::capture(&app).transition(to, &app, c.w).unwrap();
        let slide = Slide::new(grid, &c, effect);
        for n in [0, 25, 50, 75, 100] {
            slide
                .preview(&c, n as f32 / 100.)
                .png(&format!("target/transition-{n}.png"));
        }
        app.act(Select(2));
        app.cfg.theme = 6;
        app.games[2].name =
            "Astral Vale and the Nine Realms of the Underworld: Definitive Edition".into();
        app.games[2].exe = Some(r"D:\Games\Astral Vale and the Nine Realms of the Underworld\Windows\Win64\Astral Vale.exe".into());
        let small = Canvas::new(1150, 738, 1.25);
        render(&mut app, &small);
        small.png("target/focus-small.png");
        app.games[2] = original;
        app.cfg.theme = 0;
        app.go_back();
        app.order.truncate(3);
        render(&mut app, &c);
        c.png("target/centered.png");
        app.reorder();
        app.cfg.list = true;
        for slot in [Slot::Capsule, Slot::Banner, Slot::Icon] {
            app.games[2].record.set_image(slot, Default::default());
        }
        app.act(CloseArtwork);
        app.act(Begin(Field::Playtime));
        render(&mut app, &c);
        c.png("target/time-editor.png");
        app.act(CancelEdit);
        app.act(Begin(Field::Artwork));
        render(&mut app, &c);
        c.png("target/match.png");
        app.act(CancelEdit);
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
