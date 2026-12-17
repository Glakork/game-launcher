// Generate a multi-resolution Windows icon without shipping an icon editor or
// external build dependencies. The SDK resource compiler links it into the EXE.
use std::{env, fs, path::PathBuf, process::Command};
fn icon(n: i32) -> Vec<u8> {
    let mut buf = Vec::new();
    for v in [40, n, n * 2, 0x00200001, 0, n * n * 4, 0, 0, 0, 0] {
        buf.extend(v.to_le_bytes())
    }
    for j in (0..n).rev() {
        for i in 0..n {
            let mut sum = [0u32; 4];
            for k in 0..16 {
                let x = (i as f32 + (k % 4) as f32 * 0.25 + 0.125) * 2. / n as f32 - 1.;
                let y = (j as f32 + (k / 4) as f32 * 0.25 + 0.125) * 2. / n as f32 - 1.;
                let a = 0.87 * x - 0.49 * y;
                let b = 0.49 * x + 0.87 * y;
                let ring = (a.hypot(b * 3.4) - 0.87).abs() < 0.113;
                let c = if ring && (b > 0. || x.hypot(y) > 0.575) {
                    [255, 225, 247, 255]
                } else if x.hypot(y) < 0.51 {
                    [255, (128. - y * 174.) as u32, (164. - y * 139.) as u32, 255]
                } else if (x.abs() - 0.63).max(0.).hypot((y.abs() - 0.63).max(0.)) < 0.35 {
                    [66, 16, 34, 255]
                } else {
                    [0; 4]
                };
                for l in 0..4 {
                    sum[l] += c[l]
                }
            }
            buf.extend(sum.map(|x| (x / 16) as u8));
        }
    }
    buf.resize(buf.len() + ((n + 31) / 32 * 4 * n) as usize, 0);
    buf
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if !cfg!(windows) {
        return;
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sizes = [16, 32, 48, 64, 128];
    let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut bytes = Vec::new();
    for n in sizes {
        let data = icon(n);
        file.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(((6 + 16 * sizes.len() + bytes.len()) as u32).to_le_bytes());
        bytes.extend(data);
    }
    file.extend(bytes);
    fs::write(dir.join("orbit.ico"), file).unwrap();
    fs::write(dir.join("orbit.rc"), "1 ICON \"orbit.ico\"\n").unwrap();
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = fs::read_dir(sdk)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.exists())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    if Command::new(rc)
        .current_dir(&dir)
        .args(["/nologo", "orbit.rc"])
        .status()
        .is_ok_and(|s| s.success())
    {
        println!("cargo:rustc-link-arg={}", dir.join("orbit.res").display());
    } else {
        println!("cargo:warning=Windows SDK rc.exe unavailable, using default executable icon")
    }
}
