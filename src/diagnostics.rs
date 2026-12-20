//! Opt-in, isolated performance checks. Run alone in release mode so other
//! tests cannot affect the process-wide Windows counters.
use crate::{
    app::{Action, App, Page},
    draw::{r, Canvas, Engine, Slide},
    library::{self, Config, Game, Record},
    ui,
};
use std::{fs, mem::size_of, ptr::null_mut, time::Instant};
use windows_sys::Win32::{
    Graphics::Gdi::GdiFlush,
    System::{ProcessStatus::*, Threading::*},
};

fn snapshot(label: &str) -> (u32, u32, u32) {
    unsafe {
        GdiFlush();
        let p = GetCurrentProcess();
        let mut handles = 0;
        assert_ne!(GetProcessHandleCount(p, &mut handles), 0);
        let gdi = GetGuiResources(p, GR_GDIOBJECTS);
        let user = GetGuiResources(p, GR_USEROBJECTS);
        let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
        let len = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        assert_ne!(
            GetProcessMemoryInfo(p, (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), len),
            0
        );
        println!(
            "{label}  handles={handles} GDI={gdi} USER={user} private={:.2} MiB working={:.2} MiB",
            mem.PrivateUsage as f64 / 1048576.,
            mem.WorkingSetSize as f64 / 1048576.
        );
        (handles, gdi, user)
    }
}

fn median(label: &str, mut f: impl FnMut()) {
    f();
    let mut samples = [std::time::Duration::ZERO; 7];
    for time in &mut samples {
        let start = Instant::now();
        f();
        *time = start.elapsed();
    }
    samples.sort();
    println!("{label} median {:.3} ms", samples[3].as_secs_f64() * 1000.);
}

#[test]
#[ignore = "isolated Windows performance and resource check"]
fn backend_profile() {
    let root = std::env::temp_dir().join(format!(
        "orbit-profile-{}-{}",
        std::process::id(),
        library::now()
    ));
    fs::create_dir(&root).unwrap();
    let games = root.join("Games");
    for n in 0..20 {
        let dir = games.join(format!("Title {n}"));
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join(format!("bin/title{n}.exe")), []).unwrap();
        for i in 0..150 {
            fs::write(dir.join(format!("level-{i}.pak")), []).unwrap();
        }
    }
    let mut cfg = Config {
        source: 2,
        folders: vec![games],
        ..Default::default()
    };
    median("Scan 20 games and 3,000 data files", || {
        assert_eq!(library::scan(&cfg).0.len(), 20)
    });
    let path = root.join("state.tsv");
    for n in 0..2500 {
        cfg.records.insert(
            format!("game-{n}"),
            Record {
                seconds: n,
                sessions: 7,
                alias: format!("Game {n}"),
                ..Default::default()
            },
        );
    }
    median("Save 2,500 records", || cfg.save(&path).unwrap());
    assert_eq!(Config::load(&path).unwrap(), cfg);

    let _engine = Engine::start();
    let banner = root.join("banner.png");
    let cover = root.join("capsule.png");
    for (path, w, h) in [(&banner, 1920, 768), (&cover, 432, 648)] {
        let c = Canvas::new(w, h, 1.);
        c.grad(r(0, 0, w, h), 0, 0xff280a56, 0xff54c9f5, true);
        c.png(path.to_str().unwrap());
    }
    let mut app = App::new(null_mut(), Config::default());
    app.page = Page::Library;
    app.games.push(Game {
        name: "Fixture".into(),
        record: Record {
            banner,
            cover,
            ..Default::default()
        },
        ..Default::default()
    });
    app.reorder();
    {
        let c = Canvas::new(1220, 760, 1.);
        app.act(Action::Select(0));
        app.act(Action::Artwork);
        ui::render(&mut app, &c);
        let loaded = app.cache.loads;
        median("Repaint artwork editor", || ui::render(&mut app, &c));
        println!(
            "Additional image decodes for 8 warm paints: {}",
            app.cache.loads - loaded
        );
        assert_eq!(
            app.cache.loads, loaded,
            "warm editor should reuse the detail banner"
        );
        app.go_back();
        app.go_back();
    }
    let cycle = |app: &mut App| {
        let grid = Canvas::new(920, 590, 1.);
        ui::render(app, &grid);
        let before = ui::Scene::capture(app);
        app.act(Action::Select(0));
        let detail = Canvas::new(920, 590, 1.);
        ui::render(app, &detail);
        let motion = before
            .transition(ui::Scene::capture(app), app, detail.w)
            .unwrap();
        let slide = Slide::new(grid, &detail, motion);
        slide.preview(&detail, 0.5);
        app.act(Action::Artwork);
        ui::render(app, &detail);
        app.go_back();
        app.go_back();
    };
    for _ in 0..10 {
        cycle(&mut app);
    }
    let (handles, gdi, user) = snapshot("Warm");
    for _ in 0..3 {
        for _ in 0..40 {
            cycle(&mut app);
        }
        let current = snapshot("+40 cycles");
        assert!(current.0 <= handles + 4 && current.1 <= gdi + 2 && current.2 <= user + 2);
    }
    drop(app);
    snapshot("Released");

    let mut large = App::new(null_mut(), Config::default());
    large.page = Page::Library;
    large.cfg.zoom = -40;
    let template = root.join("capsule.png");
    for n in 0..300 {
        let file = root.join(format!("cover-{n}.png"));
        fs::copy(&template, &file).unwrap();
        large.games.push(Game {
            name: format!("Tile {n}"),
            record: Record {
                cover: file,
                ..Default::default()
            },
            ..Default::default()
        });
    }
    large.reorder();
    snapshot("4K fixtures ready");
    let mut warmed = None;
    for _ in 0..5 {
        let grid = Canvas::new(3840, 2160, 1.);
        let before = large.cache.loads;
        ui::render(&mut large, &grid);
        let visible = large.cards.len();
        assert!(visible > 80);
        let loaded = large.cache.loads;
        assert_eq!(loaded - before, visible);
        ui::render(&mut large, &grid);
        if warmed.is_none() {
            println!(
                "4K grid with {visible} covers, new decodes on repaint: {}",
                large.cache.loads - loaded
            );
        }
        assert_eq!(large.cache.loads, loaded);
        drop(grid);
        large.cache.reset();
        let current = snapshot("4K grid released");
        let (handles, gdi, user) = *warmed.get_or_insert(current);
        assert!(current.0 <= handles + 4 && current.1 <= gdi + 2 && current.2 <= user + 2);
    }
    drop(large);
    fs::remove_dir_all(root).unwrap();
}
