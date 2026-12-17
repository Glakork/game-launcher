use crate::{
    draw::{Cache, R},
    library::{self, now, Art, Config, Game},
    platform::{self, Pick},
    store, wide,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    process::{Child, Command},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub const WAKE: u32 = WM_APP + 1;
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
    Starred,
    Search,
    Clear,
    Sort,
    Scan,
    Select(usize),
    Play(usize),
    Star(usize),
    Options,
    MatchTitle,
    ApplyTitle,
    CancelTitle,
    Cover,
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
    Art(usize, String, Art),
    Finished(usize, usize),
}

#[derive(Default)]
pub struct Motion {
    start: f32,
    end: f32,
    at: Option<Instant>,
}
impl Motion {
    pub fn value(&self) -> f32 {
        let t = self
            .at
            .map_or(1., |at| (at.elapsed().as_secs_f32() / 0.225).min(1.));
        self.end + (self.start - self.end) * (1. - t).powi(3)
    }
    pub fn to(&mut self, end: f32, animate: bool) {
        self.start = self.value();
        self.end = end;
        self.at = animate.then(Instant::now);
    }
    fn active(&self) -> bool {
        self.at.is_some_and(|t| t.elapsed().as_millis() < 225)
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
    pub starred: bool,
    pub options: bool,
    pub query: String,
    pub typing: bool,
    pub edit_title: Option<String>,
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
    keep: Option<String>,
    file: PathBuf,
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
            starred: false,
            options: false,
            query: String::new(),
            typing: false,
            edit_title: None,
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
            keep: None,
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
        let cfg = self.cfg.clone();
        let tx = self.tx.clone();
        let version = self.generation.clone();
        let id = version.fetch_add(1, Ordering::Relaxed) + 1;
        let hwnd = self.hwnd as usize;
        self.keep = self.games.get(self.selected).map(|g| g.key.clone());
        self.busy = true;
        self.online = false;
        thread::spawn(move || {
            let send = |event| {
                if tx.send(event).is_ok() {
                    unsafe {
                        PostMessageW(hwnd as HWND, WAKE, 0, 0);
                    }
                }
            };
            let (mut games, missing) = library::scan(&cfg);
            let active = || version.load(Ordering::Relaxed) == id;
            let mut tasks = Vec::new();
            if cfg.source != 2 {
                for game in &mut games {
                    if !active() {
                        return;
                    }
                    let dir = store::cache_dir(game, cfg.source);
                    game.art = store::cached(&dir);
                    if store::needs_lookup(&dir, &game.art) {
                        tasks.push((game.clone(), dir))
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
            unsafe {
                let _ = windows::Win32::System::WinRT::RoInitialize(
                    windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                );
            }
            let mut failed = 0;
            for (game, dir) in tasks {
                if !active() {
                    break;
                }
                let art = store::enrich(&game, cfg.source, &dir, active);
                if art.hero.is_none() && art.cover.is_none() {
                    failed += 1;
                }
                send(Event::Art(id, game.key, art));
                thread::sleep(Duration::from_millis(400));
            }
            send(Event::Finished(id, failed));
            unsafe { windows::Win32::System::WinRT::RoUninitialize() }
        });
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
                    self.games = games;
                    self.selected = self
                        .games
                        .iter()
                        .position(|g| Some(&g.key) == self.keep.as_ref())
                        .unwrap_or(0);
                    self.lift.clear();
                    self.cache.reset();
                    self.reorder();
                    if missing > 0 {
                        self.notify(format!("{missing} game folder(s) unavailable"))
                    }
                }
                Event::Art(id, key, art) if id == generation => {
                    if let Some(g) = self.games.iter_mut().find(|g| g.key == key) {
                        g.art = art;
                    }
                }
                Event::Finished(id, count) if id == generation => {
                    self.online = false;
                    if count > 0 {
                        self.notify(format!(
                            "No artwork for {count} game(s). Try a different title in game options."
                        ))
                    }
                }
                _ => {}
            }
        }
    }
    pub fn reorder(&mut self) {
        let search = self.query.to_lowercase();
        self.order = (0..self.games.len())
            .filter(|&i| {
                let g = &self.games[i];
                (!self.starred || g.record.star) && g.name.to_lowercase().contains(&search)
            })
            .collect();
        if self.cfg.sort != 0 {
            self.order.sort_by_key(|&i| {
                let rec = &self.games[i].record;
                std::cmp::Reverse(if self.cfg.sort == 1 {
                    rec.last
                } else {
                    rec.seconds
                })
            });
        }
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
        self.highlight.to(pos as f32, animate);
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
        let next = (pos as i32 + step).clamp(0, self.order.len() as i32 - 1);
        self.focus(self.order[next as usize], true);
    }
    pub fn hit(&self, p: (i32, i32)) -> Action {
        self.hits
            .iter()
            .rev()
            .find(|(b, _)| b.contains(p))
            .map_or(Action::None, |v| v.1)
    }
    pub fn pointer(&mut self, p: (i32, i32)) -> bool {
        self.mouse = p;
        let next = self.hit(p);
        if self.hover == next {
            return false;
        }
        let card = |a| match a {
            Action::Select(i) | Action::Play(i) | Action::Star(i) => Some(i),
            _ => None,
        };
        if !self.cfg.list
            && !self.grid_focus
            && self.page == Page::Library
            && card(next) != card(self.hover)
        {
            if let Some(i) = card(self.hover) {
                self.lift.entry(i).or_default().to(0., true)
            }
            if let Some(i) = card(next) {
                self.lift.entry(i).or_default().to(1., true)
            }
        }
        self.hover = next;
        true
    }
    pub fn animating(&self) -> bool {
        self.highlight.active() || self.lift.values().any(Motion::active)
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
            Action::Star(_) => g.record.star = !g.record.star,
            Action::Cover => {
                if let Some(path) = platform::pick(self.hwnd, Pick::Cover) {
                    g.record.cover = path;
                    self.cache.reset()
                }
            }
            Action::Exe => {
                if let Some(path) = platform::pick(self.hwnd, Pick::Exe) {
                    g.record.exe = path
                }
            }
            Action::Reset => {
                g.record.exe.clear();
                g.record.artwork_title.clear();
                g.record.cover.clear();
            }
            _ => return,
        }
        self.cfg.records.insert(g.key.clone(), g.record.clone());
        self.save();
        if act == Action::Reset {
            self.scan()
        }
        if self.starred && matches!(act, Action::Star(_)) {
            self.reorder()
        }
    }
    pub fn act(&mut self, a: Action) {
        use Action::*;
        self.typing = a == Search;
        self.options = a == Options && !self.options;
        match a {
            PickFolder | Add => {
                if let Some(p) = platform::pick(self.hwnd, Pick::Folder) {
                    if a == PickFolder {
                        self.cfg.folders = vec![p];
                    } else if !self.cfg.folders.iter().any(|v| {
                        v.to_string_lossy()
                            .eq_ignore_ascii_case(&p.to_string_lossy())
                    }) {
                        self.cfg.folders.push(p);
                        self.folders_offset = self.cfg.folders.len().saturating_sub(3);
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
            Settings => self.page = Page::Settings,
            Done => self.page = Page::Library,
            Theme(n) => {
                self.cfg.theme = n;
                self.save()
            }
            Remove(i) if self.cfg.folders.len() > 1 && i < self.cfg.folders.len() => {
                self.cfg.folders.remove(i);
                self.folders_offset = self
                    .folders_offset
                    .min(self.cfg.folders.len().saturating_sub(3));
                self.save();
                self.scan()
            }
            Prev => self.folders_offset = self.folders_offset.saturating_sub(1),
            More => {
                self.folders_offset =
                    (self.folders_offset + 1).min(self.cfg.folders.len().saturating_sub(3))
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
            Starred => {
                self.starred = !self.starred;
                self.reorder()
            }
            Clear => {
                self.query.clear();
                self.reorder()
            }
            Sort => {
                self.cfg.sort = (self.cfg.sort + 1) % 3;
                self.reorder();
                self.save()
            }
            Scan if !self.busy => self.scan(),
            Select(i) if i < self.games.len() => {
                self.grid_focus = !self.cfg.list;
                self.focus(i, true)
            }
            Play(i) => self.launch(i),
            Star(i) => self.edit(i, a),
            MatchTitle if self.cfg.source != 2 => {
                if let Some(g) = self.games.get(self.selected) {
                    self.edit_title = Some(g.record.artwork_title.clone())
                }
            }
            CancelTitle => self.edit_title = Option::None,
            ApplyTitle => {
                if let (Some(g), Some(value)) =
                    (self.games.get_mut(self.selected), self.edit_title.take())
                {
                    g.record.artwork_title = value.trim().to_string();
                    g.record.cover.clear();
                    self.cfg.records.insert(g.key.clone(), g.record.clone());
                    self.save();
                    self.scan();
                }
            }
            Cover | Exe | Reset => self.edit(self.selected, a),
            Explore => {
                if let Some(g) = self.games.get(self.selected) {
                    platform::open(&g.dir.to_string_lossy());
                }
            }
            _ => {}
        }
        self.hover = None;
        self.lift.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;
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
        app.act(Action::Star(0));
        app.act(Action::Clear);
        app.act(Action::Starred);
        assert_eq!(app.order, vec![0]);
        let mut child = Command::new("where.exe")
            .arg("where.exe")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        child.wait().unwrap();
        let start = Instant::now() - Duration::from_secs(67);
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
        app.tick();
        assert!(app.sessions.is_empty());
        let cfg = Config::load(&tmp).unwrap();
        let history = &cfg.records["demo"];
        assert!(history.seconds >= 67 && history.seconds < 72 && history.star && history.last > 0);
        assert_eq!(history.sessions, 1);
        std::fs::remove_file(tmp).unwrap();
    }
}
