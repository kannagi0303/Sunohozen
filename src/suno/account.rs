use super::Item;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
mod credential;
pub use credential::{disconnect, load, save};

pub fn key(client: &str) -> String {
    format!("{:x}", Sha256::digest(client.as_bytes()))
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
    pub fn merge_usage(&mut self, usage: &Self) {
        self.credits = usage.credits.or(self.credits);
        self.downloads = usage.downloads.or(self.downloads);
        self.visuals = usage.visuals.or(self.visuals);
        if !usage.plan.is_empty() {
            self.plan.clone_from(&usage.plan);
        }
        if !usage.renewal.is_empty() {
            self.renewal.clone_from(&usage.renewal);
        }
    }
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
    if key != SESSION && !(key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    Some(
        crate::paths::root()
            .ok()?
            .join("Data/Cache/Accounts")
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
