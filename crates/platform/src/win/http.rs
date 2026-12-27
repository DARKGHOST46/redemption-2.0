//! Minimal native TLS HTTPS GET client via Windows `WinHTTP` (zero OpenSSL/rustls bloat).
//!
//! Strictly refuses non-`https://` URLs and enforces response byte caps.

use crate::PlatformError;
use std::ffi::c_void;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows_core::{HSTRING, w};

struct HttpHandle(*mut c_void);

impl Drop for HttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Parses `https://host[:port]/path...` into `(host, port, path)`.
fn parse_https_url(url: &str) -> Result<(&str, u16, &str), PlatformError> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| PlatformError::Other("only https:// URLs are permitted".to_string()))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') => {
            let port = p
                .parse::<u16>()
                .map_err(|_| PlatformError::Other("invalid URL port".to_string()))?;
            (h, port)
        }
        _ => (authority, 443),
    };
    if host.is_empty() {
        return Err(PlatformError::Other("empty HTTPS host".to_string()));
    }
    Ok((host, port, path))
}

/// Performs a TLS-verified HTTPS GET request bounded to `max_bytes`.
pub fn https_get(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    let (host, port, path) = parse_https_url(url)?;
    let session = HttpHandle(unsafe {
        WinHttpOpen(
            w!("VelvetShell/0.1"),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            None,
            None,
            0,
        )
    });
    if session.0.is_null() {
        return Err(PlatformError::Other("WinHttpOpen failed".to_string()));
    }
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 5_000, 5_000, 5_000, 8_000);
    }

    let host_w = HSTRING::from(host);
    let conn = HttpHandle(unsafe { WinHttpConnect(session.0, &host_w, port, 0) });
    if conn.0.is_null() {
        return Err(PlatformError::Other("WinHttpConnect failed".to_string()));
    }

    let path_w = HSTRING::from(path);
    let req = HttpHandle(unsafe {
        WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &path_w,
            None,
            None,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if req.0.is_null() {
        return Err(PlatformError::Other("WinHttpOpenRequest failed".to_string()));
    }

    unsafe { WinHttpSendRequest(req.0, None, None, 0, 0, 0) }
        .map_err(|e| PlatformError::Other(format!("WinHttpSendRequest: {e}")))?;
    unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }
        .map_err(|e| PlatformError::Other(format!("WinHttpReceiveResponse: {e}")))?;

    let mut status = 0u32;
    let mut status_len = size_of::<u32>() as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&mut status as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
    };
    if ok.is_err() || !(200..300).contains(&status) {
        return Err(PlatformError::Other(format!(
            "HTTPS request returned HTTP {status}"
        )));
    }

    let mut body = Vec::new();
    loop {
        let mut avail = 0u32;
        unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }
            .map_err(|e| PlatformError::Other(format!("WinHttpQueryDataAvailable: {e}")))?;
        if avail == 0 {
            break;
        }
        let chunk_len = (avail as usize).min(64 * 1024);
        if body.len().saturating_add(chunk_len) > max_bytes {
            return Err(PlatformError::Other(
                "HTTPS response exceeded byte limit".to_string(),
            ));
        }
        let mut chunk = vec![0u8; chunk_len];
        let mut read = 0u32;
        unsafe { WinHttpReadData(req.0, chunk.as_mut_ptr().cast(), chunk_len as u32, &mut read) }
            .map_err(|e| PlatformError::Other(format!("WinHttpReadData: {e}")))?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read as usize]);
    }
    Ok(body)
}

/// Performs a loopback-only (`127.0.0.1`) HTTP POST request for the isolated local AI explainer.
///
/// Explicitly binds to `127.0.0.1` so this helper can never reach external hosts or LAN devices.
pub fn http_post_loopback(
    port: u16,
    path: &str,
    json_body: &[u8],
    max_bytes: usize,
) -> Result<Vec<u8>, PlatformError> {
    if !path.starts_with('/') {
        return Err(PlatformError::Other(
            "loopback path must start with '/'".to_string(),
        ));
    }
    let session = HttpHandle(unsafe {
        WinHttpOpen(
            w!("RedemptionLocalAssistant/2.0"),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            None,
            None,
            0,
        )
    });
    if session.0.is_null() {
        return Err(PlatformError::Other("WinHttpOpen failed".to_string()));
    }
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 1_500, 1_500, 5_000, 25_000);
    }

    let conn = HttpHandle(unsafe { WinHttpConnect(session.0, w!("127.0.0.1"), port, 0) });
    if conn.0.is_null() {
        return Err(PlatformError::Other("WinHttpConnect loopback failed".to_string()));
    }

    let path_w = HSTRING::from(path);
    let req = HttpHandle(unsafe {
        WinHttpOpenRequest(
            conn.0,
            w!("POST"),
            &path_w,
            None,
            None,
            std::ptr::null(),
            WINHTTP_OPEN_REQUEST_FLAGS(0),
        )
    });
    if req.0.is_null() {
        return Err(PlatformError::Other("WinHttpOpenRequest failed".to_string()));
    }

    let headers_vec: Vec<u16> = "Content-Type: application/json\r\n".encode_utf16().collect();
    let body_len = u32::try_from(json_body.len())
        .map_err(|_| PlatformError::Other("loopback body too large".to_string()))?;
    unsafe {
        WinHttpSendRequest(
            req.0,
            Some(&headers_vec),
            Some(json_body.as_ptr().cast()),
            body_len,
            body_len,
            0,
        )
    }
    .map_err(|e| PlatformError::Other(format!("WinHttpSendRequest: {e}")))?;
    unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }
        .map_err(|e| PlatformError::Other(format!("WinHttpReceiveResponse: {e}")))?;

    let mut status = 0u32;
    let mut status_len = size_of::<u32>() as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&mut status as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
    };
    if ok.is_err() || !(200..300).contains(&status) {
        return Err(PlatformError::Other(format!(
            "loopback HTTP request returned HTTP {status}"
        )));
    }

    read_bounded_body(&req, max_bytes)
}

/// Performs a loopback-only (`127.0.0.1`) HTTP GET health probe.
pub fn http_get_loopback(port: u16, path: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    if !path.starts_with('/') {
        return Err(PlatformError::Other(
            "loopback path must start with '/'".to_string(),
        ));
    }
    let session = HttpHandle(unsafe {
        WinHttpOpen(
            w!("RedemptionLocalAssistant/2.0"),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            None,
            None,
            0,
        )
    });
    if session.0.is_null() {
        return Err(PlatformError::Other("WinHttpOpen failed".to_string()));
    }
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 500, 500, 800, 1_500);
    }
    let conn = HttpHandle(unsafe { WinHttpConnect(session.0, w!("127.0.0.1"), port, 0) });
    if conn.0.is_null() {
        return Err(PlatformError::Other("WinHttpConnect loopback failed".to_string()));
    }
    let path_w = HSTRING::from(path);
    let req = HttpHandle(unsafe {
        WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &path_w,
            None,
            None,
            std::ptr::null(),
            WINHTTP_OPEN_REQUEST_FLAGS(0),
        )
    });
    if req.0.is_null() {
        return Err(PlatformError::Other("WinHttpOpenRequest failed".to_string()));
    }
    unsafe { WinHttpSendRequest(req.0, None, None, 0, 0, 0) }
        .map_err(|e| PlatformError::Other(format!("WinHttpSendRequest: {e}")))?;
    unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }
        .map_err(|e| PlatformError::Other(format!("WinHttpReceiveResponse: {e}")))?;
    let mut status = 0u32;
    let mut status_len = size_of::<u32>() as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&mut status as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
    };
    if ok.is_err() || !(200..300).contains(&status) {
        return Err(PlatformError::Other(format!(
            "loopback GET returned HTTP {status}"
        )));
    }
    read_bounded_body(&req, max_bytes)
}

fn read_bounded_body(req: &HttpHandle, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    let mut body = Vec::new();
    loop {
        let mut avail = 0u32;
        unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }
            .map_err(|e| PlatformError::Other(format!("WinHttpQueryDataAvailable: {e}")))?;
        if avail == 0 {
            break;
        }
        let chunk_len = (avail as usize).min(64 * 1024);
        if body.len().saturating_add(chunk_len) > max_bytes {
            return Err(PlatformError::Other(
                "HTTP response exceeded byte limit".to_string(),
            ));
        }
        let mut chunk = vec![0u8; chunk_len];
        let mut read = 0u32;
        unsafe { WinHttpReadData(req.0, chunk.as_mut_ptr().cast(), chunk_len as u32, &mut read) }
            .map_err(|e| PlatformError::Other(format!("WinHttpReadData: {e}")))?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read as usize]);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_https_urls() {
        assert!(parse_https_url("http://example.com/a").is_err());
        assert!(parse_https_url("file:///c:/windows/win.ini").is_err());
        assert_eq!(
            parse_https_url("https://api.open-meteo.com/v1/forecast?x=1").unwrap(),
            ("api.open-meteo.com", 443, "/v1/forecast?x=1")
        );
    }
}
