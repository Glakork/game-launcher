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
    pub star: bool,
    pub cover: PathBuf,
    pub exe: PathBuf,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Config {
    pub folders: Vec<PathBuf>,
    pub theme: usize,
    pub source: usize,
    pub list: bool,
    pub sort: usize,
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
                    cfg.source = s.parse::<usize>().unwrap_or(0).min(2);
                    cfg.list = *l == "1";
                    cfg.sort = o.parse::<usize>().unwrap_or(0).min(2);
                }
                ["root", p] if !p.is_empty() => cfg.folders.push(p.into()),
                ["game", key, secs, last, count, star, cover, exe] => {
                    cfg.records.insert(
                        key.to_string(),
                        Record {
                            seconds: secs.parse().unwrap_or(0),
                            last: last.parse().unwrap_or(0),
                            sessions: count.parse().unwrap_or(0),
                            star: *star == "1",
                            cover: cover.into(),
                            exe: exe.into(),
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
        let mut f = fs::File::create(&tmp)?;
        writeln!(
            f,
            "prefs\t{}\t{}\t{}\t{}",
            self.theme, self.source, self.list as u8, self.sort
        )?;
        for p in &self.folders {
            writeln!(f, "root\t{}", p.display())?;
        }
        for (k, r) in &self.records {
            writeln!(
                f,
                "game\t{k}\t{}\t{}\t{}\t{}\t{}\t{}",
                r.seconds,
                r.last,
                r.sessions,
                r.star as u8,
                r.cover.display(),
                r.exe.display()
            )?;
        }
        f.sync_all()?;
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

impl Game {
    pub fn cover(&self) -> Option<&Path> {
        if self.record.cover.as_os_str().is_empty() {
            self.art.cover.as_deref()
        } else {
            Some(&self.record.cover)
        }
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
fn entries(p: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
        .map(|e| e.path())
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

fn manifests(folder: &Path) -> HashMap<String, (u32, String)> {
    let mut apps = HashMap::new();
    let Some(parent) = folder.parent() else {
        return apps;
    };
    if !file_name(folder).eq_ignore_ascii_case("common") {
        return apps;
    }
    for p in entries(parent) {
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

fn executable(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
        && !is_tool(&file_name(p).to_lowercase())
}

// Prefer a matching title or a shipping build over a generic launcher. Bound
// the walk and skip resource trees, junctions and symlinks.
fn find_exe(dir: &Path, name: &str) -> Option<PathBuf> {
    use std::os::windows::fs::MetadataExt;
    let mut stack = vec![(dir.to_owned(), 0)];
    let mut best = None;
    let mut score = i64::MIN;
    let title = normalize(name);
    let mut budget = 12000;
    while let Some((path, depth)) = stack.pop() {
        for p in entries(&path) {
            if budget == 0 {
                return best;
            }
            budget -= 1;
            let lower = file_name(&p).to_lowercase();
            if is_tool(&lower) || lower.starts_with('.') {
                continue;
            }
            if executable(&p) {
                let stem = normalize(&lower[..lower.len() - 4]);
                let len = p.metadata().map(|m| m.len()).unwrap_or(0);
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
                    best = Some(p);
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
                && fs::symlink_metadata(&p)
                    .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
            {
                stack.push((p, depth + 1));
            }
        }
    }
    best
}

fn picture(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    names
        .iter()
        .flat_map(|name| ["jpg", "png", "jpeg"].map(|e| dir.join(format!("{name}.{e}"))))
        .find(|p| p.is_file())
}
fn local_art(dir: &Path) -> Art {
    let mut a = Art {
        cover: picture(dir, &["cover", "poster", "folder", "library_600x900"]),
        hero: picture(dir, &["hero", "banner", "background", "header"]),
        icon: picture(dir, &["icon"]),
        ..Default::default()
    };
    let about = dir.join("description.txt");
    if about.metadata().is_ok_and(|m| m.len() < 64 * 1024) {
        if let Ok(s) = fs::read_to_string(about) {
            a.description = s.chars().take(640).collect()
        }
    }
    a
}

pub(crate) fn steam_art(a: &mut Art, cache: &Path, id: u32) {
    let base = cache.join(id.to_string());
    // Steam uses both flat names and per-asset hash directories.
    for dir in std::iter::once(base.clone()).chain(entries(&base).filter(|p| p.is_dir())) {
        for p in entries(&dir) {
            let n = file_name(&p).to_lowercase();
            if !(n.ends_with(".jpg") || n.ends_with(".png")) {
                continue;
            }
            let slot = match n.split('.').next().unwrap_or("") {
                "library_capsule" | "library_600x900" | "library_600x900_2x" => &mut a.cover,
                "library_hero" | "library_hero_2x" => &mut a.hero,
                s if s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) => &mut a.icon,
                _ => continue,
            };
            if slot.is_none() {
                *slot = Some(p)
            }
        }
    }
    if a.cover.is_none() {
        a.cover = picture(cache, &[&format!("{id}_library_600x900")]);
    }
    if a.hero.is_none() {
        a.hero = picture(&base, &["library_header", "header"])
            .or_else(|| picture(cache, &[&format!("{id}_library_hero")]))
    }
}

pub fn scan(cfg: &Config, cache: &Path) -> (Vec<Game>, usize) {
    let mut games = Vec::new();
    let mut seen = HashSet::new();
    let mut unavailable = 0;
    for raw in &cfg.folders {
        let root = [raw.join("steamapps/common"), raw.join("common")]
            .into_iter()
            .find(|p| {
                p.is_dir()
                    && p.parent()
                        .is_some_and(|q| file_name(q).eq_ignore_ascii_case("steamapps"))
            })
            .unwrap_or_else(|| raw.clone());
        if fs::read_dir(&root).is_err() {
            unavailable += 1;
            continue;
        }
        let mut apps = manifests(&root);
        for p in entries(&root) {
            let name = file_name(&p);
            let lower = name.to_lowercase();
            if name.starts_with('.') || lower == "$recycle.bin" || is_tool(&lower) {
                continue;
            }
            let mut g = Game::default();
            if p.is_dir() {
                g.dir = p.clone();
                if let Some((id, title)) = apps.remove(&lower) {
                    g.steam = Some(id);
                    g.key = format!("steam:{id}");
                    g.name = title;
                } else {
                    g.exe = find_exe(&p, &name);
                    if g.exe.is_none() {
                        continue;
                    }
                    g.name = name.replace('_', " ");
                }
            } else if executable(&p) {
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
            if g.dir == root {
                g.art.cover = picture(&root, &[&name[..name.len() - 4]]);
            } else {
                g.art = local_art(&g.dir);
            }
            if cfg.source != 2 {
                if let Some(id) = g.steam {
                    steam_art(&mut g.art, cache, id);
                }
            }
            if g.steam.is_some() && g.art.icon.is_none() && g.art.cover.is_none() {
                g.exe = find_exe(&g.dir, &g.name);
            }
            games.push(g);
        }
    }
    games.sort_by_cached_key(|g| g.name.to_lowercase());
    (games, unavailable)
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
                star: true,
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
        let (games, missing) = scan(&cfg, &cache);
        assert_eq!((games.len(), missing), (3, 0));
        assert_eq!(games[0].steam, Some(42));
        assert_eq!(games[0].record.seconds, 101);
        assert!(games[0].cover().unwrap().ends_with("library_capsule.jpg"));
        assert!(games[2]
            .exe
            .as_ref()
            .unwrap()
            .ends_with("MoonQuest-Win64-Shipping.exe"));
        assert!(games[2].cover().unwrap().ends_with("cover.jpg"));
        cfg.source = 2;
        assert!(scan(&cfg, &cache).0[0].cover().is_none());
        for path in [tmp.join("steamapps"), cache] {
            fs::remove_dir_all(path).unwrap()
        }
        fs::remove_file(f).unwrap();
        fs::remove_dir(tmp).unwrap();
    }
}
