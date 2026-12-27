//! Windows-compliant file listing and `IFileOperation` COM shell execution.

use crate::PlatformError;
use crate::win::{ComGuard, utf16_to_string};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use velvet_core::models::{DriveInfo, DriveKind, FileEntry, FileOpKind};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IShellItem, SHCreateItemFromParsingName,
};
use windows_core::HSTRING;

/// Safely removes stale unlocked top-level files (>24h old, max 500 per call) from `%LOCALAPPDATA%\Temp`.
/// Never deletes directories, never kills processes, and silently skips files currently in use.
pub fn optimize_safe_temp() -> (usize, u64) {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return (0, 0);
    };
    let temp_dir = PathBuf::from(local).join("Temp");
    let Ok(read) = fs::read_dir(&temp_dir) else {
        return (0, 0);
    };
    let cutoff = std::time::Duration::from_secs(24 * 3600);
    let now = std::time::SystemTime::now();
    let mut removed = 0usize;
    let mut freed = 0u64;
    for entry in read.flatten().take(500) {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let is_stale = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age >= cutoff);
        if !is_stale {
            continue;
        }
        let size = meta.len();
        if fs::remove_file(entry.path()).is_ok() {
            removed += 1;
            freed = freed.saturating_add(size);
        }
    }
    (removed, freed)
}

pub(crate) fn list_drives() -> Result<Vec<DriveInfo>, PlatformError> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for idx in 0..26u32 {
        if (mask & (1 << idx)) == 0 {
            continue;
        }
        let ch = (b'A' + idx as u8) as char;
        let root_str = format!(r"{ch}:\");
        let root_w = HSTRING::from(&root_str);
        let kind = match unsafe { GetDriveTypeW(&root_w) } {
            2 => DriveKind::Removable,
            3 => DriveKind::Fixed,
            4 => DriveKind::Network,
            5 => DriveKind::Optical,
            _ => DriveKind::Other,
        };
        if kind == DriveKind::Other {
            continue;
        }

        let mut vol_buf = [0u16; 260];
        let vol_ok = unsafe { GetVolumeInformationW(&root_w, Some(&mut vol_buf), None, None, None, None) };
        let label = if vol_ok.is_ok() {
            let parsed = utf16_to_string(&vol_buf).trim().to_string();
            if parsed.is_empty() {
                default_drive_label(kind).to_string()
            } else {
                parsed
            }
        } else {
            default_drive_label(kind).to_string()
        };

        let mut total_bytes = 0u64;
        let mut free_bytes = 0u64;
        let _ = unsafe { GetDiskFreeSpaceExW(&root_w, None, Some(&mut total_bytes), Some(&mut free_bytes)) };

        out.push(DriveInfo {
            root: PathBuf::from(root_str),
            letter: ch.to_string(),
            label,
            kind,
            total_bytes,
            free_bytes,
        });
    }
    Ok(out)
}

fn default_drive_label(kind: DriveKind) -> &'static str {
    match kind {
        DriveKind::Fixed => "Local Disk",
        DriveKind::Removable => "Removable Disk",
        DriveKind::Network => "Network Drive",
        DriveKind::Optical => "Optical Drive",
        DriveKind::Other => "Drive",
    }
}

pub(crate) fn list_directory(dir: &Path) -> Result<Vec<FileEntry>, PlatformError> {
    let read =
        fs::read_dir(dir).map_err(|e| PlatformError::Other(format!("read_dir {}: {e}", dir.display())))?;
    let mut entries = Vec::new();
    for item in read {
        let Ok(entry) = item else { continue };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let hidden = (meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0) != 0;
        let modified_unix = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64);
        entries.push(FileEntry {
            path,
            name,
            is_dir,
            size_bytes: if is_dir { 0 } else { meta.len() },
            modified_unix,
            hidden,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    Ok(entries)
}

/// Converts a path into an absolute form without the `\\?\` verbatim drive prefix that breaks Shell COM APIs.
fn normalize_shell_path(path: &Path) -> Result<PathBuf, PlatformError> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| PlatformError::Other(e.to_string()))?
            .join(path)
    };
    let s = abs.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        let bytes = stripped.as_bytes();
        if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Ok(PathBuf::from(stripped));
        }
    }
    Ok(abs)
}

fn shell_item(path: &Path) -> Result<IShellItem, PlatformError> {
    let norm = normalize_shell_path(path)?;
    let wide = HSTRING::from(norm.as_os_str());
    unsafe { SHCreateItemFromParsingName(&wide, None) }
        .map_err(|e| PlatformError::NotFound(format!("{}: {e}", norm.display())))
}

pub(crate) fn execute_file_op(
    kind: FileOpKind,
    sources: &[PathBuf],
    destination: Option<&Path>,
    silent: bool,
) -> Result<(), PlatformError> {
    if sources.is_empty() {
        return Err(PlatformError::Other("no source paths provided".to_string()));
    }
    let _com = ComGuard::init_sta()?;
    let op: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }
        .map_err(|e| PlatformError::Other(format!("CoCreateInstance(IFileOperation) failed: {e}")))?;

    let mut flags = FOF_ALLOWUNDO;
    if kind == FileOpKind::Trash {
        flags |= FOFX_RECYCLEONDELETE;
    }
    if silent {
        flags |= FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI;
    }
    unsafe { op.SetOperationFlags(flags) }
        .map_err(|e| PlatformError::Other(format!("SetOperationFlags failed: {e}")))?;

    match kind {
        FileOpKind::Copy | FileOpKind::Move => {
            let dest_path = destination
                .ok_or_else(|| PlatformError::Other("destination directory required".to_string()))?;
            let dest_item = shell_item(dest_path)?;
            for src in sources {
                let src_item = shell_item(src)?;
                let res = unsafe {
                    if kind == FileOpKind::Copy {
                        op.CopyItem(&src_item, &dest_item, None, None)
                    } else {
                        op.MoveItem(&src_item, &dest_item, None, None)
                    }
                };
                res.map_err(|e| PlatformError::Other(format!("queue {kind:?} failed: {e}")))?;
            }
        }
        FileOpKind::Rename => {
            let dest_path =
                destination.ok_or_else(|| PlatformError::Other("destination name required".to_string()))?;
            let new_name = dest_path
                .file_name()
                .ok_or_else(|| PlatformError::Other("destination missing file name".to_string()))?;
            let src_item = shell_item(&sources[0])?;
            let new_name_w = HSTRING::from(new_name);
            unsafe { op.RenameItem(&src_item, &new_name_w, None) }
                .map_err(|e| PlatformError::Other(format!("RenameItem failed: {e}")))?;
        }
        FileOpKind::Trash | FileOpKind::DeletePermanent => {
            for src in sources {
                let src_item = shell_item(src)?;
                unsafe { op.DeleteItem(&src_item, None) }
                    .map_err(|e| PlatformError::Other(format!("DeleteItem failed: {e}")))?;
            }
        }
    }

    unsafe { op.PerformOperations() }
        .map_err(|e| PlatformError::Other(format!("PerformOperations failed: {e}")))
}
