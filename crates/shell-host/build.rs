#![forbid(unsafe_code)]
//! Build script generating the Redemption 2.0 multi-resolution Fire-with-X `.ico`
//! and Windows VERSIONINFO resource, linked via `rc.exe` when building on Windows.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ICON_SIZES: &[u32] = &[16, 32, 48, 64, 128];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let ico_path = out_dir.join("redemption.ico");
    let ico_bytes = build_ico(ICON_SIZES);
    if fs::write(&ico_path, ico_bytes).is_err() {
        println!("cargo:warning=failed to write redemption.ico");
        return;
    }

    let rc_path = out_dir.join("redemption.rc");
    let rc_contents = r#"1 ICON "redemption.ico"

1 VERSIONINFO
FILEVERSION 2,0,0,0
PRODUCTVERSION 2,0,0,0
FILEFLAGSMASK 0x3FL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Redemption 2.0\0"
            VALUE "FileDescription", "Redemption 2.0 Squircle Liquid Glass Shell\0"
            VALUE "FileVersion", "2.0.0\0"
            VALUE "InternalName", "Redemption\0"
            VALUE "OriginalFilename", "Redemption.exe\0"
            VALUE "ProductName", "Redemption 2.0\0"
            VALUE "ProductVersion", "2.0.0\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#;
    if fs::write(&rc_path, rc_contents).is_err() {
        println!("cargo:warning=failed to write redemption.rc");
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found; skipping Windows icon/version resource");
        return;
    };

    let res_path = out_dir.join("redemption.res");
    let status = Command::new(rc_exe)
        .current_dir(&out_dir)
        .args(["/nologo", "/fo", "redemption.res", "redemption.rc"])
        .status();
    match status {
        Ok(s) if s.success() && res_path.exists() => {
            println!("cargo:rustc-link-arg-bin=Redemption={}", res_path.display());
        }
        _ => {
            println!("cargo:warning=rc.exe failed; skipping Windows icon/version resource");
        }
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = fs::read_dir(kits_bin).ok()?;
    let mut best: Option<(String, PathBuf)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let candidate = entry.path().join("x64").join("rc.exe");
        if candidate.is_file() {
            let is_newer = best.as_ref().is_none_or(|(prev, _)| name > *prev);
            if is_newer {
                best = Some((name, candidate));
            }
        }
    }
    best.map(|(_, path)| path)
}

fn build_ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = sizes.iter().map(|&sz| (sz, render_dib_entry(sz))).collect();
    let header_len = 6 + 16 * images.len();
    let mut out = Vec::with_capacity(header_len + images.iter().map(|(_, b)| b.len()).sum::<usize>());

    // ICONDIR header.
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut offset = header_len as u32;
    for (sz, bytes) in &images {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim); // width
        out.push(dim); // height
        out.push(0); // palette colors
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += bytes.len() as u32;
    }

    for (_, bytes) in images {
        out.extend_from_slice(&bytes);
    }
    out
}

fn render_dib_entry(size: u32) -> Vec<u8> {
    let and_stride = size.div_ceil(32) * 4;
    let and_bytes = (and_stride * size) as usize;
    let xor_bytes = (size * size * 4) as usize;
    let mut out = Vec::with_capacity(40 + xor_bytes + and_bytes);

    // BITMAPINFOHEADER (40 bytes).
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&((xor_bytes + and_bytes) as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // Bottom-up BGRA straight-alpha rows with 4x4 supersampling.
    const SS: usize = 4;
    let inv_n = 1.0 / ((SS * SS) as f32);
    for y_row in (0..size).rev() {
        for x_col in 0..size {
            let mut sum_r = 0.0_f32;
            let mut sum_g = 0.0_f32;
            let mut sum_b = 0.0_f32;
            let mut sum_a = 0.0_f32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let fx = (x_col as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let fy = (y_row as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    let nx = fx * 2.0 - 1.0;
                    let ny = fy * 2.0 - 1.0;
                    let (r, g, b, a) = sample_logo(nx, ny);
                    sum_r += r * a;
                    sum_g += g * a;
                    sum_b += b * a;
                    sum_a += a;
                }
            }
            let a = (sum_a * inv_n).clamp(0.0, 1.0);
            let (r, g, b) = if a > 1e-4 {
                (
                    (sum_r * inv_n / a).clamp(0.0, 1.0),
                    (sum_g * inv_n / a).clamp(0.0, 1.0),
                    (sum_b * inv_n / a).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };
            out.push((b * 255.0).round() as u8);
            out.push((g * 255.0).round() as u8);
            out.push((r * 255.0).round() as u8);
            out.push((a * 255.0).round() as u8);
        }
    }

    // All-zero AND mask (32-bit alpha channel handles transparency).
    out.resize(out.len() + and_bytes, 0);
    out
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn blend(dst: (f32, f32, f32, f32), src: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let out_a = src.3 + dst.3 * (1.0 - src.3);
    if out_a <= 1e-5 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let r = (src.0 * src.3 + dst.0 * dst.3 * (1.0 - src.3)) / out_a;
    let g = (src.1 * src.3 + dst.1 * dst.3 * (1.0 - src.3)) / out_a;
    let b = (src.2 * src.3 + dst.2 * dst.3 * (1.0 - src.3)) / out_a;
    (r, g, b, out_a)
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

fn flame_sdf(x: f32, y: f32) -> f32 {
    // Lower ember bulb.
    let bx = x / 0.49;
    let by = (y - 0.19) / 0.46;
    let bulb = ((bx * bx + by * by).sqrt() - 1.0) * 0.46;

    // Main rising S-curved flame tongue.
    let t = ((0.22 - y) / 0.90).clamp(0.0, 1.0);
    let center_x = 0.055 * (t * std::f32::consts::PI).sin() - 0.03 * t;
    let half_w = lerp(0.42, 0.02, t.powf(0.82));
    let upper = if y > -0.70 && y < 0.26 {
        (x - center_x).abs() - half_w
    } else {
        let dy = if y <= -0.70 { -0.70 - y } else { y - 0.26 };
        let dx = ((x - center_x).abs() - half_w).max(0.0);
        (dx * dx + dy * dy).sqrt()
    };

    // Subtle secondary side flame lick on upper-left.
    let lx = x + 0.30;
    let ly = y + 0.08;
    let l_dist = ((lx * 1.45).powi(2) + (ly * 0.95).powi(2)).sqrt() - 0.23;

    let d = smin(bulb, upper, 0.16);
    smin(d, l_dist, 0.10)
}

fn sample_logo(x: f32, y: f32) -> (f32, f32, f32, f32) {
    // Dark glass squircle badge: |x|^3.8 + |y|^3.8 <= 0.88^3.8.
    let r_sq = (x.abs().powf(3.8) + y.abs().powf(3.8)).powf(1.0 / 3.8);
    if r_sq > 0.89 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    let bg_t = ((y + 0.88) / 1.76).clamp(0.0, 1.0);
    let mut col = (
        lerp(0.086, 0.039, bg_t), // #161A26 -> #0A0C13
        lerp(0.102, 0.047, bg_t),
        lerp(0.149, 0.075, bg_t),
        1.0,
    );

    // Subtle top glass sheen inside badge.
    if y < -0.10 {
        let sheen = ((-0.10 - y) / 0.78).powf(1.8) * 0.18;
        col = blend(col, (1.0, 1.0, 1.0, sheen));
    }

    // Soft warm radial ember glow behind the flame.
    let glow_d = ((x * x) + ((y - 0.08) * (y - 0.08))).sqrt();
    let glow = (1.0 - (glow_d / 0.82)).clamp(0.0, 1.0).powf(2.2) * 0.42;
    col = blend(col, (1.0, 0.34, 0.08, glow));

    // Specular glass border rim along squircle perimeter.
    if r_sq > 0.835 {
        let rim_t = ((y + 0.88) / 1.76).clamp(0.0, 1.0);
        let rim_a = lerp(0.58, 0.14, rim_t);
        col = blend(col, (1.0, 0.96, 0.92, rim_a));
    }

    // Stylized Fire emblem: #E01F28 (base) -> #FF7315 (mid) -> #FFF066 (tip).
    let fd = flame_sdf(x, y);
    if fd < 0.0 {
        let ft = ((0.64 - y) / 1.32).clamp(0.0, 1.0);
        let (fr, fg, fb) = if ft < 0.50 {
            let k = ft * 2.0;
            (lerp(0.878, 1.0, k), lerp(0.122, 0.451, k), lerp(0.157, 0.082, k))
        } else {
            let k = (ft - 0.50) * 2.0;
            (lerp(1.0, 1.0, k), lerp(0.451, 0.941, k), lerp(0.082, 0.400, k))
        };
        col = blend(col, (fr, fg, fb, 1.0));

        // Inner bright gold core.
        let cd = (((x / 0.27).powi(2)) + (((y - 0.20) / 0.30).powi(2))).sqrt();
        if cd < 1.0 {
            let ca = (1.0 - cd).powf(1.4) * 0.65;
            col = blend(col, (1.0, 0.97, 0.72, ca));
        }
    }

    // Bold centered X inside the heart of the flame (dark halo + gleaming white core).
    let cy_x = 0.16_f32;
    let arm = 0.23_f32;
    let d1 = seg_dist(x, y, -arm, cy_x - arm, arm, cy_x + arm);
    let d2 = seg_dist(x, y, arm, cy_x - arm, -arm, cy_x + arm);
    let xd = d1.min(d2);
    if xd < 0.115 {
        col = blend(col, (0.14, 0.03, 0.03, 0.90));
    }
    if xd < 0.068 {
        col = blend(col, (1.0, 0.992, 0.973, 1.0)); // #FFFDF8
    }

    col
}
