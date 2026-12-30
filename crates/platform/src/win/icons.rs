//! Native Windows software icon extraction into premultiplied 32x32 BGRA bitmaps.
//!
//! Uses documented Win32 `SHGetFileInfoW`, `WM_GETICON`, `GetClassLongPtrW`, and `GetDIBits` APIs
//! with explicit RAII cleanup of every GDI handle and `HICON`.

use std::path::{Path, PathBuf};
use velvet_core::models::IconBitmap;
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    GetDIBits, HBITMAP,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW,
    SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW, SIGDN_FILESYSPATH, SIIGBF_BIGGERSIZEOK, SIIGBF_RESIZETOFIT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, GetIconInfo, HICON, ICON_BIG, ICON_SMALL,
    ICONINFO, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
};
use windows_core::{HSTRING, w};

const ICON_SIZE: i32 = 32;
const AVATAR_SIZE: i32 = 64;

/// Extracts a `32×32` premultiplied BGRA bitmap for a running window or executable path.
pub fn extract_window_icon(hwnd_id: u64, exe_path: Option<&str>) -> Option<IconBitmap> {
    if let Some(path) = exe_path
        && !path.trim().is_empty()
    {
        let mut sfi = SHFILEINFOW::default();
        let path_w = HSTRING::from(path);
        let res = unsafe {
            SHGetFileInfoW(
                &path_w,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut sfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if res != 0 && !sfi.hIcon.is_invalid() {
            let bmp = hicon_to_premul_bgra(sfi.hIcon);
            unsafe {
                let _ = DestroyIcon(sfi.hIcon);
            }
            if bmp.is_some() {
                return bmp;
            }
        }
    }

    if hwnd_id != 0 {
        let hwnd = HWND(hwnd_id as usize as *mut _);
        let mut icon = HICON::default();
        for kind in [ICON_BIG, ICON_SMALL] {
            let mut result = 0usize;
            let sent = unsafe {
                SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    WPARAM(kind as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    40,
                    Some(&mut result),
                )
            };
            if sent.0 != 0 && result != 0 {
                icon = HICON(result as *mut _);
                break;
            }
        }
        if icon.is_invalid() {
            let cls = unsafe { GetClassLongPtrW(hwnd, GCLP_HICON) };
            let ptr = if cls != 0 {
                cls
            } else {
                unsafe { GetClassLongPtrW(hwnd, GCLP_HICONSM) }
            };
            if ptr != 0 {
                icon = HICON(ptr as *mut _);
            }
        }
        if !icon.is_invalid() {
            return hicon_to_premul_bgra(icon);
        }
    }
    None
}

/// Extracts a `32×32` premultiplied BGRA icon for either a `shell:AppsFolder\<AUMID>` Store/Windows
/// app or a local `.lnk`/`.exe` path.
pub fn extract_shell_app_icon(launch_target: &str) -> Option<IconBitmap> {
    let trimmed = launch_target.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with(r"shell:AppsFolder\") {
        let _com = crate::win::ComGuard::init_sta().ok()?;
        let path_w = HSTRING::from(trimmed);
        let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&path_w, None).ok()? };
        let hbmp = unsafe {
            factory
                .GetImage(
                    SIZE {
                        cx: ICON_SIZE,
                        cy: ICON_SIZE,
                    },
                    SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK,
                )
                .ok()?
        };
        let bmp = hbitmap_to_premul_bgra(hbmp, None, ICON_SIZE);
        unsafe {
            let _ = DeleteObject(hbmp.into());
        }
        return bmp;
    }
    extract_window_icon(0, Some(trimmed))
}

/// Loads a user-selected avatar image (`.png`, `.jpg`, `.jpeg`, `.webp`, `.bmp`, `.gif`, `.ico`)
/// into a `64×64` premultiplied BGRA bitmap via Windows Shell WIC codecs.
pub fn load_avatar_bitmap(path: &Path) -> Option<IconBitmap> {
    if !path.is_file() {
        return None;
    }
    let _com = crate::win::ComGuard::init_sta().ok()?;
    let path_w = HSTRING::from(path.as_os_str());
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&path_w, None).ok()? };
    let hbmp = unsafe {
        factory
            .GetImage(
                SIZE {
                    cx: AVATAR_SIZE,
                    cy: AVATAR_SIZE,
                },
                SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK,
            )
            .ok()?
    };
    let bmp = hbitmap_to_premul_bgra(hbmp, None, AVATAR_SIZE);
    unsafe {
        let _ = DeleteObject(hbmp.into());
    }
    bmp
}

/// Opens the native Windows image file picker (`IFileOpenDialog`) for customizing the profile avatar.
pub fn pick_image_file() -> Option<PathBuf> {
    let _com = crate::win::ComGuard::init_sta().ok()?;
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()? };
    let filter = [COMDLG_FILTERSPEC {
        pszName: w!("Images"),
        pszSpec: w!("*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.ico"),
    }];
    unsafe {
        let _ = dialog.SetTitle(w!("Choose Profile Picture — Redemption 3.0"));
        let _ = dialog.SetFileTypes(&filter);
        dialog.Show(None).ok()?;
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        s.map(PathBuf::from)
    }
}

/// Returns the current Windows user name fallback when no custom display name is configured.
pub fn default_user_name() -> String {
    std::env::var("USERNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "User".to_string())
}

fn hbitmap_to_premul_bgra(hbmp: HBITMAP, mask: Option<HBITMAP>, size: i32) -> Option<IconBitmap> {
    if hbmp.is_invalid() {
        return None;
    }
    let hdc = unsafe { CreateCompatibleDC(None) };
    if hdc.is_invalid() {
        return None;
    }

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let byte_len = (size * size * 4) as usize;
    let mut pixels = vec![0u8; byte_len];
    let rows = unsafe {
        GetDIBits(
            hdc,
            hbmp,
            0,
            size as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if rows <= 0 {
        unsafe {
            let _ = DeleteDC(hdc);
        }
        return None;
    }

    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    if !has_alpha {
        if let Some(hmask) = mask
            && !hmask.is_invalid()
        {
            let mut mask_buf = vec![0u8; byte_len];
            let mrows = unsafe {
                GetDIBits(
                    hdc,
                    hmask,
                    0,
                    size as u32,
                    Some(mask_buf.as_mut_ptr().cast()),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            };
            if mrows > 0 {
                for (px, mp) in pixels
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(mask_buf.as_chunks::<4>().0.iter())
                {
                    px[3] = if mp[0] == 0 { 255 } else { 0 };
                }
            }
        } else {
            for px in pixels.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
    }
    unsafe {
        let _ = DeleteDC(hdc);
    }

    // Convert straight BGRA to premultiplied BGRA for Direct2D.
    let mut any_visible = false;
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3] as u16;
        if a > 0 {
            any_visible = true;
        }
        px[0] = ((px[0] as u16 * a) / 255) as u8;
        px[1] = ((px[1] as u16 * a) / 255) as u8;
        px[2] = ((px[2] as u16 * a) / 255) as u8;
    }
    if !any_visible {
        return None;
    }

    Some(IconBitmap {
        width: size as u32,
        height: size as u32,
        premul_bgra: pixels,
    })
}

fn hicon_to_premul_bgra(hicon: HICON) -> Option<IconBitmap> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(hicon, &mut info).ok()? };
    let mask = (!info.hbmMask.is_invalid()).then_some(info.hbmMask);
    let result = hbitmap_to_premul_bgra(info.hbmColor, mask, ICON_SIZE);
    unsafe {
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor.into());
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask.into());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_windows_explorer_icon_cleanly() {
        let icon = extract_window_icon(0, Some(r"C:\Windows\explorer.exe"))
            .expect("explorer.exe should expose a shell icon");
        assert_eq!(icon.width, 32);
        assert_eq!(icon.height, 32);
        assert_eq!(icon.premul_bgra.len(), 32 * 32 * 4);
        assert!(icon.premul_bgra.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }
}
