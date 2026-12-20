use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("OrbitLauncher")
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Record {
    pub seconds: u64,
    pub last: u64,
    pub sessions: u32,
    pub cover: PathBuf,
    pub banner: PathBuf,
    pub icon: PathBuf,
    pub exe: PathBuf,
    pub artwork_title: String,
    pub alias: String,
    pub hidden: bool,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Config {
    pub folders: Vec<PathBuf>,
    pub theme: usize,
    pub source: usize,
    pub review_art: bool,
    pub list: bool,
    pub sort: usize,
    // Offset from 100% so the default stays at the original resolution.
    pub zoom: i32,
    pub reduce_motion: bool,
    pub hide_time: bool,
    pub minimize: bool,
    pub restore: bool,
    pub maximize: bool,
    pub plain_covers: bool,
    pub records: BTreeMap<String, Record>,
}

impl Config {
    pub fn load(path: &Path) -> io::Result<Self> {
        let data = fs::read_to_string(path)?;
        let mut cfg = Self::default();
        for line in data.lines() {
            let v: Vec<_> = line.split('\t').collect();
            match v.as_slice() {
                ["prefs", t, s, l, o] => {
                    cfg.theme = t.parse::<usize>().unwrap_or(0).min(8);
                    // Older releases used numbers for local files, Steam cache and Steam Store.
                    // Ask once before sending an existing library to any new provider.
                    cfg.source = match *s {
                        "automatic" => 0,
                        "lutris" => 1,
                        "offline" => 2,
                        _ => {
                            cfg.review_art = true;
                            0
                        }
                    };
                    cfg.list = *l == "1";
                    cfg.sort = o.parse::<usize>().unwrap_or(0).min(3);
                }
                ["view", size, flags @ ..] => {
                    let prior = match *size {
                        "1" => -24,
                        "2" => 32,
                        _ => 0,
                    };
                    cfg.zoom = flags
                        .iter()
                        .find_map(|s| s.strip_prefix("zoom=")?.parse::<i32>().ok())
                        .unwrap_or(prior)
                        .clamp(-40, 60);
                    cfg.reduce_motion = flags.contains(&"motion");
                    cfg.hide_time = flags.contains(&"time");
                    cfg.minimize = flags.contains(&"minimize");
                    cfg.restore = flags.contains(&"restore");
                    cfg.maximize = flags.contains(&"maximize");
                    cfg.plain_covers = flags.contains(&"plain");
                }
                ["root", p] if !p.is_empty() => cfg.folders.push(p.into()),
                ["game", key, secs, last, count, _, cover, exe, extra @ ..] => {
                    cfg.records.insert(
                        key.to_string(),
                        Record {
                            seconds: secs.parse().unwrap_or(0),
                            last: last.parse().unwrap_or(0),
                            sessions: count.parse().unwrap_or(0),
                            cover: cover.into(),
                            exe: exe.into(),
                            artwork_title: extra.first().copied().unwrap_or_default().to_string(),
                            alias: extra.get(1).copied().unwrap_or_default().to_string(),
                            hidden: extra.get(2) == Some(&"1"),
                            banner: extra.get(3).copied().unwrap_or_default().into(),
                            icon: extra.get(4).copied().unwrap_or_default().into(),
                        },
                    );
                }
                _ => {}
            }
        }
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        // Win32 filenames cannot contain tabs or newlines. Write beside the old
        // file so a crash cannot leave a half-written play history.
        use std::io::Write;
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("tmp");
        // Batch the many small writes produced by formatting each TSV row.
        let mut f = io::BufWriter::with_capacity(64 * 1024, fs::File::create(&tmp)?);
        writeln!(
            f,
            "prefs\t{}\t{}\t{}\t{}",
            self.theme,
            ["automatic", "lutris", "offline"][self.source],
            self.list as u8,
            self.sort
        )?;
        write!(f, "view\t0\tzoom={}", self.zoom)?;
        for (enabled, name) in [
            (self.reduce_motion, "motion"),
            (self.hide_time, "time"),
            (self.minimize, "minimize"),
            (self.restore, "restore"),
            (self.maximize, "maximize"),
            (self.plain_covers, "plain"),
        ] {
            if enabled {
                write!(f, "\t{name}")?;
            }
        }
        writeln!(f)?;
        for p in &self.folders {
            writeln!(f, "root\t{}", p.display())?;
        }
        for (k, r) in &self.records {
            writeln!(
                f,
                "game\t{k}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                r.seconds,
                r.last,
                r.sessions,
                0, // Reserved to keep older game rows readable.
                r.cover.display(),
                r.exe.display(),
                r.artwork_title,
                r.alias,
                r.hidden as u8,
                r.banner.display(),
                r.icon.display()
            )?;
        }
        f.flush()?;
        f.get_ref().sync_all()?;
        drop(f);
        fs::rename(tmp, path)
    }
}

#[derive(Default, Clone, Debug)]
pub struct Art {
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    pub description: String,
}
#[derive(Default, Clone, Debug)]
pub struct Game {
    pub name: String,
    pub key: String,
    pub dir: PathBuf,
    pub exe: Option<PathBuf>,
    pub steam: Option<u32>,
    pub art: Art,
    pub record: Record,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Capsule,
    Banner,
    Icon,
}
impl Record {
    pub fn custom_art(&self) -> bool {
        [&self.cover, &self.banner, &self.icon]
            .iter()
            .any(|path| !path.as_os_str().is_empty())
    }
    pub fn image(&self, slot: Slot) -> &Path {
        match slot {
            Slot::Capsule => &self.cover,
            Slot::Banner => &self.banner,
            Slot::Icon => &self.icon,
        }
    }
    pub fn set_image(&mut self, slot: Slot, p: PathBuf) {
        match slot {
            Slot::Capsule => self.cover = p,
            Slot::Banner => self.banner = p,
            Slot::Icon => self.icon = p,
        }
    }
}
impl Game {
    pub fn display(&self) -> &str {
        if self.record.alias.is_empty() {
            &self.name
        } else {
            &self.record.alias
        }
    }
    pub fn image(&self, slot: Slot) -> Option<&Path> {
        let custom = self.record.image(slot);
        if !custom.as_os_str().is_empty() {
            return Some(custom);
        }
        match slot {
            Slot::Capsule => self.art.cover.as_deref(),
            Slot::Banner => self.art.hero.as_deref(),
            Slot::Icon => self.art.icon.as_deref(),
        }
    }
    pub fn cover(&self) -> Option<&Path> {
        self.image(Slot::Capsule)
    }
    pub fn target(&self) -> Option<&Path> {
        if !self.record.exe.as_os_str().is_empty() {
            Some(&self.record.exe)
        } else if self.steam.is_some() {
            None
        } else {
            self.exe.as_deref()
        }
    }
}

pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
// On Windows DirEntry already has the attributes and size returned by the
// directory enumeration. Don't open every asset just to see if it's a folder.
fn entries(dir: fs::ReadDir) -> impl Iterator<Item = (fs::DirEntry, fs::Metadata)> {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    dir.flatten().filter_map(|entry| {
        let meta = entry.metadata().ok()?;
        (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0).then_some((entry, meta))
    })
}

fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let mut parts = line.split('"');
        if parts.nth(1)?.eq_ignore_ascii_case(name) {
            parts.nth(1)
        } else {
            None
        }
    })
}

fn manifests(folder: &Path, active: &impl Fn() -> bool) -> HashMap<String, (u32, String)> {
    let mut apps = HashMap::new();
    let Some(parent) = folder.parent() else {
        return apps;
    };
    if !file_name(folder).eq_ignore_ascii_case("common") {
        return apps;
    }
    let Ok(dir) = fs::read_dir(parent) else {
        return apps;
    };
    for (entry, meta) in entries(dir) {
        if !active() {
            break;
        }
        if !meta.is_file() {
            continue;
        }
        let p = entry.path();
        if !file_name(&p).starts_with("appmanifest_") || !p.extension().is_some_and(|e| e == "acf")
        {
            continue;
        }
        let Ok(data) = fs::read_to_string(&p) else {
            continue;
        };
        if let (Some(dir), Some(id), Some(name)) = (
            field(&data, "installdir"),
            field(&data, "appid").and_then(|s| s.parse::<u32>().ok()),
            field(&data, "name"),
        ) {
            if file_name(&p) == format!("appmanifest_{id}.acf") && id != 0 {
                apps.insert(dir.to_lowercase(), (id, name.to_owned()));
            }
        }
    }
    apps
}

fn is_tool(s: &str) -> bool {
    [
        "unins",
        "uninstall",
        "install",
        "setup",
        "redist",
        "vcredist",
        "dxsetup",
        "crash",
        "unitycrash",
        "easyanticheat",
        "battleye",
        "ue4prereq",
        "ueprereq",
        "updater",
        "updatehelper",
        "vc_redist",
        "dotnet",
        "directx",
        "reporter",
        "cef",
        "prereq",
        "commonredist",
        "steamwebhelper",
        "steamworks shared",
        "steam linux runtime",
        "proton ",
        "steamvr",
        "python",
        "support",
        "__installer",
    ]
    .iter()
    .any(|x| s.starts_with(x))
        || [
            "anti_cheat",
            "crashreport",
            "crashhandler",
            "crashpad",
            "_uninstall",
            "_setup",
            "helper.exe",
            "uninstaller",
            "diagnostic",
            "benchmark",
            "installer.exe",
        ]
        .iter()
        .any(|x| s.contains(x))
}

fn exe_ext(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
}

// Prefer a matching title or a shipping build over a generic launcher. Bound
// the walk and skip resource trees, junctions and symlinks.
fn find_exe(dir: &Path, name: &str, active: &impl Fn() -> bool) -> Option<PathBuf> {
    let mut stack = vec![(dir.to_owned(), 0)];
    let mut best = None;
    let mut score = i64::MIN;
    let title = normalize(name);
    let mut budget = 12000;
    while let Some((path, depth)) = stack.pop() {
        if !active() {
            return None;
        }
        let Ok(dir) = fs::read_dir(&path) else {
            continue;
        };
        for (entry, meta) in entries(dir) {
            if budget == 0 || !active() {
                return best;
            }
            budget -= 1;
            let file = entry.file_name();
            if !meta.is_dir() && !exe_ext(Path::new(&file)) {
                continue;
            }
            let lower = file.to_string_lossy().to_lowercase();
            if is_tool(&lower) || lower.starts_with('.') {
                continue;
            }
            if meta.is_file() {
                let stem = normalize(&lower[..lower.len() - 4]);
                let len = meta.len();
                let mut value = (len.max(1).ilog2() as i64) * 2 - depth * 3;
                if stem == title {
                    value += 90
                } else if !stem.is_empty() && (title.starts_with(&stem) || stem.starts_with(&title))
                {
                    value += 35
                }
                if stem.ends_with("shipping") {
                    value += 60
                }
                if stem.contains("launcher") || stem.contains("config") || stem.contains("editor") {
                    value -= 40
                }
                if value > score {
                    best = Some(entry.path());
                    score = value
                }
            } else if depth < 5
                && !matches!(
                    lower.as_str(),
                    "content"
                        | "data"
                        | "engine"
                        | "assets"
                        | "movies"
                        | "localization"
                        | "redist"
                        | "resources"
                        | "mods"
                        | "node_modules"
                )
                && !lower.ends_with("_data")
                && meta.is_dir()
            {
                stack.push((entry.path(), depth + 1));
            }
        }
    }
    best
}

#[cfg(test)]
pub fn scan(cfg: &Config) -> (Vec<Game>, usize) {
    scan_while(cfg, || true).unwrap()
}

pub fn scan_while(cfg: &Config, active: impl Fn() -> bool) -> Option<(Vec<Game>, usize)> {
    let mut roots = HashSet::new();
    let mut games = Vec::new();
    let mut seen = HashSet::new();
    let mut unavailable = 0;
    for raw in &cfg.folders {
        if !active() {
            return None;
        }
        let root = [raw.join("steamapps/common"), raw.join("common")]
            .into_iter()
            .find(|p| {
                p.is_dir()
                    && p.parent()
                        .is_some_and(|q| file_name(q).eq_ignore_ascii_case("steamapps"))
            })
            .unwrap_or_else(|| raw.clone());
        if !roots.insert(PathBuf::from(root.to_string_lossy().to_lowercase())) {
            continue;
        }
        let Ok(dir) = fs::read_dir(&root) else {
            unavailable += 1;
            continue;
        };
        let mut apps = manifests(&root, &active);
        for (entry, meta) in entries(dir) {
            if !active() {
                return None;
            }
            let p = entry.path();
            if !meta.is_dir() && !exe_ext(&p) {
                continue;
            }
            let name = file_name(&p);
            let lower = name.to_lowercase();
            if name.starts_with('.') || lower == "$recycle.bin" || is_tool(&lower) {
                continue;
            }
            let mut g = Game::default();
            if meta.is_dir() {
                g.dir = p.clone();
                if let Some((id, title)) = apps.remove(&lower) {
                    g.steam = Some(id);
                    g.key = format!("steam:{id}");
                    g.name = title;
                } else {
                    g.exe = find_exe(&p, &name, &active);
                    if g.exe.is_none() {
                        continue;
                    }
                    g.name = name.replace('_', " ");
                }
            } else if meta.is_file() {
                g.name = p
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .replace('_', " ");
                g.exe = Some(p.clone());
                g.dir = root.clone();
            } else {
                continue;
            }
            if g.key.is_empty() {
                g.key = p.to_string_lossy().to_lowercase()
            }
            if !seen.insert(g.key.clone()) {
                continue;
            }
            g.record = cfg.records.get(&g.key).cloned().unwrap_or_default();
            games.push(g);
        }
    }
    if !active() {
        return None;
    }
    games.sort_by_cached_key(|g| g.name.to_lowercase());
    Some((games, unavailable))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_round_trip() {
        let tmp = std::env::temp_dir().join(format!("orbit-{}-{}", std::process::id(), now()));
        let root = tmp.join("steamapps/common");
        let game = root.join("Moon_Quest");
        let bin = game.join("Client/Binaries/Win64");
        let cache = tmp.join("cache");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(root.join("Tools")).unwrap();
        fs::create_dir_all(root.join("FolderABC")).unwrap();
        fs::create_dir_all(cache.join("42/hash")).unwrap();
        for f in [
            bin.join("MoonQuest-Win64-Shipping.exe"),
            game.join("setup.exe"),
            game.join("launcher.exe"),
            game.join("cover.jpg"),
            root.join("Tools/unins000.exe"),
            root.join("Café.exe"),
            cache.join("42/hash/library_capsule.jpg"),
        ] {
            fs::write(f, []).unwrap()
        }
        fs::write(
            tmp.join("steamapps/appmanifest_42.acf"),
            "\"appid\" \"42\"\n\"name\" \"A real title\"\n\"installdir\" \"FolderABC\"",
        )
        .unwrap();
        let mut cfg = Config {
            folders: vec![root.clone(), tmp.clone()],
            theme: 5,
            list: true,
            ..Default::default()
        };
        cfg.records.insert(
            "steam:42".into(),
            Record {
                last: 123,
                seconds: 101,
                sessions: 2,
                ..Default::default()
            },
        );
        let f = tmp.join("prefs.tsv");
        cfg.save(&f).unwrap();
        cfg.save(&f).unwrap();
        assert_eq!(cfg, Config::load(&f).unwrap());
        let checks = std::cell::Cell::new(0);
        assert!(scan_while(&cfg, || {
            checks.set(checks.get() + 1);
            checks.get() < 5
        })
        .is_none());
        let (games, missing) = scan(&cfg);
        assert_eq!((games.len(), missing), (3, 0));
        assert_eq!(games[0].steam, Some(42));
        assert_eq!(games[0].record.seconds, 101);
        assert!(games[0].cover().is_none());
        assert!(games[2]
            .exe
            .as_ref()
            .unwrap()
            .ends_with("MoonQuest-Win64-Shipping.exe"));
        assert!(games[2].cover().is_none());
        cfg.source = 2;
        assert!(scan(&cfg).0[0].cover().is_none());
        fs::write(
            &f,
            "prefs\t0\t0\t1\t0\nroot\tgames\ngame\tsteam:42\t10\t12\t1\t1\t\t\n",
        )
        .unwrap();
        let old = Config::load(&f).unwrap();
        assert!(old.review_art && old.list && old.records["steam:42"].seconds == 10);
        for path in [tmp.join("steamapps"), cache] {
            fs::remove_dir_all(path).unwrap()
        }
        fs::remove_file(f).unwrap();
        fs::remove_dir(tmp).unwrap();
    }
}
