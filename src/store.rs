//! Optional online metadata. All requests happen on a background thread.
use crate::library::{home, normalize, Art, Game};
use crate::wide;
use std::{
    cell::OnceCell,
    ffi::c_void,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows::Data::Json::JsonObject;
use windows_sys::Win32::Networking::WinHttp::*;

struct Http(*mut c_void);
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
impl Http {
    fn new(p: *mut c_void) -> Option<Self> {
        if p.is_null() {
            None
        } else {
            Some(Self(p))
        }
    }
}

fn string(obj: &JsonObject, field: &str) -> String {
    obj.GetNamedString(&field.into())
        .map(|s| s.to_string_lossy())
        .unwrap_or_default()
}

fn encoded(title: &str) -> String {
    title
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

// Folder names often omit spaces, add platform suffixes or use underscores.
// Keep digits that distinguish sequels. The original launch path never changes.
fn title(g: &Game) -> String {
    if !g.record.artwork_title.is_empty() {
        return g.record.artwork_title.clone();
    }
    if g.steam.is_some() {
        return g.name.clone();
    }
    let mut s = g.name.trim().to_string();
    for suffix in [
        "-win64-shipping",
        "-win32-shipping",
        "_x64",
        "-x64",
        " x64",
        "_x86",
        "-x86",
        " x86",
        " (gog)",
        " [gog]",
        " (epic games)",
        " (steam)",
    ] {
        if s.to_ascii_lowercase().ends_with(suffix) {
            s.truncate(s.len() - suffix.len());
        }
    }
    let mut prev = ' ';
    let mut result = String::new();
    for ch in s.chars() {
        if prev.is_lowercase() && (ch.is_uppercase() || ch.is_ascii_digit()) {
            result.push(' ');
        }
        result.push(if ch == '_' { ' ' } else { ch });
        prev = ch;
    }
    result.trim().to_string()
}

fn matched_id(data: &JsonObject, title: &str) -> Option<u32> {
    let items = data.GetNamedArray(&"items".into()).ok()?;
    let key = normalize(title);
    for i in 0..items.Size().ok()? {
        let Ok(item) = items.GetObjectAt(i) else {
            continue;
        };
        if normalize(&string(&item, "name")) == key && !key.is_empty() {
            if let Ok(id) = item.GetNamedNumber(&"id".into()) {
                return Some(id as u32);
            }
        }
    }
    None
}

fn lutris_match(data: &JsonObject, title: &str) -> Option<JsonObject> {
    let hits = data.GetNamedArray(&"results".into()).ok()?;
    let key = normalize(title);
    if key.is_empty() {
        return None;
    }
    let matches = |entry: &JsonObject| {
        ["name", "slug"]
            .iter()
            .any(|field| normalize(&string(entry, field)) == key)
    };
    for i in 0..hits.Size().ok()? {
        let Ok(game) = hits.GetObjectAt(i) else {
            continue;
        };
        if matches(&game) {
            return Some(game);
        }
        if let Ok(aliases) = game.GetNamedArray(&"aliases".into()) {
            if (0..aliases.Size().unwrap_or(0))
                .any(|j| aliases.GetObjectAt(j).is_ok_and(|alias| matches(&alias)))
            {
                return Some(game);
            }
        }
    }
    None
}

// Generate the catalog's exact game slug first. A broad text search for a
// popular title can return hundreds of related entries and time out.
fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            if space && !out.is_empty() {
                out.push('-')
            }
            out.push(ch.to_ascii_lowercase());
            space = false;
        } else if !matches!(ch, '\'' | '’' | '™' | '®' | '©') {
            space = true
        }
    }
    if normalize(title) == normalize(&out) {
        out
    } else {
        String::new()
    }
}

fn media_url(value: &str) -> String {
    if value.starts_with("//") {
        format!("https:{value}")
    } else if value.starts_with('/') {
        format!("https://lutris.net{value}")
    } else if let Some(path) = value.strip_prefix("http://lutris.net/") {
        format!("https://lutris.net/{path}")
    } else {
        value.to_string()
    }
}

// Only Orbit downloads and deliberately chosen custom covers can be displayed.
// Keep separate caches so switching to Lutris never reuses Steam images.
pub fn cache_dir(g: &Game, source: usize) -> PathBuf {
    let mut key = DefaultHasher::new();
    (source, title(g), g.steam).hash(&mut key);
    home().join("art/v2").join(format!("{:016x}", key.finish()))
}

pub fn cached(dir: &Path) -> Art {
    if !dir.is_dir() {
        return Art::default();
    }
    let picture = |name: &str| {
        let file = dir.join(name);
        file.is_file().then_some(file)
    };
    Art {
        cover: picture("cover.jpg"),
        hero: picture("hero.jpg"),
        icon: picture("icon.png"),
        description: fs::read_to_string(dir.join("about.txt")).unwrap_or_default(),
    }
}
pub fn needs_lookup(dir: &Path, art: &Art) -> bool {
    if art.cover.is_some() && art.hero.is_some() {
        return false;
    }
    if art.cover.is_none() && art.hero.is_none() && art.icon.is_none() {
        return true;
    }
    // Avoid repeated searches for incomplete records while allowing a later retry.
    !dir.join("partial")
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age.as_secs() < 86400)
}

// One lazy WinHTTP session per batch. Connections and requests remain
// scoped to each fetch, and the session closes when the batch exits.
#[derive(Default)]
pub struct Client {
    session: OnceCell<Http>,
}

impl Client {
    fn get(&self, url: &str) -> Option<Vec<u8>> {
        let (host, route) = url.strip_prefix("https://")?.split_once('/')?;
        if !(host == "lutris.net"
            || host.ends_with(".lutris.net")
            || host == "store.steampowered.com"
            || host.ends_with(".steamstatic.com"))
        {
            return None;
        }
        unsafe {
            if self.session.get().is_none() {
                let session = Http::new(WinHttpOpen(
                    wide(concat!(
                        "OrbitLauncher/",
                        env!("CARGO_PKG_VERSION"),
                        " (+https://github.com/Glakork/game-launcher)"
                    ))
                    .as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    null(),
                    null(),
                    0,
                ))?;
                if WinHttpSetTimeouts(session.0, 3000, 4000, 4000, 12000) == 0 {
                    return None;
                }
                let _ = self.session.set(session);
            }
            let session = self.session.get()?;
            let server = Http::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let request = Http::new(WinHttpOpenRequest(
                server.0,
                null(),
                wide(&format!("/{route}")).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            #[cfg(test)]
            println!("Request {host}/{}", route.split('?').next().unwrap_or(""));
            if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(request.0, null_mut()) == 0
            {
                #[cfg(test)]
                println!(
                    "Request failed for {host}: {}",
                    std::io::Error::last_os_error()
                );
                return None;
            }
            let mut status = 0u32;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut 4,
                null_mut(),
            ) == 0
                || status != 200
            {
                #[cfg(test)]
                println!("Response {host} status {status}");
                return None;
            }
            let mut bytes = Vec::new();
            let mut chunk = [0u8; 16384];
            loop {
                let mut n = 0;
                if WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut n,
                ) == 0
                {
                    return None;
                }
                if n == 0 {
                    break;
                }
                if bytes.len() + n as usize > 8 * 1024 * 1024 {
                    return None;
                }
                bytes.extend_from_slice(&chunk[..n as usize]);
            }
            Some(bytes)
        }
    }
    fn json(&self, url: &str) -> Option<JsonObject> {
        let data = self.get(url)?;
        JsonObject::Parse(&std::str::from_utf8(&data).ok()?.into()).ok()
    }
    fn steam_search(&self, title: &str) -> Option<u32> {
        matched_id(
            &self.json(&format!(
                "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
                encoded(title)
            ))?,
            title,
        )
    }
    fn lutris(&self, title: &str, key: &str, active: &impl Fn() -> bool) -> Option<JsonObject> {
        if !key.is_empty() && active() {
            if let Some(hit) = self
                .json(&format!("https://lutris.net/api/games?games={key}"))
                .and_then(|data| lutris_match(&data, title))
            {
                return Some(hit);
            }
        }
        if !active() {
            return None;
        }
        let url = format!("https://lutris.net/api/games?search={}", encoded(title));
        lutris_match(&self.json(&url)?, title)
    }
    fn fetch_image(&self, path: &Path, url: &str) -> bool {
        let Some(bytes) = self.get(url) else {
            return false;
        };
        if !bytes.starts_with(&[0xff, 0xd8, 0xff]) && !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return false;
        }
        let tmp = path.with_extension("part");
        fs::write(&tmp, bytes)
            .and_then(|_| fs::rename(tmp, path))
            .is_ok()
    }
    fn add_image(&self, slot: &mut Option<PathBuf>, file: PathBuf, url: &str) {
        if slot.is_none() && !url.is_empty() && self.fetch_image(&file, &media_url(url)) {
            *slot = Some(file)
        }
    }
    pub fn enrich(&self, g: &Game, source: usize, dir: &Path, active: impl Fn() -> bool) -> Art {
        let mut art = g.art.clone();
        let name = title(g);
        if source == 2
            || g.record.custom_art()
            || name.is_empty()
            || !active()
            || fs::create_dir_all(dir).is_err()
        {
            return art;
        }
        let cover = dir.join("cover.jpg");
        let hero = dir.join("hero.jpg");
        let icon = dir.join("icon.png");
        // Lutris has independent, cross-store entries and dedicated icons. Standalone
        // games never require an app ID, Steam account, or installed store client.
        let mut key = slug(&name);
        let mut matched = false;
        if !key.is_empty() && active() {
            self.add_image(
                &mut art.cover,
                cover.clone(),
                &format!("https://lutris.net/games/cover/{key}.jpg"),
            );
            matched = art.cover.is_some();
        }
        if !matched && active() {
            if let Some(game) = self.lutris(&name, &key, &active) {
                key = string(&game, "slug");
                matched = !key.is_empty()
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
                if active() {
                    self.add_image(&mut art.cover, cover.clone(), &string(&game, "coverart"))
                }
            }
        }
        if matched && active() {
            self.add_image(
                &mut art.icon,
                icon,
                &format!("https://lutris.net/games/icon/{key}.png"),
            );
        }
        if source == 0 && active() {
            let known_id = if g.record.artwork_title.is_empty() {
                g.steam
            } else {
                None
            };
            if let Some(id) = known_id.or_else(|| self.steam_search(&name)) {
                let cdn = format!(
                    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{id}"
                );
                if active() {
                    self.add_image(&mut art.cover, cover, &format!("{cdn}/library_600x900.jpg"))
                }
                if active() {
                    self.add_image(
                        &mut art.hero,
                        hero.clone(),
                        &format!("{cdn}/library_hero.jpg"),
                    )
                }
                if active() && (art.description.is_empty() || art.hero.is_none()) {
                    let data = self
                        .json(&format!(
                            "https://store.steampowered.com/api/appdetails?appids={id}&l=english"
                        ))
                        .and_then(|d| {
                            d.GetNamedObject(&id.to_string().into())
                                .ok()?
                                .GetNamedObject(&"data".into())
                                .ok()
                        });
                    if let Some(game) = data {
                        art.description = string(&game, "short_description")
                            .replace("&amp;", "&")
                            .replace("&quot;", "\"")
                            .replace("&#39;", "'");
                        if !art.description.is_empty() {
                            let _ = fs::write(dir.join("about.txt"), &art.description);
                        }
                        if active() {
                            self.add_image(
                                &mut art.hero,
                                hero.clone(),
                                &string(&game, "header_image"),
                            )
                        }
                    }
                }
            }
        }
        if matched && active() {
            self.add_image(
                &mut art.hero,
                hero,
                &format!("https://lutris.net/games/banner/{key}.jpg"),
            );
        }
        if active() && (art.hero.is_some() || art.cover.is_some() || art.icon.is_some()) {
            let _ = fs::write(dir.join("partial"), []);
        }
        art
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn init() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(
                windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
            );
        }
    }
    #[test]
    fn exact_names_and_aliases() {
        init();
        let data = JsonObject::Parse(
            &r#"{"items":[{"id":1,"name":"Rocket 2"},{"id":2,"name":"Rocket™"}]}"#.into(),
        )
        .unwrap();
        assert_eq!(matched_id(&data, "Rocket"), Some(2));
        assert_eq!(matched_id(&data, "Rock"), None);
        let entries=JsonObject::Parse(&r#"{"results":[{"name":"Rocket 2"},{"name":"Rocket™","slug":"rocket","coverart":"/media/igdb/rocket.jpg","aliases":[{"name":"The Rocket"}]}]}"#.into()).unwrap();
        for query in ["Rocket", "The Rocket"] {
            let entry = lutris_match(&entries, query).unwrap();
            assert_eq!(
                media_url(&string(&entry, "coverart")),
                "https://lutris.net/media/igdb/rocket.jpg"
            );
        }
        assert!(lutris_match(&entries, "Rocket 3").is_none());
        let client = Client::default();
        assert!(client.get("https://example.org/bad.jpg").is_none());
        assert!(client.session.get().is_none());
        let g = Game {
            name: "MoonQuest2-Win64-Shipping".into(),
            ..Default::default()
        };
        assert_eq!(title(&g), "Moon Quest 2");
        assert_eq!(slug("Portal 2"), "portal-2");
        assert_eq!(slug("Baldur’s Gate 3"), "baldurs-gate-3");
        assert_eq!(slug("FINAL FANTASY® VII"), "final-fantasy-vii");
        assert_eq!(slug("東京 2"), "");
        assert_ne!(cache_dir(&g, 0), cache_dir(&g, 1));
    }

    #[test]
    #[ignore = "uses public game catalogs over HTTPS"]
    fn live_artwork() {
        init();
        let dir = std::env::temp_dir().join(format!("orbit-live-{}", std::process::id()));
        let mut ok = 0;
        let client = Client::default();
        for name in ["Fortnite", "Minecraft", "Portal 2"] {
            let g = Game {
                name: name.into(),
                ..Default::default()
            };
            let folder = dir.join(name);
            let art = client.enrich(&g, 1, &folder, || true);
            println!(
                "Lutris {name} cover={} icon={} banner={}",
                art.cover.is_some(),
                art.icon.is_some(),
                art.hero.is_some()
            );
            if art.cover.is_some() && name != "Portal 2" {
                ok += 1
            }
            assert_eq!(cached(&folder).cover, art.cover);
        }
        let steam = client.steam_search("Portal 2");
        println!("Steam catalog search for Portal 2 returned {steam:?}");
        if dir.is_dir() {
            fs::remove_dir_all(dir).unwrap()
        }
        assert_eq!(ok, 2, "Both standalone titles should have covers");
        assert_eq!(steam, Some(620));
    }
}
