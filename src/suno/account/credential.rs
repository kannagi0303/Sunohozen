use std::{fs, io::Write, path::PathBuf, ptr};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};
use zeroize::{Zeroize, Zeroizing};

fn path() -> std::io::Result<PathBuf> {
    Ok(crate::paths::root()?.join("Data/Auth/suno.dpapi"))
}

// User scope only. The encrypted file travels with the library, the Windows key does not.
fn transform(input: &mut [u8], encrypt: bool) -> Option<Zeroizing<Vec<u8>>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().ok()?,
        pbData: input.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: input remains live for the synchronous call. DPAPI allocates the
    // output on success. Clear it before returning it to the Windows allocator.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &source,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &source,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = Zeroizing::new(data.to_vec());
        data.zeroize();
        LocalFree(output.pbData.cast());
        Some(result)
    }
}

pub fn load() -> Option<(String, String)> {
    let mut encrypted = fs::read(path().ok()?).ok()?;
    let plain = transform(&mut encrypted, false)?;
    let (id, token): (String, String) = serde_json::from_slice(&plain).ok()?;
    (!id.is_empty() && !token.is_empty()).then_some((id, token))
}

pub fn save(id: &str, secret: &str) -> Result<(), String> {
    let mut plain = Zeroizing::new(serde_json::to_vec(&(id, secret)).map_err(|_| "無法封裝授權")?);
    let encrypted = transform(&mut plain, true).ok_or("Windows 無法加密授權")?;
    let write = || -> std::io::Result<()> {
        let file = path()?;
        let dir = file.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&encrypted)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&file)?;
        Ok(())
    };
    write().map_err(|_| "無法在 Data/Auth 保存加密授權".into())
}

pub fn disconnect() -> Result<(), String> {
    super::forget_session_cache()?;
    let file = path().map_err(|_| "無法定位本機授權")?;
    match fs::remove_file(file) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("無法解除本機授權".into()),
    }
}
