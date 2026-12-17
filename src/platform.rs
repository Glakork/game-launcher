use crate::wide;
use std::os::windows::io::AsRawHandle;

// Use the kernel's exit timestamp so a delayed UI timer or an open folder
// picker cannot inflate the final playtime of an exited process.
pub fn lifetime(child: &std::process::Child) -> Option<u64> {
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetProcessTimes};
    let mut start = FILETIME::default();
    let mut stop = FILETIME::default();
    let ok = unsafe {
        GetProcessTimes(
            child.as_raw_handle(),
            &mut start,
            &mut stop,
            &mut FILETIME::default(),
            &mut FILETIME::default(),
        )
    };
    let time = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
    (ok != 0 && time(stop) > time(start)).then(|| (time(stop) - time(start)) / 10_000_000)
}
use std::{
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows::{
    core::w,
    Win32::{Foundation::HWND, System::Com::*, UI::Shell::*},
};
use windows_sys::Win32::{System::Registry::*, UI::Shell::ShellExecuteW};

pub enum Pick {
    Folder,
    Exe,
    Cover,
}
pub fn pick(hwnd: *mut std::ffi::c_void, what: Pick) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut options = dialog.GetOptions().ok()?
            | FOS_FORCEFILESYSTEM
            | FOS_DONTADDTORECENT
            | FOS_FILEMUSTEXIST;
        match what {
            Pick::Folder => {
                options |= FOS_PICKFOLDERS;
                dialog.SetTitle(w!("Choose your games folder")).ok()?;
            }
            Pick::Exe => dialog
                .SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                    pszName: w!("Game executable"),
                    pszSpec: w!("*.exe"),
                }])
                .ok()?,
            Pick::Cover => dialog
                .SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                    pszName: w!("Cover artwork"),
                    pszSpec: w!("*.png;*.jpg;*.jpeg"),
                }])
                .ok()?,
        }
        dialog.SetOptions(options).ok()?;
        dialog.Show(Some(HWND(hwnd))).ok()?;
        let p = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let path = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        path.ok().map(PathBuf::from)
    }
}

const VALVE: &str = r"Software\Valve\Steam";
pub fn cache() -> PathBuf {
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(VALVE).as_ptr(),
            wide("SteamPath").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    let steam = if ok == 0 && len > 2 {
        PathBuf::from(String::from_utf16_lossy(&buf[..len as usize / 2 - 1]))
    } else {
        PathBuf::from(
            std::env::var_os("ProgramFiles(x86)")
                .unwrap_or_else(|| r"C:\Program Files (x86)".into()),
        )
        .join("Steam")
    };
    steam.join("appcache/librarycache")
}
pub fn running(id: u32) -> bool {
    let mut val = 0u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(&format!(r"{VALVE}\Apps\{id}")).as_ptr(),
            wide("Running").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut val as *mut u32).cast(),
            &mut 4,
        )
    };
    code == 0 && val == 1
}
pub fn open(item: &str) -> bool {
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(item).as_ptr(),
            null(),
            null(),
            1,
        )
    };
    result as isize > 32
}
