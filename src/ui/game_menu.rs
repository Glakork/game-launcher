use super::*;

const PICTURE: &str = "\u{eb9f}";

impl Ui<'_> {
    pub(super) fn context_menu(&mut self, app: &App, anchor: (i32, i32)) {
        let i = app.selected;
        let g = &app.games[i];
        let c = self.c;
        let t = self.t;
        let mut entries = vec![
            (Play(i), app.status(i).unwrap_or("Play"), PLAY, false),
            (
                Star(i),
                if g.record.star {
                    "Remove from favorites"
                } else {
                    "Add to favorites"
                },
                if g.record.star { FULL } else { STAR },
                false,
            ),
            (Begin(Field::Name), "Rename", "\u{e70f}", true),
            (Begin(Field::Playtime), "Edit playtime", CLOCK, false),
            (Begin(Field::Sessions), "Edit sessions", "\u{e7fc}", false),
            (Artwork, "Custom artwork", PICTURE, true),
        ];
        if app.cfg.source != 2 {
            entries.push((
                Begin(Field::Artwork),
                "Match artwork by title",
                "\u{e721}",
                false,
            ))
        }
        entries.extend([
            (Exe, "Choose executable…", "\u{e8a5}", false),
            (Explore, "Open game folder", FOLDER, false),
            (Reset, "Reset overrides", "\u{e777}", true),
            (Hide(i), "Hide from library", "\u{ed1a}", false),
        ]);
        let h = 56 + entries.len() as i32 * 36 + 27;
        let w = 278;
        let x = anchor.0.clamp(10, c.w - w - 10);
        let y = anchor.1.clamp(10, c.h - h - 10);
        let b = r(x, y, w, h);
        self.hits.clear();
        self.hits.push((r(0, 0, c.w, c.h), Dismiss));
        for n in 1..=8 {
            c.fill(r(x, y + 4, w, h).grow(n * 2), 14 + n * 2, 0x09000000)
        }
        let panel = mix(t.surface, t.fg, 0.045);
        c.fill(b, 14, panel);
        c.stroke(b, 14, mix(t.edge, t.fg, 0.08), 1.);
        c.label(r(x + 17, y + 3, w - 33, 39), g.display(), 14, t.soft, true);
        c.fill(r(x + 12, y + 43, w - 24, 1), 0, t.edge);
        let mut y = y + 49;
        for (a, label, icon, divider) in entries {
            if divider {
                c.fill(r(x + 12, y + 4, w - 24, 1), 0, t.edge);
                y += 9
            }
            let row = r(x + 7, y, w - 14, 36);
            self.hits.push((row, a));
            let hot = self.hover == a;
            if hot {
                c.fill(row, 8, mix(panel, t.accent, 0.24))
            }
            let color = if a == Play(i) || hot { t.hot } else { t.fg };
            c.icon(
                r(x + 12, y, 32, 36),
                icon,
                16,
                if hot || a == Play(i) { t.hot } else { t.soft },
            );
            c.label(r(x + 51, y, w - 63, 36), label, 15, color, true);
            if a == Begin(Field::Name) {
                c.center(r(x + w - 51, y, 41, 36), "F2", 12, t.soft, false)
            }
            y += 36;
        }
    }

    fn dialog(&mut self, b: R, cancel: Action) {
        let c = self.c;
        let t = self.t;
        self.hits.clear();
        self.hits.push((r(0, 0, c.w, c.h), cancel));
        self.hits.push((b, Action::None));
        c.fill(r(0, 0, c.w, c.h), 0, 0xb0070512);
        for i in 1..=8 {
            c.fill(b.grow(2 * i), 18 + i, 0x08000000)
        }
        c.fill(b, 18, mix(t.bg, t.fg, 0.055));
        c.stroke(b, 18, t.edge, 1.);
    }

    pub(super) fn editor(&mut self, app: &App) {
        let Some(e) = &app.editor else { return };
        let c = self.c;
        let t = self.t;
        let p = editor::panel(c.w, c.h);
        let x = p.x + 30;
        let y = p.y;
        self.dialog(p, CancelEdit);
        let (title, help, button) = match e.field {
            Field::Name => (
                "Rename game",
                "Leave blank to restore the detected name. Files stay unchanged.",
                "Save name",
            ),
            Field::Playtime => (
                "Edit playtime",
                "Use hours and minutes (12:30) or decimal hours (12.5).",
                "Save playtime",
            ),
            Field::Sessions => (
                "Edit sessions",
                "Enter the total number of sessions, including zero.",
                "Save sessions",
            ),
            Field::Artwork => (
                "Match artwork by title",
                "Custom images take priority. Leave blank for the original title.",
                "Find artwork",
            ),
        };
        c.label(r(x, y + 20, 462, 38), title, 25, t.fg, true);
        c.label(
            r(x, y + 61, 462, 28),
            app.games[app.selected].display(),
            16,
            t.soft,
            true,
        );
        let input = editor::input(c.w, c.h);
        c.fill(
            input,
            9,
            if app.cfg.theme == 6 {
                WHITE
            } else {
                0xff14111c
            },
        );
        c.stroke(input, 9, t.hot, 1.5);
        if app.hwnd.is_null() {
            c.label(r(x + 13, y + 106, 431, 46), &e.value, 17, t.fg, false)
        }
        c.body(
            r(x, y + 166, 462, 47),
            e.error.unwrap_or(help),
            14,
            if e.error.is_some() {
                if app.cfg.theme == 6 {
                    0xffb82133
                } else {
                    0xffff9ca4
                }
            } else {
                t.soft
            },
        );
        self.button(r(x, y + 226, 142, 45), CancelEdit, "Cancel", "", false);
        self.button(r(x + 156, y + 226, 308, 45), SaveEdit, button, "", true);
    }

    pub(super) fn artwork(&mut self, app: &mut App) {
        let c = self.c;
        let t = self.t;
        let g = &app.games[app.selected];
        let p = r((c.w - 790) / 2, (c.h - 524) / 2, 790, 524);
        self.dialog(p, CloseArtwork);
        let x = p.x + 30;
        let y = p.y;
        c.label(r(x, y + 22, 530, 39), "Custom artwork", 26, t.fg, true);
        c.label(r(x, y + 62, 580, 24), g.display(), 16, t.soft, true);
        self.button(r(x + 632, y + 29, 98, 41), CloseArtwork, "Done", "", true);
        for (slot, label, help, preview, tx, ty) in [
            (
                Slot::Capsule,
                "Capsule",
                "Grid cover  ·  2:3",
                r(x, y + 115, 180, 270),
                x,
                y + 399,
            ),
            (
                Slot::Banner,
                "Banner",
                "Game details  ·  5:2",
                r(x + 209, y + 115, 521, 202),
                x + 209,
                y + 333,
            ),
            (
                Slot::Icon,
                "Icon",
                "List view  ·  1:1",
                r(x + 209, y + 398, 78, 78),
                x + 305,
                y + 414,
            ),
        ] {
            let action = ChooseImage(slot);
            let active = self.hover == action;
            let manual = !g.record.image(slot).as_os_str().is_empty();
            let img = app
                .cache
                .get(g.image(slot), if slot == Slot::Banner { 1440 } else { 432 });
            c.fill(preview, 11, mix(t.bg, t.accent, 0.07));
            if let Some(img) = img {
                c.image(preview, img, 11)
            } else {
                c.icon(
                    preview,
                    PICTURE,
                    if slot == Slot::Icon { 25 } else { 34 },
                    t.hot,
                );
            }
            if active {
                c.fill(preview, 11, 0x78000000);
                c.icon(preview, "\u{e710}", 25, WHITE)
            }
            c.stroke(preview, 11, if active { t.hot } else { t.edge }, 1.3);
            self.hits.push((preview, action));
            c.label(r(tx, ty, 176, 22), label, 16, t.fg, true);
            c.label(r(tx, ty + 23, 183, 20), help, 13, t.soft, false);
            let (bx, by) = if slot == Slot::Capsule {
                (x, y + 454)
            } else {
                (x + 550, ty + 1)
            };
            self.button(
                r(bx, by, if manual { 131 } else { 180 }, 39),
                action,
                if manual {
                    "Replace…"
                } else {
                    "Choose image…"
                },
                "",
                false,
            );
            if manual {
                self.tool(r(bx + 138, by, 42, 39), ClearImage(slot), "\u{e777}", false)
            }
        }
        c.fill(r(x + 209, y + 385, 521, 1), 0, t.edge);
        c.label(
            r(x + 209, y + 487, 530, 22),
            "PNG, JPEG, BMP, GIF, TIFF or ICO. Use the reset arrow to remove a custom image.",
            12,
            t.soft,
            false,
        );
    }
}
