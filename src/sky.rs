//! Original first-run illustration, generated once without external assets.
use crate::draw::{mix, Image};
fn noise(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e3779b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85ebca6b);
    (x ^ (x >> 13)) as f32 / u32::MAX as f32
}
fn ridge(x: f32, seed: u32) -> f32 {
    let mut a = 0.;
    for (freq, weight) in [
        (6., 0.13),
        (17., 0.045),
        (40., 0.021),
        (105., 0.009),
        (260., 0.004),
        (550., 0.002),
    ] {
        let v = x * freq;
        let k = seed + v as u32 + freq as u32;
        a += weight * ((1. - v.fract()) * noise(k) + v.fract() * noise(k + 1) - 0.5);
    }
    a
}
pub fn scene() -> Image {
    const W: usize = 800;
    const H: usize = 1120;
    let mut data = vec![0; W * H];
    for i in 0..W {
        let x = i as f32 / W as f32;
        let hills = [0, 1, 2, 3].map(|j| {
            0.785 + j as f32 * 0.052 - (x - 0.52).abs() * (0.33 + j as f32 * 0.035)
                + ridge(x, 791 * j)
        });
        for j in 0..H {
            let y = j as f32 / H as f32;
            let grain = noise((i + j * W) as u32);
            let d = (x - 0.5).abs();
            let mut c = mix(0x100d35, 0x6924cc, y * 1.75 - d * 0.48);
            c = mix(c, 0xcd64ff, (y - 0.36) * 3.1);
            c = mix(c, 0xffb5a8, (y - 0.565) * 5.2 - d * 0.72);
            c = mix(c, 0xffdeb2, 1. - (y - 0.73).abs() * 9. - d * 1.32);
            let u = x - 0.517;
            let v = (y - 0.414) * 1.4;
            let r = u.hypot(v);
            c = mix(
                c,
                0xd894ff,
                (1. - (r - 0.214).abs() * 3.85).max(0.).powi(3) * 0.61,
            );
            if grain > 0.9982 && y < 0.62 {
                c = mix(c, 0xfff7fa, noise(i as u32) * 0.84)
            }
            for (sx, sy, length) in [
                (0.12, 0.33, 0.23),
                (0.70, 0.173, 0.13),
                (0.81, 0.554, 0.21),
                (0.25, 0.534, 0.14),
            ] {
                let t = (x - sx) / length;
                if (0.0..1.).contains(&t) {
                    c = mix(
                        c,
                        0xffe6ff,
                        (1. - (y - sy + (x - sx) * 0.345).abs() * 950.).max(0.) * (1. - t),
                    );
                }
            }
            let a = u * 0.923 - v * 0.385;
            let b = u * 0.385 + v * 0.923;
            if r < 0.219 {
                let z = (0.219f32.powi(2) - r * r).sqrt();
                let light = (v * 0.9 - u * 0.66 + z * 0.18) * 3. + 0.38;
                c = mix(0x251064, 0xaa53ff, light);
                c = mix(c, 0xffb4d8, (light - 0.66) * 2.4);
                c = mix(c, 0xffcbf3, (1. - z * 12.) * 1.12);
                let band = b + z * 0.14;
                c = mix(
                    c,
                    0x461292,
                    (band * 137.).sin().max(0.) * 0.076 + (band * 63.).sin().max(0.) * 0.12,
                );
                if b > 0.035 && b < 0.053 {
                    c = mix(c, 0x30095b, 0.21)
                }
            }
            let dist = a.hypot(b * 6.85);
            if b > 0. || r >= 0.219 {
                if (0.266..0.46).contains(&dist) {
                    let l = if (0.386..0.405).contains(&dist) {
                        0.12
                    } else {
                        0.69
                    };
                    c = mix(c, 0xffd8fb, l + (dist * 374.).sin() * 0.14);
                    if dist < 0.317 {
                        c = mix(c, 0x9a5aff, 0.37)
                    }
                }
                if (dist - 0.481).abs() < 0.003 || (dist - 0.445).abs() < 0.003 {
                    c = 0xfffceaff
                }
            }
            for (k, edge) in hills.iter().enumerate() {
                if y >= *edge {
                    let colors = [0xad54be, 0x7134a0, 0x451c78, 0x211046];
                    c = mix(colors[k], 0x1c0938, (y - edge) * 3.6);
                    c = mix(
                        c,
                        0xf495dc,
                        ((y - 0.68) * 3.8 - d * 0.74).clamp(0., 0.36) * (1. - k as f32 * 0.24),
                    );
                }
            }
            if y > 0.822 {
                let ripples = noise((j * 521 + i / 17) as u32);
                c = mix(0x9448bb, 0x1e0d48, (y - 0.82) * 5.7);
                c = mix(
                    c,
                    0xffadaf,
                    (1. - d * (6. + ripples * 9.) - (y - 0.82) * 4.) * (0.63 + ripples * 0.5),
                );
                c = mix(c, 0x230e4c, noise(j as u32) * 0.17);
            }
            if y > 0.97 - d * 0.32 + ridge(x, 5412) * 0.47 {
                c = 0xff150b31
            }
            data[j * W + i] = if grain > 0.5 {
                mix(c, 0xffffff, grain * 0.021)
            } else {
                mix(c, 0, grain * 0.094)
            };
        }
    }
    for k in 1..85 {
        let x = (noise(k * 4) * W as f32) as i32;
        let d = ((x - 400).abs() as f32 / 400.).powi(3);
        let base = (1100. - 190. * d) as i32;
        let height = (38. + noise(k * 4 + 1) * 320. * d) as i32;
        for h in 0..height {
            let width =
                (h as f32 * 0.16 * (1. - (h as f32 / (height as f32 / 8.)).fract() * 0.55)) as i32;
            for offset in -width..=width {
                if (0..W as i32).contains(&(x + offset)) {
                    data[(base - height + h) as usize * W + (x + offset) as usize] = 0xff110a2b;
                }
            }
        }
    }
    for (x, y) in [
        (136, 215),
        (609, 245),
        (662, 574),
        (192, 605),
        (365, 178),
        (67, 485),
    ] {
        for d in 0..12 {
            for pos in [
                y * W + x + d,
                y * W + x - d,
                (y + d) * W + x,
                (y - d) * W + x,
            ] {
                data[pos] = mix(data[pos], 0xfff9fd, 1. - d as f32 / 12.);
            }
        }
    }
    Image::pixels(W as i32, H as i32, data)
}
