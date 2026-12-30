#![forbid(unsafe_code)]
//! Build script generating the Redemption 3.0 multi-resolution Option A Squircle Azure Mini-Door `.ico`
//! and Windows VERSIONINFO resource, linked via `rc.exe` when building on Windows.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ICON_SIZES: &[u32] = &[16, 24, 32, 48, 64, 128, 256];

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
FILEVERSION 3,0,0,0
PRODUCTVERSION 3,0,0,0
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
            VALUE "CompanyName", "Redemption 3.0\0"
            VALUE "FileDescription", "Redemption 3.0 Matte Obsidian Azure Shell\0"
            VALUE "FileVersion", "3.0.0\0"
            VALUE "InternalName", "Redemption\0"
            VALUE "OriginalFilename", "Redemption.exe\0"
            VALUE "ProductName", "Redemption 3.0\0"
            VALUE "ProductVersion", "3.0.0\0"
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

fn point_in_quad(px: f32, py: f32, pts: [(f32, f32); 4]) -> bool {
    let mut sign = 0.0_f32;
    for i in 0..4 {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % 4];
        let cross = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
        if cross.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = cross;
        } else if sign * cross < 0.0 {
            return false;
        }
    }
    true
}

fn quad_edge_dist(px: f32, py: f32, pts: [(f32, f32); 4]) -> f32 {
    let mut d = f32::INFINITY;
    for i in 0..4 {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % 4];
        d = d.min(seg_dist(px, py, ax, ay, bx, by));
    }
    d
}

fn rounded_rect_sdf(x: f32, y: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = x.abs() - (hx - r);
    let qy = y.abs() - (hy - r);
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

fn azure_gradient(t: f32) -> (f32, f32, f32) {
    // #005A9E -> #0078D4 -> #38BDF8 -> #5CC8FF
    let t = t.clamp(0.0, 1.0);
    if t < 0.45 {
        let k = t / 0.45;
        (lerp(0.0, 0.0, k), lerp(0.353, 0.471, k), lerp(0.620, 0.831, k))
    } else if t < 0.78 {
        let k = (t - 0.45) / 0.33;
        (lerp(0.0, 0.220, k), lerp(0.471, 0.741, k), lerp(0.831, 0.973, k))
    } else {
        let k = (t - 0.78) / 0.22;
        (lerp(0.220, 0.361, k), lerp(0.741, 0.784, k), lerp(0.973, 1.0, k))
    }
}

fn sample_logo(x: f32, y: f32) -> (f32, f32, f32, f32) {
    // Option A — Solid Matte Obsidian Squircle badge: |x|^3.8 + |y|^3.8 <= 0.89^3.8.
    let r_sq = (x.abs().powf(3.8) + y.abs().powf(3.8)).powf(1.0 / 3.8);
    if r_sq > 0.89 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    // Solid opaque Matte Obsidian fill (#0F1117) with subtle vertical depth (#131722 -> #0D0F15).
    let bg_t = ((y + 0.89) / 1.78).clamp(0.0, 1.0);
    let mut col = (
        lerp(0.075, 0.051, bg_t),
        lerp(0.090, 0.059, bg_t),
        lerp(0.133, 0.082, bg_t),
        1.0,
    );

    // Subtle deep azure ambient core behind the doorway (executive, restrained).
    let glow_d = ((x * x) + (y * y)).sqrt();
    let glow = (1.0 - (glow_d / 0.78)).clamp(0.0, 1.0).powf(2.4) * 0.20;
    col = blend(col, (0.0, 0.471, 0.831, glow));

    // Crisp reactive azure-blue gradient outline along squircle perimeter.
    if r_sq > 0.815 {
        let diag_t = ((x * 0.55 - y * 0.65) + 0.89) / 1.78;
        let (ar, ag, ab) = azure_gradient(diag_t);
        let alpha = if r_sq > 0.832 { 0.96 } else { 0.45 };
        col = blend(col, (ar, ag, ab, alpha));
    }

    // Outer rectangular mini-door frame (#E8EEF6).
    let frame_sdf = rounded_rect_sdf(x, y, 0.36, 0.46, 0.065);
    if frame_sdf.abs() < 0.044 {
        col = blend(col, (0.910, 0.933, 0.965, 0.97));
    }

    // Slightly ajar inner door leaf angled inward.
    let door_pts = [(-0.24, -0.37), (0.14, -0.27), (0.14, 0.27), (-0.24, 0.37)];
    if point_in_quad(x, y, door_pts) {
        let door_t = ((x + 0.24) / 0.38).clamp(0.0, 1.0);
        let (dr, dg, db) = azure_gradient(door_t * 0.65 + 0.12);
        col = blend(col, (dr, dg, db, 0.38));
    }
    let door_edge = quad_edge_dist(x, y, door_pts);
    if door_edge < 0.036 {
        col = blend(col, (0.220, 0.741, 0.973, 0.98)); // #38BDF8 leading edge
    }

    // Bright cyan handle dot on the ajar door leaf (#5CC8FF).
    let handle_d = ((x - 0.03).powi(2) + y.powi(2)).sqrt();
    if handle_d < 0.056 {
        col = blend(col, (0.361, 0.784, 1.0, 1.0));
    }

    col
}
