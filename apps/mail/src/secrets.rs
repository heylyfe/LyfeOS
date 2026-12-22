//! App passwords live in Windows Credential Manager and nowhere else.
#![cfg_attr(windows, allow(unsafe_code))]

#[cfg(windows)]
mod system {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
    use windows_sys::Win32::Security::Credentials as credentials;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn target(email: &str) -> Vec<u16> {
        wide(&format!("LyfeOS Mail: {email}"))
    }

    pub fn save(email: &str, password: &str) -> Result<(), String> {
        let (mut target, mut user) = (target(email), wide(email));
        let mut secret = password.as_bytes().to_vec();
        let credential = credentials::CREDENTIALW {
            Type: credentials::CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlobSize: secret.len() as u32,
            CredentialBlob: secret.as_mut_ptr(),
            // This PC only: it does not follow a roaming profile.
            Persist: credentials::CRED_PERSIST_LOCAL_MACHINE,
            Comment: null_mut(),
            TargetAlias: null_mut(),
            Attributes: null_mut(),
            ..unsafe { std::mem::zeroed() }
        };
        if unsafe { credentials::CredWriteW(&credential, 0) } == 0 {
            let code = unsafe { GetLastError() };
            return Err(format!(
                "Windows could not keep the password (error {code})"
            ));
        }
        Ok(())
    }

    pub fn load(email: &str) -> Result<String, String> {
        let target = target(email);
        let mut found: *mut credentials::CREDENTIALW = null_mut();
        let kind = credentials::CRED_TYPE_GENERIC;
        if unsafe { credentials::CredReadW(target.as_ptr(), kind, 0, &mut found) } == 0 {
            return Err("The password is missing from Windows Credential Manager".into());
        }
        let secret = unsafe {
            let (start, size) = ((*found).CredentialBlob, (*found).CredentialBlobSize);
            let bytes = if start.is_null() || size == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(start, size as usize).to_vec()
            };
            credentials::CredFree(found as *const _);
            bytes
        };
        String::from_utf8(secret).map_err(|_| "The saved password is damaged".into())
    }

    pub fn forget(email: &str) -> Result<(), String> {
        let target = target(email);
        let kind = credentials::CRED_TYPE_GENERIC;
        if unsafe { credentials::CredDeleteW(target.as_ptr(), kind, 0) } == 0 {
            let code = unsafe { GetLastError() };
            if code != ERROR_NOT_FOUND {
                return Err(format!(
                    "Windows could not remove the password (error {code})"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod system {
    const ONLY: &str = "Passwords are only kept on Windows";
    pub fn save(_: &str, _: &str) -> Result<(), String> {
        Err(ONLY.into())
    }
    pub fn load(_: &str) -> Result<String, String> {
        Err(ONLY.into())
    }
    pub fn forget(_: &str) -> Result<(), String> {
        Err(ONLY.into())
    }
}

pub use system::{forget, load, save};
