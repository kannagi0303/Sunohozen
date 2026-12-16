use std::path::{Path, PathBuf};

pub struct Settings {
    path: PathBuf,
    pub volume: u32,
    pub columns: u8,
    pub offline: bool,
}
impl Settings {
    pub fn fallback(root: &Path) -> Self {
        Self {
            path: root.join(crate::paths::SETTINGS),
            volume: 70,
            columns: 0,
            offline: false,
        }
    }
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut s = Self::fallback(root);
        if s.path.try_exists().map_err(|_| "無法存取設定")? {
            let file = shared_yaml::open(&s.path).map_err(|_| "無法開啟設定")?;
            s.offline = file.get::<u32>(&["skip_connection"]).ok().flatten() == Some(1);
            s.volume = file
                .get(&["volume"])
                .map_err(|_| "音量設定無效")?
                .unwrap_or(70_u32)
                .min(100);
            s.columns = file
                .get(&["grid_columns"])
                .map_err(|_| "欄數設定無效")?
                .unwrap_or(0_u8);
            if !(3..=8).contains(&s.columns) {
                s.columns = 0
            }
        }
        Ok(s)
    }
    pub fn save(&self, key: &str) -> Result<(), String> {
        let value = match key {
            "skip_connection" => u32::from(self.offline),
            "volume" => self.volume,
            "grid_columns" => self.columns.into(),
            _ => return Err("未知設定".into()),
        };
        shared_yaml::open(&self.path)
            .and_then(|f| f.set(&[key], value))
            .map_err(|_| "設定儲存失敗".into())
    }
}
