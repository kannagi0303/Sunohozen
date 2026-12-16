use super::Item;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::ptr;
use windows_sys::Win32::Security::Credentials::*;

fn target() -> Vec<u16> {
    "SunoLibrary/MCP/v1\0".encode_utf16().collect()
}
pub fn key(client: &str) -> String {
    format!("{:x}", Sha256::digest(client.as_bytes()))
}

pub fn load() -> Option<(String, String)> {
    let mut entry = ptr::null_mut();
    // CredReadW owns one contiguous allocation until CredFree. Copy the two fields before release.
    unsafe {
        if CredReadW(target().as_ptr(), CRED_TYPE_GENERIC, 0, &mut entry) == 0 {
            return None;
        }
        let value = if (*entry).CredentialBlob.is_null() {
            None
        } else {
            let data = std::slice::from_raw_parts(
                (*entry).CredentialBlob,
                (*entry).CredentialBlobSize as usize,
            );
            serde_json::from_slice(data).ok()
        };
        CredFree(entry.cast());
        value
    }
}
pub fn save(id: &str, secret: &str) -> Result<(), String> {
    let mut bytes = serde_json::to_vec(&(id, secret)).map_err(|_| "無法封裝授權")?;
    if bytes.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err("授權超過 Windows 認證管理員的大小限制".into());
    }
    let mut name = target();
    let mut user: Vec<u16> = "SunoLibrary\0".encode_utf16().collect();
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlob: bytes.as_mut_ptr(),
        CredentialBlobSize: bytes.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // All pointers reference local buffers kept alive throughout this synchronous call.
    if unsafe { CredWriteW(&entry, 0) } == 0 {
        return Err("Windows 認證管理員無法保存授權".into());
    }
    Ok(())
}
pub fn disconnect() -> Result<(), String> {
    forget_session_cache()?;
    if unsafe { CredDeleteW(target().as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        return Err("無法解除本機授權".into());
    }
    Ok(())
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub display_name: String,
    pub handle: String,
    #[serde(skip_serializing_if = "super::media::temporary")]
    pub avatar_url: Option<String>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub profile: Option<Profile>,
    pub credits: Option<u64>,
    pub downloads: Option<u64>,
    pub visuals: Option<u64>,
    pub plan: String,
    pub renewal: String,
}
pub fn count(v: Option<u64>) -> String {
    v.map_or_else(|| "—".into(), |n| n.to_string())
}
impl Summary {
    pub fn update(&mut self, profile: Option<Profile>, usage: Option<Self>) {
        if let Some(mut next) = usage {
            next.profile = self.profile.take();
            *self = next;
        }
        if profile.is_some() {
            self.profile = profile;
        }
    }
    pub fn usage(data: &serde_json::Value) -> Option<Self> {
        let v = &data["suno_account"];
        v.is_object().then(|| Self {
            credits: v["credits_remaining"].as_u64(),
            downloads: v["download_credits_remaining"].as_u64(),
            visuals: v["visuals_credits_remaining"].as_u64(),
            plan: v["plan"]["name"].as_str().unwrap_or_default().to_owned(),
            renewal: v["renews_on"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(10)
                .collect(),
            profile: None,
        })
    }
}
#[derive(Serialize, Deserialize)]
pub struct Cache {
    pub checked: u64,
    pub items: Vec<Item>,
    #[serde(default)]
    pub summary: Summary,
    #[serde(default)]
    pub usage_checked: u64,
}
pub const SESSION: &str = "session-only";
pub fn forget_session_cache() -> Result<(), String> {
    if file(SESSION).is_some_and(|path| path.exists()) {
        cache(SESSION, &[], &Summary::default(), 0, 0)?;
    }
    Ok(())
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn file(key: &str) -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("SunoLibrary")
            .join(format!("{key}.json")),
    )
}
pub fn cached(key: &str) -> Option<Cache> {
    serde_json::from_slice(&std::fs::read(file(key)?).ok()?).ok()
}
pub fn cache(
    key: &str,
    items: &[Item],
    summary: &Summary,
    checked: u64,
    usage_checked: u64,
) -> Result<(), String> {
    let path = file(key).ok_or("找不到本機快取目錄")?;
    let dir = path.parent().unwrap();
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(
            &mut tmp,
            &Cache {
                checked,
                usage_checked,
                items: items.to_vec(),
                summary: summary.clone(),
            },
        )?;
        tmp.persist(&path)?;
        Ok(())
    };
    write().map_err(|_| "無法保存離線清單".into())
}
