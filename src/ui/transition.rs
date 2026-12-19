use super::*;
use std::time::Duration;

// Ordering gives forward and Back opposite travel. Game identity matters even
// when the shell stays fixed (List selection and arrow keys in Grid details).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Scene {
    Folder,
    Artwork,
    Grid,
    List(usize, bool),
    Focus(usize, bool),
    Settings(Tab),
    Menu,
    CustomArt,
    Editor,
}

impl Scene {
    pub fn capture(app: &App) -> Self {
        match app.page {
            Page::Folder => Self::Folder,
            Page::Artwork => Self::Artwork,
            Page::Settings => Self::Settings(app.tab),
            Page::Library if app.editor.is_some() => Self::Editor,
            Page::Library if app.custom_art => Self::CustomArt,
            Page::Library if app.menu_open() => Self::Menu,
            Page::Library => {
                let i = app.selected;
                let banner = app
                    .games
                    .get(i)
                    .is_some_and(|g| g.image(Slot::Banner).is_some());
                if app.grid_focus {
                    Self::Focus(i, banner)
                } else if app.cfg.list {
                    Self::List(i, banner)
                } else {
                    Self::Grid
                }
            }
        }
    }

    fn library(self) -> bool {
        matches!(self, Self::Grid | Self::List(..) | Self::Focus(..))
    }

    pub fn transition(self, next: Self, app: &App, width: i32) -> Option<Transition> {
        use Scene::*;
        if self == next || app.cfg.reduce_motion || matches!(self, Editor) || matches!(next, Editor)
        {
            return Option::None;
        }
        let direction = if next > self { 1 } else { -1 };
        let mut pinned = if self.library() && next.library() {
            (0, 78)
        } else {
            (0, 0)
        };
        let (ms, travel) = match (self, next) {
            (CustomArt, _) | (_, CustomArt) => (180, (0, 0)),
            (Menu, _) | (_, Menu) => (130, (0, 0)),
            (Settings(_), Settings(_)) => {
                pinned.0 = settings_rail(width) + 1;
                (235, (0, 30 * direction))
            }
            (List(a, _), List(b, _)) => {
                pinned.0 = list_width(width) + 1;
                if a == b {
                    (240, (0, 0))
                } else {
                    // Use visible order for recently played and other custom sorts.
                    let index = |i| app.order.iter().position(|&g| g == i);
                    (260, (0, if index(b) > index(a) { 36 } else { -36 }))
                }
            }
            (Focus(a, _), Focus(b, _)) if a == b => (240, (0, 0)),
            (Grid, Focus(..)) | (Focus(..), Grid) => (360, (88 * direction, 0)),
            _ => (295, (56 * direction, 0)),
        };
        Some(Transition {
            duration: Duration::from_millis(ms),
            pinned,
            travel,
            background: Theme::new(app.cfg.theme).bg,
        })
    }
}
