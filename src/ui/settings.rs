use super::*;

const NAV: [(Tab, &str, &str); 5] = [
    (Tab::Appearance, "Appearance", "\u{e790}"),
    (Tab::Library, "Library", "\u{e80a}"),
    (Tab::Folders, "Game folders", FOLDER),
    (Tab::Artwork, "Artwork", "\u{eb9f}"),
    (Tab::Hidden, "Hidden games", "\u{ed1a}"),
];

impl Ui<'_> {
    pub(super) fn settings(&mut self, app: &mut App) {
        let c = self.c;
        let t = self.t;
        let rail = (c.w * 22 / 100).clamp(213, 316);
        let pad = (c.w / 28).clamp(27, 70);
        let w = (c.w - rail - pad * 2).min(1340);
        let x = rail + (c.w - rail - w) / 2;
        let top = (c.h / 22).clamp(19, 48);
        c.fill(r(0, 0, rail, c.h), 0, t.surface);
        c.fill(r(rail, 0, 1, c.h), 0, t.edge);
        self.brand(28, top + 3, false);
        c.label(r(29, top + 77, rail - 48, 25), "SETTINGS", 12, t.soft, true);
        let mut title = "";
        let row = (c.h / 13).clamp(49, 62);
        let hidden = app.hidden();
        for (n, (tab, label, icon)) in NAV.into_iter().enumerate() {
            let b = r(14, top + 117 + n as i32 * row, rail - 28, row - 6);
            self.hits.push((b, Section(tab)));
            let on = app.tab == tab;
            if on {
                title = label;
                c.grad(
                    b,
                    11,
                    mix(t.surface, t.accent, 0.33),
                    mix(t.surface, t.accent, 0.13),
                    true,
                );
                c.fill(r(b.x, b.y + 11, 4, b.h - 22), 2, t.hot);
            } else if self.hover == Section(tab) {
                c.fill(b, 11, t.panel)
            }
            c.icon(
                r(b.x + 9, b.y, 36, b.h),
                icon,
                18,
                if on { t.hot } else { t.soft },
            );
            c.label(
                r(b.x + 50, b.y, b.w - 54, b.h),
                label,
                15,
                if on { t.fg } else { t.soft },
                true,
            );
            if tab == Tab::Hidden && !hidden.is_empty() && rail >= 248 {
                let count = r(rail - 59, b.center().1 - 12, 33, 24);
                c.fill(count, 9, t.panel);
                c.center(count, &hidden.len().to_string(), 12, t.soft, true)
            }
        }
        c.fill(r(27, c.h - 83, rail - 54, 1), 0, t.edge);
        c.label(
            r(27, c.h - 68, rail - 44, 25),
            concat!("Orbit  ", env!("CARGO_PKG_VERSION")),
            14,
            t.fg,
            true,
        );
        c.label(
            r(27, c.h - 44, rail - 44, 22),
            "Changes save automatically",
            12,
            t.soft,
            false,
        );
        c.label(r(x, top - 3, w - 130, 48), title, 31, t.fg, true);
        self.button(r(x + w - 108, top, 108, 42), Done, "Done", "\u{e73e}", true);
        let intro=match app.tab{
            Tab::Appearance=>"Choose a theme and adjust how game covers look.",
            Tab::Library=>"Set how Orbit organizes games and behaves when you play.",
            Tab::Folders=>"Orbit scans these folders for games. Removing a folder keeps your files and history.",
            Tab::Artwork=>"Choose where to find artwork for games from any store.",
            Tab::Hidden=>"Restore games and tools you previously hid from your library.",
        };
        c.label(r(x, top + 47, w, 27), intro, 15, t.soft, false);
        let y = top + 94;
        let h = c.h - y - top;
        match app.tab {
            Tab::Appearance => {
                let gap = (w / 62).clamp(11, 21);
                let tw = (w - 2 * gap) / 3;
                let rh = (h / 8).clamp(48, 75);
                let th = ((h - 3 * rh - gap * 4) / 3).min(198);
                for (n, index) in [5, 1, 4, 0, 3, 2, 6, 7, 8].into_iter().enumerate() {
                    let col = n as i32 % 3;
                    let b = r(
                        x + col * (tw + gap),
                        y + n as i32 / 3 * (th + gap),
                        if col == 2 { w - 2 * (tw + gap) } else { tw },
                        th,
                    );
                    self.swatch(b, index, app.cfg.theme == index);
                }
                let base = y + 3 * (th + gap) + gap;
                let bounds = r(x, base, w, rh * 3);
                self.group(bounds);
                self.segments(
                    r(x, base, w, rh),
                    "Cover size",
                    &[("Small", Size(1)), ("Medium", Size(0)), ("Large", Size(2))],
                    Size(app.cfg.cover_size),
                );
                self.switch(
                    r(x, base + rh, w, rh),
                    "Reduce motion",
                    "Turn off the card lift and sliding selection.",
                    Pref::Motion,
                    app.cfg.reduce_motion,
                );
                self.switch(
                    r(x, base + rh * 2, w, rh),
                    "Simplify placeholder covers",
                    "Show only initials or an icon when artwork is missing.",
                    Pref::Plain,
                    app.cfg.plain_covers,
                );
            }
            Tab::Library => {
                let space = 16;
                let rh = ((h - space) / 7).clamp(50, 95);
                self.group(r(x, y, w, 4 * rh));
                self.segments(
                    r(x, y, w, rh),
                    "Layout",
                    &[("Grid", List(false)), ("List", List(true))],
                    List(app.cfg.list),
                );
                self.segments(
                    r(x, y + rh, w, rh),
                    "Sort by",
                    &[
                        ("Name", SetSort(0)),
                        ("Recent", SetSort(1)),
                        ("Playtime", SetSort(2)),
                        ("Sessions", SetSort(3)),
                    ],
                    SetSort(app.cfg.sort),
                );
                self.switch(
                    r(x, y + rh * 2, w, rh),
                    "Favorites first",
                    "Keep starred games at the top of each view.",
                    Pref::Favorites,
                    app.cfg.favorites_first,
                );
                self.switch(
                    r(x, y + rh * 3, w, rh),
                    "Show playtime",
                    "Show time played below each grid cover.",
                    Pref::Time,
                    !app.cfg.hide_time,
                );
                let y = y + 4 * rh + space;
                self.group(r(x, y, w, 3 * rh));
                self.switch(
                    r(x, y, w, rh),
                    "Start maximized",
                    "Open Orbit at the full size of your desktop.",
                    Pref::Maximize,
                    app.cfg.maximize,
                );
                self.switch(
                    r(x, y + rh, w, rh),
                    "Minimize when playing",
                    "Keep tracking time while the window is minimized.",
                    Pref::Minimize,
                    app.cfg.minimize,
                );
                self.switch(
                    r(x, y + rh * 2, w, rh),
                    "Return after playing",
                    "Restore the window when the last game exits.",
                    Pref::Restore,
                    app.cfg.restore,
                );
            }
            Tab::Folders | Tab::Hidden => {
                let folders = app.tab == Tab::Folders;
                let count = if folders {
                    app.cfg.folders.len()
                } else {
                    hidden.len()
                };
                let rh = (h / 7).clamp(62, 85);
                let rows = ((h - 74) / rh).max(1) as usize;
                app.page_rows = rows;
                app.folders_offset = app.folders_offset.min(count.saturating_sub(rows));
                let start = app.folders_offset;
                let end = (start + rows).min(count);
                if folders {
                    self.button(r(x, y, 156, 42), Add, "Add folder", "\u{e710}", true);
                    self.button(
                        r(x + 168, y, 158, 42),
                        Scan,
                        if app.busy { "Scanning…" } else { "Rescan" },
                        "\u{e72c}",
                        false,
                    );
                } else if count != 0 {
                    c.label(
                        r(x, y, w - 220, 42),
                        &format!("{} hidden", count),
                        18,
                        t.fg,
                        true,
                    );
                }
                if count > rows {
                    c.center(
                        r(x + w - 221, y, 127, 42),
                        &format!("{}–{} of {}", start + 1, end, count),
                        14,
                        t.soft,
                        true,
                    );
                    self.tool(r(x + w - 86, y, 40, 40), Prev, "\u{e70e}", false);
                    self.tool(r(x + w - 40, y, 40, 40), More, "\u{e70d}", false);
                }
                let base = y + 63;
                if count == 0 {
                    let mid = y + h / 2;
                    c.icon(r(x, mid - 92, w, 67), "\u{ed1a}", 42, t.hot);
                    c.center(r(x, mid - 17, w, 38), "No hidden games", 23, t.fg, true);
                    c.center(
                        r(x, mid + 26, w, 32),
                        "Right-click a game and choose Hide from library to move it here.",
                        15,
                        t.soft,
                        false,
                    );
                } else {
                    self.group(r(x, base, w, (end - start) as i32 * rh));
                    for j in start..end {
                        let y = base + (j - start) as i32 * rh;
                        if j != start {
                            c.fill(r(x + 18, y, w - 36, 1), 0, t.edge)
                        }
                        let ic = r(x + 17, y + rh / 2 - 19, 38, 38);
                        c.fill(ic, 10, mix(t.panel, t.accent, 0.13));
                        if folders {
                            let folder = &app.cfg.folders[j];
                            c.icon(ic, FOLDER, 20, t.hot);
                            c.label(
                                r(x + 68, y + rh / 2 - 24, w - 192, 25),
                                &folder
                                    .file_name()
                                    .unwrap_or(folder.as_os_str())
                                    .to_string_lossy(),
                                16,
                                t.fg,
                                true,
                            );
                            c.label(
                                r(x + 68, y + rh / 2 + 1, w - 192, 23),
                                &folder.display().to_string(),
                                14,
                                t.soft,
                                false,
                            );
                            self.tool(
                                r(x + w - 104, y + rh / 2 - 20, 40, 40),
                                OpenRoot(j),
                                "\u{e8a7}",
                                false,
                            );
                            if count > 1 {
                                self.tool(
                                    r(x + w - 55, y + rh / 2 - 20, 40, 40),
                                    Remove(j),
                                    "\u{e74d}",
                                    false,
                                )
                            }
                        } else {
                            let i = hidden[j];
                            let g = &app.games[i];
                            c.center(ic, &initials(g.display()), 14, t.hot, true);
                            c.label(
                                r(x + 68, y + rh / 2 - 25, w - 210, 26),
                                g.display(),
                                16,
                                t.fg,
                                true,
                            );
                            c.label(
                                r(x + 68, y + rh / 2, w - 210, 23),
                                &g.dir.display().to_string(),
                                14,
                                t.soft,
                                false,
                            );
                            self.button(
                                r(x + w - 126, y + rh / 2 - 19, 108, 38),
                                Hide(i),
                                "Restore",
                                "",
                                false,
                            );
                        }
                    }
                }
            }
            Tab::Artwork => {
                self.sources(x, y, w, app.cfg.source, false);
                let base = y + 268;
                let rh = ((h - 268) / 2).clamp(58, 93);
                self.group(r(x, base, w, 2 * rh));
                for (n, icon, label, help) in [
                    (
                        0,
                        "\u{eb9f}",
                        "Custom artwork",
                        "Right-click a game or use Artwork on its details page.",
                    ),
                    (
                        1,
                        "\u{e721}",
                        "Fix a match",
                        "Choose Match artwork by title to try another name.",
                    ),
                ] {
                    let y = base + n * rh;
                    if n != 0 {
                        c.fill(r(x + 18, y, w - 36, 1), 0, t.edge)
                    }
                    c.icon(r(x + 12, y, 44, rh), icon, 20, t.hot);
                    c.label(
                        r(x + 66, y + rh / 2 - 24, w - 84, 24),
                        label,
                        16,
                        t.fg,
                        true,
                    );
                    c.label(r(x + 66, y + rh / 2, w - 86, 23), help, 14, t.soft, false);
                }
            }
        }
    }
    fn group(&self, b: R) {
        self.c.fill(b, 15, self.t.surface);
        self.c.stroke(b, 15, self.t.edge, 1.);
    }
    fn segments(&mut self, b: R, label: &str, options: &[(&str, Action)], selected: Action) {
        let t = self.t;
        let c = self.c;
        if label == "Sort by" {
            c.fill(r(b.x + 18, b.y, b.w - 36, 1), 0, t.edge)
        }
        c.label(r(b.x + 20, b.y, 160, b.h), label, 16, t.fg, true);
        let step = ((b.w - 175) / options.len() as i32).min((b.w / 8).clamp(95, 134));
        let bw = step * options.len() as i32;
        let h = (b.h - 14).min(43);
        let bar = r(b.x + b.w - 19 - bw, b.center().1 - h / 2, bw, h);
        c.fill(bar, 9, t.panel);
        for (n, (name, action)) in options.iter().enumerate() {
            let item = r(bar.x + step * n as i32, bar.y, step, h).grow(-3);
            self.hits.push((item, *action));
            if *action == selected {
                c.fill(item, 7, t.accent)
            } else if self.hover == *action {
                c.fill(item, 7, t.edge)
            }
            c.center(
                item,
                name,
                14,
                if *action == selected { WHITE } else { t.soft },
                true,
            );
        }
    }
    fn switch(&mut self, b: R, title: &str, desc: &str, p: Pref, enabled: bool) {
        let t = self.t;
        let c = self.c;
        self.hits.push((b, Toggle(p)));
        if p != Pref::Maximize {
            c.fill(r(b.x + 18, b.y, b.w - 36, 1), 0, t.edge)
        }
        if self.hover == Toggle(p) {
            c.fill(b.grow(-4), 9, alpha(t.accent, 22))
        }
        let mid = b.center().1;
        c.label(r(b.x + 20, mid - 23, b.w - 100, 24), title, 16, t.fg, true);
        c.label(r(b.x + 20, mid + 1, b.w - 100, 21), desc, 13, t.soft, false);
        let x = b.x + b.w - 70;
        c.fill(
            r(x, mid - 12, 47, 25),
            13,
            if enabled {
                t.accent
            } else {
                mix(t.bg, t.fg, 0.23)
            },
        );
        c.fill(
            r(x + if enabled { 25 } else { 3 }, mid - 9, 19, 19),
            10,
            WHITE,
        );
    }

    fn swatch(&mut self, b: R, i: usize, active: bool) {
        let c = self.c;
        let t = self.t;
        self.hits.push((b, Action::Theme(i)));
        let (bg, accent) = PALETTES[i];
        let (sky, sun, rim) = match i {
            0 => (0xff5437ab, 0xffc2adff, 0xff9462ff),
            1 => (0xff921a39, 0xffffbf9c, 0xfffe365e),
            2 => (0xff0b7359, 0xffa3ffdc, 0xff20c699),
            3 => (0xff1646ad, 0xffa9e7ff, 0xff3384ff),
            4 => (0xffa33273, 0xffffc8ed, 0xffff6eba),
            5 => (0xff66162d, 0xffef9085, 0xffb8294b),
            6 => (0xffd1d5ef, WHITE, 0xff958ebe),
            7 => (0xff373846, 0xffc7c6d6, 0xff757787),
            _ => (0xff060609, 0xff34303d, 0xffa178ff),
        };
        let clip = c.clip(b, 13);
        c.grad(b, 0, bg, sky, true);
        let d = (b.h * 98 / 100).min(b.w / 2);
        let cx = b.x + b.w - (b.w / 4);
        let cy = b.y + b.h / 2 + 2;
        for k in 0..24i32 {
            let seed = (k * 7907 + i as i32 * 3011) % 1447;
            let x = b.x + seed * b.w / 1447;
            let y = b.y + ((seed * 91) % 1429) * b.h / 1429;
            c.fill(
                r(
                    x,
                    y,
                    if k % 5 == 0 { 2 } else { 1 },
                    if k % 5 == 0 { 2 } else { 1 },
                ),
                1,
                alpha(
                    if i == 6 { 0 } else { WHITE },
                    if k % 5 == 0 { 152 } else { 92 },
                ),
            );
        }
        for n in [17, 34, 56] {
            let rad = d / 2 + n;
            c.stroke(
                r(cx - rad, cy - rad, rad * 2, rad * 2),
                rad,
                alpha(rim, 55),
                1.,
            );
        }
        let orb = r(cx - d / 2, cy - d / 2, d, d);
        let tilt = if i.is_multiple_of(2) { -18. } else { 18. };
        let ring = if i == 6 { rim } else { sun };
        c.ring(orb, tilt, false, alpha(ring, 134), 2.);
        c.grad(orb, d / 2, sun, if i == 6 { sky } else { bg }, false);
        c.grad(
            orb,
            d / 2,
            alpha(sky, 0),
            alpha(if i == 6 { rim } else { bg }, 210),
            true,
        );
        c.stroke(orb, d / 2, alpha(rim, 135), 1.);
        c.ring(orb, tilt, true, alpha(ring, 55), 6.);
        c.ring(orb, tilt, true, alpha(ring, 225), 2.);
        c.grad(b, 0, alpha(bg, 0), alpha(bg, 196), false);
        let fg = if i == 6 { 0xff1e1a33 } else { WHITE };
        let chip = if i == 6 {
            WHITE
        } else if i == 8 {
            0xff000000
        } else {
            accent
        };
        let cy = b.y + b.h - 25;
        c.fill(r(b.x + 16, cy - 7, 14, 14), 7, chip);
        c.stroke(r(b.x + 16, cy - 7, 14, 14), 7, alpha(fg, 104), 1.);
        c.label(
            r(b.x + 38, cy - 17, b.w - 47, 34),
            THEME_NAMES[i],
            17,
            fg,
            true,
        );
        c.restore(clip);
        if active {
            c.stroke(b.grow(3), 16, t.hot, 2.);
            let check = r(b.x + 13, b.y + 12, 24, 24);
            c.fill(check, 12, if i == 6 { t.accent } else { WHITE });
            c.icon(
                check,
                "\u{e73e}",
                14,
                if i == 6 { WHITE } else { 0xff161227 },
            );
        } else {
            c.stroke(
                b,
                13,
                if self.hover == Action::Theme(i) {
                    t.hot
                } else {
                    t.edge
                },
                1.,
            );
        }
    }
}
