//! Native Windows power actions (**Turn Off**, **Restart**, **Hibernate**) using documented
//! `ExitWindowsEx`, `AdjustTokenPrivileges(SeShutdownPrivilege)`, `IsPwrHibernateAllowed`, and
//! `SetSuspendState` APIs. Always restores Explorer's native taskbar before power transition.

use crate::PlatformError;
use crate::win::{OwnedHandle, restore_explorer_taskbar};
use velvet_core::models::PowerAction;
use windows::Win32::Foundation::{HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::{IsPwrHibernateAllowed, SetSuspendState};
use windows::Win32::System::Shutdown::{
    EWX_POWEROFF, EWX_REBOOT, ExitWindowsEx, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_APPLICATION,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn enable_shutdown_privilege() -> Result<(), PlatformError> {
    let mut raw_token = HANDLE::default();
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut raw_token,
        )
    }
    .map_err(|e| PlatformError::Other(format!("OpenProcessToken: {e}")))?;
    let token = OwnedHandle(raw_token);

    let mut luid = LUID::default();
    unsafe { LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid) }
        .map_err(|e| PlatformError::Other(format!("LookupPrivilegeValueW: {e}")))?;

    let tp = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    unsafe { AdjustTokenPrivileges(token.0, false, Some(&tp), 0, None, None) }
        .map_err(|e| PlatformError::Other(format!("AdjustTokenPrivileges: {e}")))
}

/// Returns `true` when Windows reports hibernation is supported and enabled on this machine.
pub fn is_hibernate_supported() -> bool {
    unsafe { IsPwrHibernateAllowed() }
}

/// Executes a user-confirmed Windows power transition cleanly.
pub fn execute_power_action(action: PowerAction) -> Result<(), PlatformError> {
    restore_explorer_taskbar();
    enable_shutdown_privilege()?;

    match action {
        PowerAction::Shutdown => unsafe {
            ExitWindowsEx(
                EWX_POWEROFF,
                SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_FLAG_PLANNED,
            )
        }
        .map_err(|e| PlatformError::Other(format!("ExitWindowsEx(shutdown): {e}"))),
        PowerAction::Restart => unsafe {
            ExitWindowsEx(
                EWX_REBOOT,
                SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_FLAG_PLANNED,
            )
        }
        .map_err(|e| PlatformError::Other(format!("ExitWindowsEx(restart): {e}"))),
        PowerAction::Hibernate => {
            if !is_hibernate_supported() {
                return Err(PlatformError::Other(
                    "Hibernate is disabled in Windows power settings".to_string(),
                ));
            }
            if unsafe { SetSuspendState(true, false, false) } {
                Ok(())
            } else {
                Err(PlatformError::Other(
                    "SetSuspendState(hibernate) failed".to_string(),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hibernate_capability_probe_does_not_panic() {
        let _supported: bool = is_hibernate_supported();
    }
}
