//! Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) encryption-at-rest wrapper.

use crate::PlatformError;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

const ENTROPY: &[u8] = b"velvet-shell-dpapi-v1";

struct LocalBlob(CRYPT_INTEGER_BLOB);

impl LocalBlob {
    fn as_slice(&self) -> &[u8] {
        if self.0.pbData.is_null() || self.0.cbData == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) }
        }
    }
}

impl Drop for LocalBlob {
    fn drop(&mut self) {
        if !self.0.pbData.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0.pbData.cast())));
            }
        }
    }
}

fn input_blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB, PlatformError> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| PlatformError::Other("DPAPI payload exceeds u32 length".to_string()))?;
    Ok(CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

pub(crate) fn protect_bytes(plaintext: &[u8]) -> Result<Vec<u8>, PlatformError> {
    let in_blob = input_blob(plaintext)?;
    let entropy = input_blob(ENTROPY)?;
    let mut out = LocalBlob(CRYPT_INTEGER_BLOB::default());

    unsafe {
        CryptProtectData(
            &in_blob,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out.0,
        )
    }
    .map_err(|e| PlatformError::Other(format!("CryptProtectData failed: {e}")))?;

    Ok(out.as_slice().to_vec())
}

pub(crate) fn unprotect_bytes(ciphertext: &[u8]) -> Result<Vec<u8>, PlatformError> {
    let in_blob = input_blob(ciphertext)?;
    let entropy = input_blob(ENTROPY)?;
    let mut out = LocalBlob(CRYPT_INTEGER_BLOB::default());

    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out.0,
        )
    }
    .map_err(|e| PlatformError::Other(format!("CryptUnprotectData failed: {e}")))?;

    Ok(out.as_slice().to_vec())
}
