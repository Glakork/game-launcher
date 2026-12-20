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
// Only touch controls owned by the new, isolated Orbit process.
unsafe fn choose_fixture(
    window: windows_sys::Win32::Foundation::HWND,
    pid: u32,
    image: &std::path::Path,
) -> bool {
    let file: Vec<_> = image
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain([0])
        .collect();
    for _ in 0..50 {
        thread::sleep(Duration::from_millis(100));
        let dialog = GetLastActivePopup(window);
        if dialog == window || dialog.is_null() {
            continue;
        }
        let mut owner = 0;
        let tid = GetWindowThreadProcessId(dialog, &mut owner);
        if pid != owner {
            return false;
        }
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut info) == 0 || IsChild(dialog, info.hwndFocus) == 0 {
            continue;
        }
        let mut name = [0u16; 100];
        let len = GetClassNameW(info.hwndFocus, name.as_mut_ptr(), 100);
        if !String::from_utf16_lossy(&name[..len as usize]).eq_ignore_ascii_case("edit") {
            continue;
        }
        thread::sleep(Duration::from_millis(650));
        if SendMessageW(info.hwndFocus, WM_SETTEXT, 0, file.as_ptr() as isize) == 0 {
            return false;
        }
        let button = GetDlgItem(dialog, 1);
        thread::sleep(Duration::from_millis(200));
        if button.is_null()
            || SendMessageW(info.hwndFocus, WM_GETTEXTLENGTH, 0, 0) as usize != file.len() - 1
        {
            return false;
        }
        PostMessageW(button, BM_CLICK, 0, 0);
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(100));
            if IsWindowVisible(dialog) == 0 {
                return true;
            }
        }
        println!("File picker still open");
        return false;
    }
    println!("File picker was not focused.");
    false
}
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
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        ticks(k) + ticks(u)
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
        let mut title = [0u16; 64];
        let len = GetWindowTextW(window, title.as_mut_ptr(), 64);
        assert_eq!(String::from_utf16_lossy(&title[..len as usize]), "Orbit");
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
        let cx = rect.right as f32 / scale / 2.;
        let cy = rect.bottom as f32 / scale / 2.;
        // Reverse a game entrance part way through. The grid must still
        // accept the next click and the subsequent artwork and editing steps.
        click(cx, 205.);
        wait(95);
        PostMessageW(window, WM_XBUTTONUP, 1 << 16, 0);
        wait(280);
        let edit = |x: f32, row: f32, value: &str| {
            PostMessageW(window, WM_RBUTTONUP, 0, pos(x, 205.));
            wait(250);
            let top = 205.0_f32.min(rect.bottom as f32 / scale - 417.);
            click(x + 91., top + row);
            wait(250);
            let class: Vec<_> = "EDIT".encode_utf16().chain([0]).collect();
            let input = FindWindowExW(window, null_mut(), class.as_ptr(), null_mut());
            if input.is_null() {
                PostMessageW(window, WM_CLOSE, 0, 0);
                panic!("Missing edit box on menu row at {row}");
            }
            for c in value.encode_utf16() {
                PostMessageW(input, WM_CHAR, c as usize, 0);
            }
            PostMessageW(input, WM_KEYDOWN, 13, 0);
            wait(200);
        };
        edit(cx, 112., "New title");
        edit(cx, 148., "1:05");
        let icon = dir.join("Art fixture.ico");
        fs::write(
            &icon,
            include_bytes!(concat!(env!("OUT_DIR"), "/orbit.ico")),
        )
        .unwrap();
        // Open artwork from the grid menu, then choose an icon.
        PostMessageW(window, WM_RBUTTONUP, 0, pos(cx, 205.));
        wait(250);
        click(cx + 91., 205.0_f32.min(2. * cy - 417.) + 229.);
        wait(250);
        click(cx + 270., cy + 172.);
        if !choose_fixture(window, pid, &icon) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Could not use the icon picker");
        }
        wait(400);
        click(cx + 315., cy - 213.);
        wait(250);
        // The detail page also accepts right-clicks on the artwork side.
        click(cx, 205.);
        wait(450);
        PostMessageW(window, WM_RBUTTONUP, 0, pos(2. * cx - 100., 205.));
        wait(250);
        click(2. * cx - 200., 205.0_f32.min(2. * cy - 417.) + 229.);
        wait(250);
        click(cx - 275., cy + 212.);
        if !choose_fixture(window, pid, &icon) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Could not use the capsule picker");
        }
        wait(400);
        click(cx + 270., cy + 91.);
        if !choose_fixture(window, pid, &icon) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Could not use the banner picker");
        }
        wait(400);
        // Browser Back dismisses the artwork layer. Mouse Back returns to Grid.
        PostMessageW(window, WM_APPCOMMAND, window as usize, 1 << 16);
        wait(300);
        PostMessageW(window, WM_XBUTTONDOWN, 1 << 16, 0);
        PostMessageW(window, WM_XBUTTONUP, 1 << 16, 0);
        wait(450);
        let w = 2. * cx;
        PostMessageW(window, WM_LBUTTONDOWN, 0, pos(w - 445., 119.));
        PostMessageW(window, WM_MOUSEMOVE, 1, pos(w - 396., 119.));
        PostMessageW(window, WM_LBUTTONUP, 0, pos(w - 396., 119.));
        wait(240);
        click(w - 175., 119.);
        wait(240);
        click(w - 175., 284.);
        wait(240);
        click(w - 160., 39.);
        wait(420);
        edit(64., 184., "8");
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
        state.contains("prefs\t0\toffline\t1\t3"),
        "Back, Sort or List click was not saved"
    );
    let zoom = state
        .split("zoom=")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse::<i32>()
        .unwrap();
    assert!((36..=42).contains(&zoom), "Grid slider ended at {zoom}");
    let row = state
        .lines()
        .find(|l| l.starts_with("game\t"))
        .expect("No session recorded");
    let fields: Vec<_> = row.split('\t').collect();
    assert_eq!(fields[9], "New title");
    assert_eq!(fields[4], "9");
    assert_ne!(fields[6], fields[12]);
    assert_ne!(fields[6], fields[11]);
    assert_ne!(fields[11], fields[12]);
    for i in [6, 11, 12] {
        assert_eq!(
            fs::read(fields[i]).unwrap(),
            fs::read(dir.join("Art fixture.ico")).unwrap()
        );
    }
    let seconds = fields[2].parse::<u32>().unwrap();
    assert!((3902..=3904).contains(&seconds), "Saved {seconds} seconds");
    println!(
        "Recorded {} seconds for a 2.3 second process after editing playtime and sessions",
        seconds - 3900
    );
    fs::remove_dir_all(&dir).unwrap();
}
