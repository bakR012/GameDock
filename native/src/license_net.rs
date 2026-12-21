//! Shared transport. Only a unit test build can use the local test service.
use sha2::{Digest, Sha256};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HANDLE, LocalFree},
    Networking::WinHttp::*,
    Security::Cryptography::*,
};
pub fn hex(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(data.len() * 2);
    for x in data {
        write!(s, "{x:02x}").unwrap()
    }
    s
}
pub fn hash(data: impl AsRef<[u8]>) -> String {
    hex(&Sha256::digest(data))
}
pub fn canonical(code: &str) -> String {
    code.chars()
        .filter(|c| *c != '-' && !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}
pub fn digest(code: &str) -> String {
    hash(format!("GameDock/license/2:{}", canonical(code)))
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn wide(v: &str) -> Vec<u16> {
    v.encode_utf16().chain([0]).collect()
}
pub fn secure(bytes: &[u8], save: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if save {
            CryptProtectData(
                &input,
                null(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return None;
        }
        let blob = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let data = blob.to_vec();
        zeroize::Zeroize::zeroize(blob);
        LocalFree(out.pbData.cast());
        Some(data)
    }
}

struct Http(HANDLE);
impl Drop for Http {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub fn post(path: &str, payload: &str) -> Option<(u32, Vec<u8>)> {
    let (host, port, secure) = if cfg!(test) {
        ("127.0.0.1", 8794, false)
    } else {
        ("gamedock-licenses.bakrgsss.chatgpt.site", 443, true)
    };
    unsafe {
        let access = if secure {
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
        } else {
            WINHTTP_ACCESS_TYPE_NO_PROXY
        };
        let s = Http(WinHttpOpen(
            wide("GameDock/1.14.3").as_ptr(),
            access,
            null(),
            null(),
            0,
        ));
        if s.0.is_null() || WinHttpSetTimeouts(s.0, 5000, 7000, 9000, 12000) == 0 {
            return None;
        }
        let c = Http(WinHttpConnect(s.0, wide(host).as_ptr(), port, 0));
        if c.0.is_null() {
            return None;
        }

        let r = Http(WinHttpOpenRequest(
            c.0,
            wide("POST").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ));
        let mut policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        let len = payload.len() as u32;
        if r.0.is_null()||WinHttpSetOption(r.0,WINHTTP_OPTION_REDIRECT_POLICY,(&mut policy as *mut u32).cast(),4)==0
                ||WinHttpSendRequest(r.0,wide("Content-Type: application/json\r\nAccept: application/json\r\nCache-Control: no-store\r\n").as_ptr(),u32::MAX,
                    payload.as_ptr().cast(),len,len,0)==0||WinHttpReceiveResponse(r.0,null_mut())==0{return None}
        let mut status = 0u32;
        if WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4,
            null_mut(),
        ) == 0
        {
            return None;
        }

        if status != 200 {
            return Some((status, vec![]));
        }
        let mut buf = [0u8; 8192];
        let mut result = Vec::new();
        loop {
            let mut read = 0;
            if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), 8192, &mut read) == 0
                || result.len() + read as usize > 2_000_000
            {
                return None;
            }
            if read == 0 {
                break;
            }
            result.extend_from_slice(&buf[..read as usize]);
        }

        Some((status, result))
    }
}
