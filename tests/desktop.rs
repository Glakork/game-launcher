//! Optional end-to-end test. Run on a Windows desktop with Orbit closed.
use std::os::windows::io::AsRawHandle;
use std::{fs, process::Command, ptr::null_mut, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::FILETIME,
    Foundation::RECT,
    System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    System::Threading::GetProcessTimes,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
fn cpu_time(process: &std::process::Child) -> u64 {
    unsafe {
        let mut k = FILETIME::default();
        let mut u = FILETIME::default();
        let ok = GetProcessTimes(
            process.as_raw_handle(),
            &mut FILETIME::default(),
            &mut FILETIME::default(),
            &mut k,
            &mut u,
        );
        assert_ne!(ok, 0);
        k.dwLowDateTime as u64 + u.dwLowDateTime as u64
    }
}
#[test]
#[ignore = "requires an interactive Windows session"]
fn self_contained_desktop() {
    let class: Vec<u16> = "OrbitLibraryWindow".encode_utf16().chain([0]).collect();
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        assert!(
            FindWindowW(class.as_ptr(), null_mut()).is_null(),
            "Close Orbit before this test."
        );
    }
    let dir = std::env::temp_dir().join(format!(
        "orbit-ui-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let root = dir.join("Games");
    fs::create_dir_all(root.join("Fixture")).unwrap();
    fs::create_dir_all(dir.join("OrbitLauncher")).unwrap();
    let path = dir.join("OrbitLauncher/library.tsv");
    fs::write(
        &path,
        format!("prefs\t0\toffline\t0\t0\nroot\t{}\n", root.display()),
    )
    .unwrap();
    let source = dir.join("fixture.rs");
    fs::write(&source,"#![windows_subsystem=\"windows\"]\nfn main(){std::thread::sleep(std::time::Duration::from_millis(2300));}").unwrap();
    assert!(Command::new("rustc")
        .arg(source)
        .arg("-o")
        .arg(root.join("Fixture/Fixture.exe"))
        .status()
        .unwrap()
        .success());
    let mut child = Command::new(env!("CARGO_BIN_EXE_orbit-launcher"))
        .env("LOCALAPPDATA", &dir)
        .spawn()
        .unwrap();
    let wait = |ms| thread::sleep(Duration::from_millis(ms));
    wait(1500);
    unsafe {
        let window = FindWindowW(class.as_ptr(), null_mut());
        assert!(!window.is_null());
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        assert_eq!(pid, child.id());
        let mut rect = RECT::default();
        GetClientRect(window, &mut rect);
        let scale = (GetDpiForWindow(window) as f32 / 96.)
            .min(rect.right as f32 / 920.)
            .min(rect.bottom as f32 / 590.);
        let pos = |x: f32, y: f32| (x * scale) as isize | (((y * scale) as isize) << 16);
        let click = |x: f32, y: f32| {
            PostMessageW(window, WM_LBUTTONDOWN, 0, pos(x, y));
            PostMessageW(window, WM_LBUTTONUP, 0, pos(x, y));
        };
        let before = cpu_time(&child);
        wait(2000);
        println!(
            "Idle CPU time in 2 seconds = {} ms",
            (cpu_time(&child) - before) / 10000
        );
        let mut info = PROCESS_MEMORY_COUNTERS::default();
        if GetProcessMemoryInfo(
            child.as_raw_handle(),
            &mut info,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ) != 0
        {
            println!(
                "Grid working set = {:.1} MiB",
                info.WorkingSetSize as f64 / 1048576.
            );
        }
        click(rect.right as f32 / scale - 160., 39.);
        wait(420);
        PostMessageW(window, WM_KEYDOWN, 13, 0);
        wait(3650);
        PostMessageW(window, WM_CLOSE, 0, 0);
    }
    for _ in 0..30 {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        wait(100)
    }
    if child.try_wait().unwrap().is_none() {
        child.kill().unwrap();
        child.wait().unwrap();
        panic!("Orbit did not exit")
    }
    let state = fs::read_to_string(path).unwrap();
    assert!(
        state.contains("prefs\t0\toffline\t1\t0"),
        "Grid to List click was not saved"
    );
    let row = state
        .lines()
        .find(|l| l.starts_with("game\t"))
        .expect("No session recorded");
    let fields: Vec<_> = row.split('\t').collect();
    assert_eq!(fields[4], "1");
    assert!((2..=4).contains(&fields[2].parse::<u32>().unwrap()));
    println!("Recorded {} seconds for a 2.3 second process", fields[2]);
    fs::remove_dir_all(&dir).unwrap();
}
