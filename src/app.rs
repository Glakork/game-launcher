mod work;
use crate::{
    draw::{Cache, R},
    editor::{Editor, Field},
    library::{self, now, Art, Config, Game, Slot},
    platform::{self, Pick},
    store, wide,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    process::{Child, Command},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub const WAKE: u32 = WM_APP + 1;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tab {
    Appearance,
    Library,
    Folders,
    Artwork,
    Hidden,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pref {
    Motion,
    Time,
    Minimize,
    Restore,
    Maximize,
    Plain,
}
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Action {
    #[default]
    None,
    PickFolder,
    Next,
    Back,
    Finish,
    Source(usize),
    Theme(usize),
    Settings,
    Done,
    Add,
    Remove(usize),
    Prev,
    More,
    List(bool),
    Search,
    Clear,
    Sort,
    Scan,
    Select(usize),
    Play(usize),
    Options,
    Begin(Field),
    SaveEdit,
    CancelEdit,
    Dismiss,
    Section(Tab),
    Toggle(Pref),
    SetSort(usize),
    Scale,
    Zoom(i32),
    Hide(usize),
    OpenRoot(usize),
    Artwork,
    CloseArtwork,
    ChooseImage(Slot),
    ClearImage(Slot),
    Exe,
    Reset,
    Explore,
    GridBack,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Folder,
    Artwork,
    Library,
    Settings,
}
enum Event {
    Scanned(usize, Vec<Game>, usize, bool),
    Art(usize, usize, Art),
    ArtworkError(usize, String),
    Finished(usize, Vec<String>),
}

#[derive(Default)]
pub struct Motion {
    duration: Duration,
    start: f32,
    end: f32,
    at: Option<Instant>,
}
impl Motion {
    pub fn value(&self) -> f32 {
        let t = self.at.map_or(1., |at| {
            (at.elapsed().as_secs_f32() / self.duration.as_secs_f32()).min(1.)
        });
        self.end + (self.start - self.end) * (1. - t).powi(3)
    }
    pub fn to(&mut self, end: f32, animate: bool) {
        self.retarget(end, animate, 145)
    }
    fn track(&mut self, end: f32) {
        self.retarget(end, true, 85)
    }
    fn retarget(&mut self, end: f32, animate: bool, ms: u64) {
        if animate && self.end == end {
            return;
        }
        self.start = self.value();
        self.end = end;
        self.duration = Duration::from_millis(ms);
        self.at = (animate && self.start != end).then(Instant::now);
    }
    pub fn restart(&mut self) {
        if self.at.is_some() {
            self.at = Some(Instant::now());
        }
    }
    fn active(&self) -> bool {
        self.at.is_some_and(|t| t.elapsed() < self.duration)
    }
}

enum Process {
    Steam(u32),
    Direct(Child),
}
struct Session {
    process: Process,
    requested: Instant,
    tick: Option<Instant>,
    saved: Instant,
}
impl Session {
    fn active(&mut self) -> bool {
        match &mut self.process {
            Process::Steam(id) => platform::running(*id),
            Process::Direct(child) => matches!(child.try_wait(), Ok(None)),
        }
    }
}
pub struct App {
    pub cfg: Config,
    pub page: Page,
    pub games: Vec<Game>,
    pub order: Vec<usize>,
    pub selected: usize,
    pub hover: Action,
    pub hits: Vec<(R, Action)>,
    pub mouse: (i32, i32),
    pub scroll: i32,
    pub max_scroll: i32,
    pub lift: HashMap<usize, Motion>,
    pub highlight: Motion,
    pub cache: Cache,
    pub grid_focus: bool,
    pub sort_open: bool,
    pub slider: Option<R>,
    pub dragging: bool,
    pub cards: Vec<(R, usize)>,
    pub tilt: HashMap<usize, (Motion, Motion)>,
    excluded: Arc<Mutex<HashSet<String>>>,
    misses: Vec<String>,
    pub menu: Option<(i32, i32)>,
    pub targets: Vec<(R, usize)>,
    pub tab: Tab,
    pub page_rows: usize,
    pub query: String,
    pub typing: bool,
    pub editor: Option<Editor>,
    pub custom_art: bool,
    pub folders_offset: usize,
    pub busy: bool,
    pub online: bool,
    pub message: Option<(String, Instant)>,
    pub cols: usize,
    pub row: i32,
    pub viewport: i32,
    pub hwnd: HWND,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    generation: Arc<AtomicUsize>,
    sessions: HashMap<String, Session>,
    scans: work::Worker,
    downloads: work::Worker,
    file: PathBuf,
}

impl Drop for App {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
}

impl App {
    pub fn new(hwnd: HWND, cfg: Config) -> Self {
        let (tx, rx) = mpsc::channel();
        let page = if cfg.folders.is_empty() {
            Page::Folder
        } else if cfg.review_art {
            Page::Artwork
        } else {
            Page::Library
        };
        Self {
            cfg,
            page,
            games: vec![],
            order: vec![],
            selected: 0,
            hover: Action::None,
            hits: vec![],
            mouse: (-1, -1),
            scroll: 0,
            max_scroll: 0,
            lift: HashMap::new(),
            highlight: Motion::default(),
            cache: Cache::default(),
            grid_focus: false,
            sort_open: false,
            slider: None,
            dragging: false,
            cards: vec![],
            tilt: HashMap::new(),
            excluded: Arc::default(),
            misses: vec![],
            menu: None,
            targets: vec![],
            tab: Tab::Appearance,
            page_rows: 3,
            query: String::new(),
            typing: false,
            editor: None,
            custom_art: false,
            folders_offset: 0,
            busy: false,
            online: false,
            message: None,
            cols: 1,
            row: 54,
            viewport: 400,
            hwnd,
            tx,
            rx,
            generation: Arc::default(),
            sessions: HashMap::new(),
            scans: work::Worker::default(),
            downloads: work::Worker::default(),
            file: library::home().join("library.tsv"),
        }
    }
    fn notify(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), Instant::now()))
    }
    pub fn save(&mut self) {
        if let Err(e) = self.cfg.save(&self.file) {
            self.notify(format!("Could not save library • {e}"))
        }
    }
    pub fn scan(&mut self) {
        let version = self.generation.clone();
        let id = version.fetch_add(1, Ordering::Relaxed) + 1;
        let active = move || version.load(Ordering::Relaxed) == id;
        let cfg = self.cfg.clone();
        let tx = self.tx.clone();
        let hwnd = self.hwnd as usize;
        let send = move |event| {
            if tx.send(event).is_ok() && hwnd != 0 {
                unsafe {
                    PostMessageW(hwnd as HWND, WAKE, 0, 0);
                }
            }
        };
        self.excluded = Arc::default();
        let excluded = self.excluded.clone();
        self.misses.clear();
        self.report_misses();
        self.busy = true;
        self.online = false;
        let downloads = self.downloads.clone();
        let result = self.scans.submit(move || {
            let Some((mut games, missing)) = library::scan_while(&cfg, &active) else {
                return;
            };
            let source = cfg.source;
            drop(cfg);
            let mut tasks = Vec::new();
            if source != 2 {
                for (index, game) in games.iter_mut().enumerate() {
                    if !active() {
                        return;
                    }
                    if game.record.hidden {
                        continue;
                    }
                    let dir = store::cache_dir(game, source);
                    game.art = store::cached(&dir);
                    if !game.record.custom_art() && store::needs_lookup(&dir, &game.art) {
                        tasks.push((index, game.clone(), dir));
                    }
                }
            }
            if !active() {
                return;
            }
            send(Event::Scanned(id, games, missing, !tasks.is_empty()));
            if tasks.is_empty() {
                return;
            }
            let report = send.clone();
            let result = downloads.submit(move || {
                if !active() {
                    return;
                }
                use windows::Win32::System::WinRT::*;
                let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
                let client = store::Client::default();
                let mut failed = vec![];
                let mut requested = false;
                for (index, game, dir) in tasks {
                    if !active() {
                        break;
                    }
                    let allowed = || active() && !excluded.lock().unwrap().contains(&game.key);
                    if !allowed() {
                        continue;
                    }
                    if requested {
                        thread::sleep(Duration::from_millis(400));
                        if !allowed() {
                            continue;
                        }
                    }
                    requested = true;
                    let art = client.enrich(&game, source, &dir, allowed);
                    if !allowed() {
                        continue;
                    }
                    if art.hero.is_none() && art.cover.is_none() && art.icon.is_none() {
                        failed.push(game.key);
                    }
                    send(Event::Art(id, index, art));
                }
                if initialized {
                    unsafe { RoUninitialize() }
                }
                if active() {
                    send(Event::Finished(id, failed))
                }
            });
            if let Err(error) = result {
                report(Event::ArtworkError(id, error.to_string()));
            }
        });
        if let Err(error) = result {
            self.busy = false;
            self.notify(format!("Could not start folder scan • {error}"));
        }
    }
    pub fn events(&mut self) {
        let generation = self.generation.load(Ordering::Relaxed);
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Scanned(id, mut games, missing, online) if id == generation => {
                    self.busy = false;
                    self.online = online;
                    for g in &mut games {
                        g.record = self.cfg.records.get(&g.key).cloned().unwrap_or_default()
                    }
                    // Preserve the current selection, including changes made
                    // while the background scan was running.
                    let selected = self
                        .games
                        .get(self.selected)
                        .and_then(|old| games.iter().position(|g| g.key == old.key));
                    if selected.is_none() {
                        self.editor = None;
                        self.menu = None;
                        self.custom_art = false;
                        self.grid_focus = false;
                    }
                    self.games = games;
                    self.selected = selected.unwrap_or(0);
                    self.lift.clear();
                    self.tilt.clear();
                    self.cache.reset();
                    self.reorder();
                    if missing > 0 {
                        self.notify(format!("{missing} game folder(s) unavailable"))
                    }
                }
                Event::Art(id, index, art) if id == generation => {
                    // Sorting and filtering change order[], never the generation's games[].
                    if let Some(g) = self
                        .games
                        .get_mut(index)
                        .filter(|g| !g.record.custom_art() && !g.record.hidden)
                    {
                        g.art = art;
                    }
                }
                Event::ArtworkError(id, error) if id == generation => {
                    self.online = false;
                    self.notify(format!("Could not start artwork download • {error}"));
                }
                Event::Finished(id, failed) if id == generation => {
                    self.online = false;
                    self.misses = failed;
                    self.report_misses();
                }
                _ => {}
            }
        }
    }
    fn report_misses(&mut self) {
        self.misses.retain(|key| {
            !self
                .cfg
                .records
                .get(key)
                .is_some_and(|r| r.custom_art() || r.hidden)
        });
        let count = self.misses.len();
        if count > 0 {
            let noun = if count == 1 { "game" } else { "games" };
            self.notify(format!(
                "No artwork for {count} {noun}. Try a different title in game options."
            ));
        } else if self
            .message
            .as_ref()
            .is_some_and(|(s, _)| s.starts_with("No artwork for "))
        {
            self.message = None;
        }
    }
    fn exclude_lookup(&mut self, key: &str) {
        self.excluded.lock().unwrap().insert(key.to_owned());
        if self.misses.iter().any(|v| v == key)
            && self
                .message
                .as_ref()
                .is_some_and(|(s, _)| s.starts_with("No artwork for "))
        {
            self.report_misses();
        }
    }
    pub fn reorder(&mut self) {
        let search = self.query.to_lowercase();
        self.order = (0..self.games.len())
            .filter(|&i| {
                let g = &self.games[i];
                !g.record.hidden
                    && (search.is_empty() || g.display().to_lowercase().contains(&search))
            })
            .collect();
        self.order.sort_by_cached_key(|&i| {
            let g = &self.games[i];
            let rec = &g.record;
            let metric = match self.cfg.sort {
                1 => rec.last,
                2 => rec.seconds,
                3 => rec.sessions as u64,
                _ => 0,
            };
            (std::cmp::Reverse(metric), g.display().to_lowercase())
        });
        self.scroll = 0;
        if !self.order.contains(&self.selected) {
            self.selected = self.order.first().copied().unwrap_or(0);
            self.grid_focus = false
        }
        self.focus(self.selected, false);
    }
    pub fn focus(&mut self, i: usize, animate: bool) {
        self.selected = i;
        let pos = self
            .order
            .iter()
            .position(|&idx| idx == i)
            .unwrap_or_default();
        self.highlight.to(
            pos as f32,
            self.cfg.list && animate && !self.cfg.reduce_motion,
        );
        if self.cfg.list || !self.grid_focus {
            let top = pos as i32 / self.cols.max(1) as i32 * self.row;
            if top < self.scroll {
                self.scroll = top
            }
            if top + self.row > self.scroll + self.viewport {
                self.scroll = (top + self.row - self.viewport).max(0)
            }
        }
    }
    pub fn navigate(&mut self, step: i32) {
        if self.order.is_empty() || self.page != Page::Library {
            return;
        }
        let pos = self
            .order
            .iter()
            .position(|&idx| idx == self.selected)
            .unwrap_or(0);
        // Move to the closest column in each centered row, including a short last row.
        let next =
            if !self.cfg.list && !self.grid_focus && step.unsigned_abs() as usize == self.cols {
                let n = self.order.len();
                let start = pos / self.cols * self.cols;
                let Some(row) = start.checked_add_signed(step as isize).filter(|&i| i < n) else {
                    return;
                };
                let from = self.cols.min(n - start) as i32;
                let to = self.cols.min(n - row) as i32;
                row as i32 + ((pos - start) as i32 + (to - from) / 2).clamp(0, to - 1)
            } else {
                (pos as i32 + step).clamp(0, self.order.len() as i32 - 1)
            };
        self.focus(self.order[next as usize], true);
    }
    pub fn hit(&self, p: (i32, i32)) -> Action {
        self.hits
            .iter()
            .rev()
            .find(|(b, _)| b.contains(p))
            .map_or(Action::None, |v| v.1)
    }
    pub fn menu_open(&self) -> bool {
        self.menu.is_some() || self.sort_open
    }
    pub fn go_back(&mut self) {
        use Action::*;
        let action = if self.editor.is_some() {
            CancelEdit
        } else if self.custom_art {
            CloseArtwork
        } else if self.menu_open() {
            Dismiss
        } else if self.page == Page::Settings {
            Done
        } else if self.page == Page::Artwork {
            Back
        } else if self.grid_focus {
            GridBack
        } else if self.typing || !self.query.is_empty() {
            Clear
        } else {
            return;
        };
        self.act(action);
    }
    pub fn set_zoom(&mut self, zoom: i32) {
        let zoom = zoom.clamp(-40, 60);
        if self.cfg.zoom == zoom {
            return;
        }
        self.cfg.zoom = zoom;
        self.lift.clear();
        self.tilt.clear();
        self.hover = Action::None;
    }
    pub fn drag_scale(&mut self, x: i32) {
        if let Some(track) = self.slider {
            let pos = (x - track.x).clamp(0, track.w);
            self.set_zoom((pos * 100 + track.w / 2) / track.w - 40);
        }
    }
    pub fn pointer(&mut self, p: (i32, i32)) -> bool {
        self.mouse = p;
        let next = self.hit(p);
        let card = |a| match a {
            Action::Select(i) | Action::Play(i) => Some(i),
            _ => None,
        };
        if !self.cfg.list
            && !self.grid_focus
            && self.page == Page::Library
            && !self.menu_open()
            && !self.custom_art
            && self.editor.is_none()
        {
            if card(next) != card(self.hover) {
                if let Some(i) = card(self.hover) {
                    self.lift
                        .entry(i)
                        .or_default()
                        .to(0., !self.cfg.reduce_motion);
                }
                if let Some(i) = card(next) {
                    self.lift
                        .entry(i)
                        .or_default()
                        .to(1., !self.cfg.reduce_motion);
                }
            }
            if !self.cfg.reduce_motion {
                if let Some((b, i)) = self.cards.iter().find(|(_, i)| Some(*i) == card(next)) {
                    let (x, y) = self.tilt.entry(*i).or_default();
                    let (cx, cy) = b.center();
                    x.track((2. * (p.0 - cx) as f32 / b.w as f32).clamp(-1., 1.));
                    y.track((2. * (p.1 - cy) as f32 / b.h as f32).clamp(-1., 1.));
                }
            }
        }
        // The frame timer samples cursor motion. Avoid repainting on every raw mouse event.
        let changed = self.hover != next;
        self.hover = next;
        changed
    }
    pub fn animating(&self) -> bool {
        self.highlight.active()
            || self.lift.values().any(Motion::active)
            || self.tilt.values().any(|(x, y)| x.active() || y.active())
    }
    pub fn timed(&self) -> bool {
        !self.sessions.is_empty() || self.message.is_some()
    }
    pub fn status(&self, i: usize) -> Option<&'static str> {
        self.sessions.get(&self.games.get(i)?.key).map(|s| {
            if s.tick.is_some() {
                "Playing"
            } else {
                "Starting…"
            }
        })
    }
    fn launch(&mut self, i: usize) {
        let Some(g) = self.games.get(i) else { return };
        if self.sessions.contains_key(&g.key) {
            return;
        }
        let process = if let Some(path) = g.target() {
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                self.notify("Select a game executable in game options.");
                return;
            }
            match Command::new(path)
                .current_dir(path.parent().unwrap_or(&g.dir))
                .spawn()
            {
                Ok(c) => Process::Direct(c),
                Err(e) => {
                    self.notify(format!("Launch failed • {e}"));
                    return;
                }
            }
        } else if let Some(id) = g.steam {
            if !platform::running(id) && !platform::open(&format!("steam://rungameid/{id}")) {
                self.notify("Couldn't open Steam. Check the Steam installation.");
                return;
            }
            Process::Steam(id)
        } else {
            return;
        };
        let key = g.key.clone();
        let start = Instant::now();
        let direct = matches!(process, Process::Direct(_));
        self.sessions.insert(
            key.clone(),
            Session {
                process,
                requested: start,
                tick: direct.then_some(start),
                saved: start,
            },
        );
        if direct {
            self.started(&key)
        }
        self.tick();
    }
    fn started(&mut self, key: &str) {
        let rec = self.cfg.records.entry(key.to_string()).or_default();
        rec.sessions = rec.sessions.saturating_add(1);
        rec.last = now();
        if self.cfg.minimize && !self.hwnd.is_null() {
            unsafe {
                ShowWindow(self.hwnd, SW_MINIMIZE);
            }
        }
        if let Some(g) = self.games.iter_mut().find(|g| g.key == key) {
            g.record = rec.clone()
        }
        self.save()
    }
    pub fn tick(&mut self) -> bool {
        let mut redraw = false;
        if self
            .message
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs() >= 4)
        {
            self.message = None;
            redraw = true
        }
        let mut save = false;
        let mut starts = Vec::new();
        let mut ended = Vec::new();
        let mut timeout = false;
        for (key, s) in &mut self.sessions {
            let active = s.active();
            match s.tick {
                None if active => {
                    s.tick = Some(Instant::now());
                    starts.push(key.clone());
                    redraw = true
                }
                None if s.requested.elapsed().as_secs() >= 120 => {
                    timeout = true;
                    ended.push(key.clone())
                }
                None => {}
                Some(t) => {
                    let seconds = match &s.process {
                        Process::Direct(child) if !active => platform::lifetime(child)
                            .map(|v| v.saturating_sub(t.duration_since(s.requested).as_secs()))
                            .unwrap_or_else(|| t.elapsed().as_secs()),
                        _ => t.elapsed().as_secs(),
                    };
                    if seconds != 0 {
                        let rec = self.cfg.records.entry(key.clone()).or_default();
                        rec.seconds = rec.seconds.saturating_add(seconds);
                        s.tick = Some(t + Duration::from_secs(seconds));
                        if let Some(g) = self.games.iter_mut().find(|g| g.key == *key) {
                            g.record.seconds = rec.seconds
                        }
                        redraw |= seconds >= 60 || rec.seconds % 60 < seconds || rec.seconds < 60;
                    }
                    if !active {
                        ended.push(key.clone());
                    }
                    if s.saved.elapsed().as_secs() >= 30 {
                        s.saved = Instant::now();
                        save = true
                    }
                }
            }
        }
        for k in starts {
            self.started(&k)
        }
        if !ended.is_empty() {
            for k in ended {
                self.sessions.remove(&k);
            }
            if self.sessions.is_empty()
                && self.cfg.restore
                && !self.hwnd.is_null()
                && unsafe { IsIconic(self.hwnd) != 0 }
            {
                unsafe {
                    ShowWindow(self.hwnd, SW_RESTORE);
                }
            }
            if self.cfg.sort != 0 {
                self.reorder()
            }
            redraw = true;
            save = true;
        }
        if save {
            self.save()
        }
        if timeout {
            self.notify("Steam did not report a running game. Check Steam or choose an EXE.")
        }
        redraw
    }
    pub fn can_close(&mut self) -> bool {
        if !self.sessions.is_empty() {
            let answer = unsafe {
                MessageBoxW(self.hwnd,wide("Closing Orbit stops playtime tracking. Your games will keep running. Close anyway?").as_ptr(),wide("Game in progress").as_ptr(),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)
            };
            if answer != IDYES {
                return false;
            }
            self.tick();
            self.save();
        }
        true
    }
    fn edit(&mut self, i: usize, act: Action) {
        let Some(g) = self.games.get_mut(i) else {
            return;
        };
        match act {
            Action::ClearImage(slot) => {
                g.record.set_image(slot, PathBuf::new());
                self.cache.reset()
            }
            Action::Exe => {
                if let Some(path) = platform::pick(self.hwnd, Pick::Exe) {
                    g.record.exe = path
                }
            }
            Action::Reset => {
                let answer = unsafe {
                    MessageBoxW(self.hwnd,
                        wide("Reset the display name, launch target, artwork match and custom images? Your play history will stay the same.").as_ptr(),
                        wide("Reset game overrides").as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2)
                };
                if answer != IDYES {
                    return;
                }
                g.record.alias.clear();
                g.record.exe.clear();
                g.record.artwork_title.clear();
                g.record.cover.clear();
                g.record.icon.clear();
                g.record.banner.clear();
                self.cache.reset();
            }
            _ => return,
        }
        self.cfg.records.insert(g.key.clone(), g.record.clone());
        self.save();
        if act == Action::Reset
            || (matches!(act, Action::ClearImage(_))
                && self.cfg.source != 2
                && !self.games[i].record.custom_art())
        {
            self.scan()
        }
    }
    pub fn import_image(&mut self, slot: Slot, path: &std::path::Path) {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let Some(g) = self.games.get_mut(self.selected) else {
            return;
        };
        self.cache.reset();
        if self.cache.get(Some(path), 96).is_none() {
            self.notify("Could not open image. Try a PNG or JPEG under 36 megapixels.");
            return;
        }
        let mut key = DefaultHasher::new();
        (&g.key, slot).hash(&mut key);
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "jpg" | "jpeg" | "jfif" | "png" | "bmp" | "gif" | "tif" | "tiff" | "ico"
        ) {
            self.notify("Choose a PNG, JPEG, BMP, GIF, TIFF or ICO image.");
            return;
        }
        let folder = self.file.parent().unwrap().join("custom");
        let dest = folder.join(format!("{:016x}.{ext}", key.finish()));
        if path != dest {
            let tmp = dest.with_extension("part");
            let result = std::fs::create_dir_all(folder)
                .and_then(|_| std::fs::copy(path, &tmp))
                .and_then(|_| std::fs::rename(&tmp, &dest));
            if let Err(e) = result {
                self.notify(format!("Could not save artwork • {e}"));
                return;
            }
        }
        g.record.set_image(slot, dest);
        let key = g.key.clone();
        self.cfg.records.insert(key.clone(), g.record.clone());
        self.exclude_lookup(&key);
        self.cache.reset();
        self.save();
    }
    pub fn context(&mut self, p: (i32, i32)) {
        if self.page != Page::Library || self.editor.is_some() || self.custom_art {
            return;
        }
        self.sort_open = false;
        let hit = self
            .targets
            .iter()
            .rev()
            .find(|(b, _)| b.contains(p))
            .map(|(_, i)| *i);
        self.menu = None;
        if let Some(i) = hit.filter(|&i| self.order.contains(&i)) {
            self.selected = i;
            if self.cfg.list {
                self.focus(i, true)
            }
            self.open_menu(p);
        }
    }
    fn open_menu(&mut self, p: (i32, i32)) {
        if self.order.is_empty() {
            return;
        }
        self.typing = false;
        self.hover = Action::None;
        self.lift.clear();
        self.tilt.clear();
        self.menu = Some(p);
    }
    pub fn menu_key(&mut self, step: i32) {
        let choices: Vec<_> = self
            .hits
            .iter()
            .map(|x| x.1)
            .filter(|a| !matches!(a, Action::Dismiss | Action::None))
            .collect();
        if choices.is_empty() {
            return;
        }
        let n = choices.len() as i32;
        let index = choices
            .iter()
            .position(|a| *a == self.hover)
            .map_or(if step > 0 { 0 } else { n - 1 }, |i| {
                (i as i32 + step).rem_euclid(n)
            });
        self.hover = choices[index as usize];
    }
    fn apply_edit(&mut self) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        let Some(g) = self.games.get_mut(self.selected) else {
            return;
        };
        if let Err(e) = editor.apply(g) {
            editor.error = Some(e);
            return;
        }
        let field = editor.field;
        self.cfg.records.insert(g.key.clone(), g.record.clone());
        self.editor = None;
        self.save();
        if field == Field::Artwork {
            self.scan()
        } else {
            self.reorder()
        }
    }
    pub fn hidden(&self) -> Vec<usize> {
        let mut games: Vec<_> = self
            .games
            .iter()
            .enumerate()
            .filter(|(_, g)| g.record.hidden)
            .map(|(i, _)| i)
            .collect();
        games.sort_by_cached_key(|&i| self.games[i].display().to_lowercase());
        games
    }
    fn toggle(&mut self, pref: Pref) {
        let c = &mut self.cfg;
        let flag = match pref {
            Pref::Motion => &mut c.reduce_motion,
            Pref::Time => &mut c.hide_time,
            Pref::Minimize => &mut c.minimize,
            Pref::Restore => &mut c.restore,
            Pref::Maximize => &mut c.maximize,
            Pref::Plain => &mut c.plain_covers,
        };
        *flag = !*flag;
        self.save();
    }
    pub fn act(&mut self, a: Action) {
        use Action::*;
        self.typing = a == Search;
        self.sort_open = false;
        self.menu = Option::None;
        match a {
            Options => {
                let p = self
                    .hits
                    .iter()
                    .find(|(_, a)| *a == Options)
                    .map(|(b, _)| (b.x + b.w + 10, b.y))
                    .or_else(|| {
                        self.targets
                            .iter()
                            .find(|(_, i)| *i == self.selected)
                            .map(|(b, _)| b.center())
                    })
                    .unwrap_or((36, 110));
                self.open_menu(p);
            }
            Begin(field) if self.selected < self.games.len() => {
                if matches!(field, Field::Playtime | Field::Sessions)
                    && self.status(self.selected).is_some()
                {
                    self.notify("Close the game before editing its play history.");
                } else {
                    self.editor = Some(Editor::new(field, &self.games[self.selected]))
                }
            }
            CancelEdit => self.editor = Option::None,
            SaveEdit => self.apply_edit(),
            Toggle(pref) => self.toggle(pref),
            Zoom(n) => {
                self.set_zoom(n);
                self.save()
            }
            SetSort(n) => {
                self.cfg.sort = n.min(3);
                self.reorder();
                self.save()
            }
            Section(tab) => {
                self.page = Page::Settings;
                self.tab = tab;
                self.folders_offset = 0;
            }
            OpenRoot(i) => {
                if let Some(p) = self.cfg.folders.get(i) {
                    platform::open(&p.to_string_lossy());
                }
            }
            Hide(i) if i < self.games.len() => {
                let g = &mut self.games[i];
                let hidden = !g.record.hidden;
                g.record.hidden = hidden;
                let key = g.key.clone();
                self.cfg.records.insert(key.clone(), g.record.clone());
                if hidden {
                    self.exclude_lookup(&key);
                }
                self.save();
                self.reorder();
                if hidden {
                    self.notify("Game hidden. Restore it in Settings › Hidden games.")
                } else {
                    self.folders_offset = self
                        .folders_offset
                        .min(self.hidden().len().saturating_sub(self.page_rows));
                    if self.cfg.source != 2 {
                        self.scan()
                    }
                }
            }
            PickFolder | Add => {
                if let Some(p) = platform::pick(self.hwnd, Pick::Folder) {
                    if a == PickFolder {
                        self.cfg.folders = vec![p];
                    } else if !self.cfg.folders.iter().any(|v| {
                        v.to_string_lossy()
                            .eq_ignore_ascii_case(&p.to_string_lossy())
                    }) {
                        self.cfg.folders.push(p);
                        self.folders_offset = self.cfg.folders.len().saturating_sub(self.page_rows);
                        self.save();
                        self.scan();
                    } else {
                        self.notify("This folder is already in your library.")
                    }
                }
            }
            Next if !self.cfg.folders.is_empty() => self.page = Page::Artwork,
            Back if !self.cfg.review_art => self.page = Page::Folder,
            Finish => {
                self.cfg.review_art = false;
                self.page = Page::Library;
                self.save();
                self.scan();
            }
            Source(n) => {
                self.cfg.source = n;
                if self.page == Page::Settings {
                    self.save();
                    self.scan()
                }
            }
            Settings => {
                self.page = Page::Settings;
                self.tab = Tab::Appearance;
                self.folders_offset = 0;
            }
            Done => self.page = Page::Library,
            Theme(n) => {
                self.cfg.theme = n;
                self.save()
            }
            Remove(i) if self.cfg.folders.len() > 1 && i < self.cfg.folders.len() => {
                self.cfg.folders.remove(i);
                self.folders_offset = self
                    .folders_offset
                    .min(self.cfg.folders.len().saturating_sub(self.page_rows));
                self.save();
                self.scan()
            }
            Prev => self.folders_offset = self.folders_offset.saturating_sub(1),
            More => {
                let count = if self.tab == Tab::Hidden {
                    self.hidden().len()
                } else {
                    self.cfg.folders.len()
                };
                self.folders_offset =
                    (self.folders_offset + 1).min(count.saturating_sub(self.page_rows));
            }
            List(v) => {
                self.cfg.list = v;
                self.grid_focus = false;
                self.lift.clear();
                self.scroll = 0;
                if v {
                    self.cols = 1;
                    self.row = 56;
                    self.focus(self.selected, false)
                }
                self.save()
            }
            GridBack => {
                self.grid_focus = false;
                self.lift.clear()
            }
            Clear => {
                self.query.clear();
                self.reorder()
            }
            Sort => self.sort_open = true,
            Scan if !self.busy => self.scan(),
            Select(i) if i < self.games.len() => {
                self.grid_focus = !self.cfg.list;
                self.focus(i, true)
            }
            Play(i) => self.launch(i),
            Artwork => self.custom_art = true,
            CloseArtwork => self.custom_art = false,
            ChooseImage(slot) => {
                if let Some(p) = platform::pick(self.hwnd, Pick::Image(slot)) {
                    self.import_image(slot, &p)
                }
            }
            ClearImage(_) | Exe | Reset => self.edit(self.selected, a),
            Explore => {
                if let Some(g) = self.games.get(self.selected) {
                    let dir = g.target().and_then(|p| p.parent()).unwrap_or(&g.dir);
                    platform::open(&dir.to_string_lossy());
                }
            }
            _ => {}
        }
        self.hover = None;
        self.lift.clear();
        self.tilt.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;
    #[test]
    fn rescan_keeps_live_selection_and_ignores_stale_downloads() {
        let mut app = App::new(null_mut(), Config::default());
        app.page = Page::Library;
        let game = |name: &str| Game {
            name: name.into(),
            key: name.into(),
            ..Default::default()
        };
        app.games = vec![game("A"), game("B")];
        app.reorder();
        app.generation.store(1, Ordering::Relaxed);
        app.focus(1, false);
        app.grid_focus = true;
        app.tx
            .send(Event::Scanned(
                1,
                vec![game("B"), game("C"), game("A")],
                0,
                true,
            ))
            .unwrap();
        for (generation, name) in [(1, "current.png"), (0, "late.png")] {
            app.tx
                .send(Event::Art(
                    generation,
                    0,
                    Art {
                        hero: Some(name.into()),
                        ..Default::default()
                    },
                ))
                .unwrap();
        }
        app.events();
        assert_eq!(app.games[app.selected].key, "B");
        assert!(app.grid_focus);
        assert_eq!(app.games[0].art.hero, Some("current.png".into()));
        assert_eq!(app.order, [2, 0, 1]);
        app.tx
            .send(Event::Scanned(1, vec![game("A")], 0, false))
            .unwrap();
        app.events();
        assert!(!app.grid_focus);
    }

    #[test]
    fn preserves_edits_preferences_and_history() {
        let file = std::env::temp_dir().join(format!("orbit-edit-{}.tsv", std::process::id()));
        std::fs::write(
            &file,
            "prefs\t0\toffline\t0\t0\ngame\tdemo\t67\t42\t3\t1\tcover.png\tgame.exe\tMatch\n",
        )
        .unwrap();
        let mut app = App::new(null_mut(), Config::load(&file).unwrap());
        app.page = Page::Library;
        app.file = file.clone();
        app.games.push(Game {
            key: "demo".into(),
            name: "Demo".into(),
            record: app.cfg.records["demo"].clone(),
            ..Default::default()
        });
        app.reorder();
        app.act(Action::Begin(Field::Name));
        app.editor.as_mut().unwrap().value = "  Game № 1  ".into();
        app.act(Action::SaveEdit);
        app.act(Action::Begin(Field::Playtime));
        app.editor.as_mut().unwrap().value = "1:65".into();
        app.act(Action::SaveEdit);
        assert!(app.editor.as_ref().unwrap().error.is_some());
        assert_eq!(app.games[0].record.seconds, 67);
        app.editor.as_mut().unwrap().value = "12:30".into();
        app.act(Action::SaveEdit);
        assert_eq!(app.games[0].record.sessions, 3);
        app.act(Action::Begin(Field::Sessions));
        app.editor.as_mut().unwrap().value = "5".into();
        app.act(Action::SaveEdit);
        let g = &app.games[0];
        assert_eq!(g.display(), "Game № 1");
        assert_eq!(g.record.artwork_title, "Match");
        assert_eq!(g.name, "Demo");
        assert_eq!(g.record.seconds, 45000);
        assert_eq!(g.record.sessions, 5);
        assert_eq!(g.record.last, 42);
        assert_eq!(g.target().unwrap(), std::path::Path::new("game.exe"));
        assert_eq!(g.cover().unwrap(), std::path::Path::new("cover.png"));
        app.query = "№ 1".into();
        app.act(Action::Hide(0));
        assert!(app.order.is_empty());
        assert_eq!(app.hidden(), vec![0]);
        app.act(Action::Settings);
        for option in [
            Pref::Motion,
            Pref::Time,
            Pref::Plain,
            Pref::Maximize,
            Pref::Minimize,
            Pref::Restore,
        ] {
            app.act(Action::Toggle(option));
        }
        app.act(Action::SetSort(3));
        app.act(Action::Zoom(22));
        assert_eq!(Config::load(&file).unwrap(), app.cfg);
        app.act(Action::Hide(0));
        assert_eq!(app.order, vec![0]);
        assert_eq!(
            Config::load(&file).unwrap().records["demo"],
            app.games[0].record
        );
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn imports_replaces_and_resets_independent_artwork() {
        use crate::draw::{Canvas, Engine};
        use std::fs;
        let _engine = Engine::start();
        let dir = std::env::temp_dir().join(format!("orbit-art-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let mut app = App::new(null_mut(), Config::default());
        app.file = dir.join("library.tsv");
        app.cfg.source = 2;
        let mut game = Game {
            key: "test".into(),
            ..Default::default()
        };
        game.art.hero = Some("auto.jpg".into());
        app.games.push(game);
        let canvas = Canvas::new(80, 80, 1.);
        canvas.clear(0xff0099ff);
        let png = dir.join("capsule.PNG");
        let jpg = dir.join("banner.jpeg");
        let ico = dir.join("icon.ico");
        canvas.png(png.to_str().unwrap());
        canvas.save_fixture(
            jpg.to_str().unwrap(),
            0x557cf401_1a04_11d3_9a73_0000f81ef32e,
        );
        fs::write(&ico, include_bytes!(concat!(env!("OUT_DIR"), "/orbit.ico"))).unwrap();
        for (slot, path) in [
            (Slot::Capsule, &png),
            (Slot::Banner, &jpg),
            (Slot::Icon, &ico),
        ] {
            app.import_image(slot, path);
            let dest = app.games[0].image(slot).unwrap().to_owned();
            assert!(
                dest.starts_with(dir.join("custom")),
                "Failed to import {slot:?}"
            );
            assert_eq!(fs::read(&dest).unwrap(), fs::read(path).unwrap());
            fs::remove_file(path).unwrap();
            assert!(app.cache.get(Some(&dest), 96).is_some());
        }
        let saved = Config::load(&app.file).unwrap().records["test"].clone();
        assert_eq!(saved, app.games[0].record);
        let old = fs::read(&saved.cover).unwrap();
        fs::write(&png, b"not an image").unwrap();
        app.import_image(Slot::Capsule, &png);
        assert!(app.message.is_some());
        assert_eq!(old, fs::read(&saved.cover).unwrap());
        canvas.clear(0xff998800);
        canvas.png(png.to_str().unwrap());
        app.import_image(Slot::Capsule, &png);
        assert_ne!(old, fs::read(&saved.cover).unwrap());
        app.act(Action::ClearImage(Slot::Banner));
        let edited = Config::load(&app.file).unwrap();
        let rec = &edited.records["test"];
        assert!(rec.banner.as_os_str().is_empty());
        assert_eq!(
            app.games[0].image(Slot::Banner).unwrap(),
            std::path::Path::new("auto.jpg")
        );
        assert_eq!(rec.cover, saved.cover);
        assert_eq!(rec.icon, saved.icon);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn custom_images_block_queued_work_and_late_warnings() {
        for slot in [Slot::Icon, Slot::Capsule, Slot::Banner] {
            let mut app = App::new(null_mut(), Config::default());
            let mut g = Game {
                key: "only".into(),
                name: "Fixture".into(),
                ..Default::default()
            };
            g.record.set_image(slot, "image.png".into());
            app.tx
                .send(Event::Finished(0, vec!["only".into()]))
                .unwrap();
            app.events();
            assert!(app.message.is_some());
            app.cfg.records.insert(g.key.clone(), g.record.clone());
            app.exclude_lookup(&g.key);
            assert!(app.excluded.lock().unwrap().contains("only"));
            assert!(app.message.is_none());
            let dir = std::env::temp_dir().join("orbit-unused-test-cache");
            let art = store::Client::default()
                .enrich(&g, 0, &dir, || panic!("artwork worker should not start"));
            assert!(art.hero.is_none());
            app.games.push(g);
            app.tx
                .send(Event::Art(
                    0,
                    0,
                    Art {
                        icon: Some("late.png".into()),
                        ..Default::default()
                    },
                ))
                .unwrap();
            app.tx
                .send(Event::Finished(0, vec!["only".into()]))
                .unwrap();
            app.events();
            assert!(app.message.is_none());
            assert!(app.games[0].art.icon.is_none());
            app.tx
                .send(Event::Finished(0, vec!["only".into(), "other".into()]))
                .unwrap();
            app.events();
            assert_eq!(app.misses, vec!["other"]);
        }
    }

    #[test]
    fn back_preserves_search_and_reduced_motion_skips_tilt() {
        let mut app = App::new(null_mut(), Config::default());
        app.page = Page::Library;
        app.games.push(Game {
            name: "Example".into(),
            ..Default::default()
        });
        app.query = "exa".into();
        app.reorder();
        app.act(Action::Select(0));
        app.act(Action::Artwork);
        app.go_back();
        assert!(app.grid_focus && !app.custom_art);
        app.go_back();
        assert!(!app.grid_focus);
        assert_eq!(app.query, "exa");
        app.act(Action::Sort);
        app.go_back();
        assert!(!app.sort_open);
        app.go_back();
        assert!(app.query.is_empty());
        app.cfg.reduce_motion = true;
        let b = crate::draw::r(25, 100, 160, 240);
        app.cards.push((b, 0));
        app.hits.push((b, Action::Select(0)));
        app.pointer((35, 140));
        assert!(!app.animating() && app.tilt.is_empty());
        app.cfg.reduce_motion = false;
        app.pointer((40, 140));
        assert!(app.animating() && app.tilt[&0].0.end < 0.);
        app.pointer((174, 140));
        assert!(app.tilt[&0].0.end > 0.);
    }

    #[test]
    fn records_process_time_and_search() {
        let mut app = App::new(null_mut(), Config::default());
        let tmp = std::env::temp_dir().join(format!("orbit-session-{}.tsv", std::process::id()));
        app.file = tmp.clone();
        app.games = vec![
            Game {
                key: "demo".into(),
                name: "Demo Adventure".into(),
                ..Default::default()
            },
            Game {
                name: "Second".into(),
                key: "second".into(),
                ..Default::default()
            },
        ];
        app.page = Page::Library;
        app.query = "advent".into();
        app.reorder();
        assert_eq!(app.order, vec![0]);
        app.games[0].record.seconds = 67;
        app.cfg
            .records
            .insert("demo".into(), app.games[0].record.clone());
        app.act(Action::Clear);
        assert_eq!(app.order, vec![0, 1]);
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(child.wait().unwrap().success());
        let lifetime = platform::lifetime(&child).expect("Windows process timestamps");
        // Simulate a UI that only notices the exit after a long delay.
        let start = Instant::now() - Duration::from_secs(lifetime + 67);
        app.sessions.insert(
            "demo".into(),
            Session {
                process: Process::Direct(child),
                requested: start,
                tick: Some(start),
                saved: start,
            },
        );
        app.started("demo");
        app.act(Action::Begin(Field::Playtime));
        assert!(app.editor.is_none());
        app.act(Action::Begin(Field::Sessions));
        assert!(app.editor.is_none());
        app.tick();
        assert!(app.sessions.is_empty());
        let cfg = Config::load(&tmp).unwrap();
        let history = &cfg.records["demo"];
        assert_eq!(history.seconds, 67 + lifetime);
        assert!(history.last > 0);
        assert_eq!(history.sessions, 1);
        std::fs::remove_file(tmp).unwrap();
    }
}
