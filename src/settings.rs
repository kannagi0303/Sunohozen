use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AudioFormat {
    #[default]
    Flac,
    Wav,
    M4a,
    Mp3,
}
impl AudioFormat {
    pub const ALL: [Self; 4] = [Self::Flac, Self::Wav, Self::M4a, Self::Mp3];
    pub fn label(self) -> &'static str {
        match self {
            Self::Flac => "FLAC",
            Self::Wav => "WAV",
            Self::M4a => "M4A",
            Self::Mp3 => "MP3",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.label().eq_ignore_ascii_case(value.trim()))
    }
    pub fn differing_format(self, path: &Path) -> Option<Self> {
        Self::parse(path.extension()?.to_str()?).filter(|actual| *actual != self)
    }
    pub fn source(self) -> &'static str {
        match self {
            Self::Flac | Self::Wav => "wav",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
        }
    }
}
pub struct Settings {
    pub audio_format: AudioFormat,
    path: PathBuf,
    pub volume: u32,
    pub columns: u8,
    pub turntable: bool,
    pub offline: bool,
}
impl Settings {
    pub fn window_size(root: &Path) -> Option<[u32; 2]> {
        let path = root.join(crate::paths::SETTINGS);
        if !path.is_file() {
            return None;
        }
        shared_yaml::open(path)
            .ok()?
            .get::<[u32; 2]>(&["window_size"])
            .ok()
            .flatten()
            .filter(|[w, h]| *w > 0 && *h > 0)
    }

    pub fn save_window_size(root: &Path, size: [u32; 2]) -> Result<(), String> {
        shared_yaml::open(root.join(crate::paths::SETTINGS))
            .and_then(|file| file.set(&["window_size"], size))
            .map_err(|_| "無法儲存視窗大小".into())
    }

    pub fn fallback(root: &Path) -> Self {
        Self {
            path: root.join(crate::paths::SETTINGS),
            audio_format: AudioFormat::default(),
            volume: 70,
            columns: 0,
            turntable: false,
            offline: false,
        }
    }
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut s = Self::fallback(root);
        if s.path.try_exists().map_err(|_| "無法存取設定")? {
            let file = shared_yaml::open(&s.path).map_err(|_| "無法開啟設定")?;
            s.audio_format = file
                .get::<String>(&["audio_format"])
                .ok()
                .flatten()
                .as_deref()
                .and_then(AudioFormat::parse)
                .unwrap_or_default();
            s.turntable = file.get::<u32>(&["turntable"]).ok().flatten() == Some(1);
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
        if key == "audio_format" {
            return shared_yaml::open(&self.path)
                .and_then(|f| f.set(&[key], self.audio_format.label().to_owned()))
                .map_err(|_| "設定儲存失敗".into());
        }
        let value = match key {
            "skip_connection" => u32::from(self.offline),
            "volume" => self.volume,
            "turntable" => u32::from(self.turntable),
            "grid_columns" => self.columns.into(),
            _ => return Err("未知設定".into()),
        };
        shared_yaml::open(&self.path)
            .and_then(|f| f.set(&[key], value))
            .map_err(|_| "設定儲存失敗".into())
    }
}
