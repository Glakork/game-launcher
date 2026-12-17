//! Optional online metadata. All requests happen on a background thread.
use crate::library::{home, normalize, Art, Game};
use crate::wide;
use std::{
    ffi::c_void,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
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
fn get(url: &str) -> Option<Vec<u8>> {
    let (host, route) = url.strip_prefix("https://")?.split_once('/')?;
    if !(host == "store.steampowered.com" || host.ends_with(".steamstatic.com")) {
        return None;
    }
    unsafe {
        let session = Http::new(WinHttpOpen(
            wide("OrbitLauncher/0.1").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 3000, 4000, 4000, 7000);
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
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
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

fn json(api: &str) -> Option<JsonObject> {
    let data = get(&format!("https://store.steampowered.com/api/{api}"))?;
    JsonObject::Parse(&std::str::from_utf8(&data).ok()?.into()).ok()
}
fn matched_id(data: &JsonObject, title: &str) -> Option<u32> {
    let items = data.GetNamedArray(&"items".into()).ok()?;
    for i in 0..items.Size().ok()? {
        let item = items.GetObjectAt(i).ok()?;
        let name = item.GetNamedString(&"name".into()).ok()?.to_string_lossy();
        if normalize(&name) == normalize(title) {
            return Some(item.GetNamedNumber(&"id".into()).ok()? as u32);
        }
    }
    None
}
fn search(title: &str) -> Option<u32> {
    let term: String = title.bytes().map(|b| format!("%{b:02X}")).collect();
    matched_id(
        &json(&format!("storesearch/?term={term}&l=english&cc=US"))?,
        title,
    )
}
fn fetch_image(path: &Path, url: &str) -> bool {
    let Some(bytes) = get(url) else { return false };
    if !bytes.starts_with(&[0xff, 0xd8, 0xff]) && !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return false;
    }
    let tmp = path.with_extension("part");
    fs::write(&tmp, bytes)
        .and_then(|_| fs::rename(tmp, path))
        .is_ok()
}

pub fn enrich(g: &Game) -> Option<Art> {
    let mut art = g.art.clone();
    let cache = home().join("art");
    fs::create_dir_all(&cache).ok()?;
    let id = if let Some(id) = g.steam {
        id
    } else {
        let mut h = DefaultHasher::new();
        g.name.hash(&mut h);
        let path = cache.join(format!("title-{:x}", h.finish()));
        if let Some(id) = fs::read_to_string(&path).ok().and_then(|s| s.parse().ok()) {
            id
        } else {
            let id = search(&g.name)?;
            let _ = fs::write(path, id.to_string());
            id
        }
    };
    let cover = cache.join(format!("{id}-cover.jpg"));
    let hero = cache.join(format!("{id}-hero.jpg"));
    let about = cache.join(format!("{id}.txt"));
    let cdn = format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{id}");
    if art.cover.is_none()
        && (cover.exists() || fetch_image(&cover, &format!("{cdn}/library_600x900.jpg")))
    {
        art.cover = Some(cover)
    }
    if art.hero.is_none()
        && (hero.exists() || fetch_image(&hero, &format!("{cdn}/library_hero.jpg")))
    {
        art.hero = Some(hero.clone())
    }
    if art.description.is_empty() {
        art.description = fs::read_to_string(&about).unwrap_or_default()
    }
    if art.description.is_empty() || art.hero.is_none() {
        let data = json(&format!("appdetails?appids={id}&l=english")).and_then(|j| {
            j.GetNamedObject(&id.to_string().into())
                .ok()?
                .GetNamedObject(&"data".into())
                .ok()
        });
        if let Some(d) = data {
            if art.description.is_empty() {
                if let Ok(s) = d.GetNamedString(&"short_description".into()) {
                    art.description = s
                        .to_string_lossy()
                        .replace("&amp;", "&")
                        .replace("&quot;", "\"")
                        .replace("&#39;", "'");
                    let _ = fs::write(about, &art.description);
                }
            }
            if art.hero.is_none() {
                if let Ok(url) = d.GetNamedString(&"header_image".into()) {
                    if fetch_image(&hero, &url.to_string_lossy()) {
                        art.hero = Some(hero)
                    }
                }
            }
        }
    }
    Some(art)
}

#[test]
fn exact_names_only() {
    let _runtime = unsafe {
        windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        )
    };
    let data = JsonObject::Parse(
        &r#"{"items":[{"id":1,"name":"Rocket 2"},{"id":2,"name":"Rocket™"}]}"#.into(),
    )
    .unwrap();
    assert_eq!(matched_id(&data, "Rocket"), Some(2));
    assert_eq!(matched_id(&data, "Rock"), None);
    assert!(get("https://example.org/bad.jpg").is_none());
}
