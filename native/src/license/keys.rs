use super::{Fail, Result, error, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Security::Cryptography::*;
use zeroize::Zeroizing;

struct Handle(usize);
impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                NCryptFreeObject(self.0);
            }
        }
    }
}
pub struct Account {
    key: Handle,
    _provider: Handle,
}
impl Account {
    pub fn open() -> Result<Self> {
        unsafe {
            let mut p = Handle(0);
            let mut key = Handle(0);
            let name = wide("GameDock.Theme.Activation.2");
            if NCryptOpenStorageProvider(&mut p.0, MS_KEY_STORAGE_PROVIDER, 0) != 0 {
                return error(Fail::Key);
            }
            let open = NCryptOpenKey(p.0, &mut key.0, name.as_ptr(), 0, NCRYPT_SILENT_FLAG);
            if open != 0 {
                // Never replace an existing key. Only create when the user container is absent.
                if !matches!(open as u32, 0x80090016 | 0x80090011) {
                    return error(Fail::Key);
                }
                key = Self::create(p.0, name.as_ptr())?;
            }
            Ok(Self { key, _provider: p })
        }
    }
    #[cfg(test)]
    pub fn ephemeral() -> Result<Self> {
        let mut p = Handle(0);
        if unsafe { NCryptOpenStorageProvider(&mut p.0, MS_KEY_STORAGE_PROVIDER, 0) } != 0 {
            return error(Fail::Key);
        }
        Ok(Self {
            key: Self::create(p.0, null())?,
            _provider: p,
        })
    }
    fn create(p: usize, name: *const u16) -> Result<Handle> {
        let mut k = Handle(0);
        unsafe {
            if NCryptCreatePersistedKey(p, &mut k.0, NCRYPT_RSA_ALGORITHM, name, 0, 0) != 0 {
                return error(Fail::Key);
            }
            for (property, value) in [
                (NCRYPT_LENGTH_PROPERTY, 3072u32),
                (NCRYPT_KEY_USAGE_PROPERTY, NCRYPT_ALLOW_DECRYPT_FLAG),
                (NCRYPT_EXPORT_POLICY_PROPERTY, 0u32),
            ] {
                if NCryptSetProperty(k.0, property, value.to_le_bytes().as_ptr(), 4, 0) != 0 {
                    return error(Fail::Key);
                }
            }
            if NCryptFinalizeKey(k.0, NCRYPT_SILENT_FLAG) != 0 {
                return error(Fail::Key);
            }
        }
        Ok(k)
    }
    pub fn modulus(&self) -> Result<String> {
        use std::fmt::Write;
        let mut out = [0u8; 512];
        let mut size = 0;
        if unsafe {
            NCryptExportKey(
                self.key.0,
                0,
                BCRYPT_RSAPUBLIC_BLOB,
                null(),
                out.as_mut_ptr(),
                512,
                &mut size,
                0,
            )
        } != 0
            || size != 411
            || &out[..4] != b"RSA1"
            || out[24..27] != [1, 0, 1]
            || out[27] < 128
            || out[410] & 1 == 0
        {
            return error(Fail::Key);
        }
        let mut text = String::with_capacity(768);
        for byte in &out[27..411] {
            write!(text, "{byte:02x}").unwrap()
        }
        Ok(text)
    }
    pub fn open_message(&self, hex: &str, expected: usize) -> Result<Zeroizing<Vec<u8>>> {
        if hex.len() != 768 || !hex.is_ascii() {
            return error(Fail::Key);
        }
        let mut wrapped = [0u8; 384];
        for (i, b) in wrapped.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| Fail::Key)?;
        }
        let info = BCRYPT_OAEP_PADDING_INFO {
            pszAlgId: BCRYPT_SHA256_ALGORITHM,
            pbLabel: null_mut(),
            cbLabel: 0,
        };
        let mut size = 0;
        let mut output = Zeroizing::new(vec![0u8; 384]);
        if unsafe {
            NCryptDecrypt(
                self.key.0,
                wrapped.as_ptr(),
                384,
                (&info as *const BCRYPT_OAEP_PADDING_INFO).cast(),
                output.as_mut_ptr(),
                384,
                &mut size,
                NCRYPT_PAD_OAEP_FLAG | NCRYPT_SILENT_FLAG,
            )
        } != 0
            || size as usize != expected
        {
            return error(Fail::Key);
        }
        output.truncate(expected);
        Ok(output)
    }
}
