use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::{fs::File, path::Path, time::Duration};

pub struct Playback {
    pub song: usize,
    pub duration: f64,
    pub player: Player,
    _device: MixerDeviceSink,
}
impl Playback {
    pub fn start(song: usize, path: &Path, volume: f32, seek: Option<f64>) -> Result<Self, String> {
        let source = Decoder::try_from(File::open(path).map_err(|_| "無法讀取音訊")?)
            .map_err(|_| "無法解碼音訊")?;
        let duration = source.total_duration().unwrap_or_default().as_secs_f64();
        let device = DeviceSinkBuilder::open_default_sink().map_err(|_| "找不到可用的音訊裝置")?;
        let player = Player::connect_new(device.mixer());
        if seek.is_some() {
            player.pause()
        }
        player.set_volume(volume);
        player.append(source);
        let play = Self {
            song,
            duration,
            player,
            _device: device,
        };
        if let Some(seconds) = seek {
            play.seek(seconds)?;
            play.player.play()
        }
        Ok(play)
    }
    pub fn ended(&self) -> bool {
        self.player.empty()
    }
    pub fn position(&self) -> f64 {
        self.player.get_pos().as_secs_f64()
    }
    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        let time = Duration::try_from_secs_f64(seconds.clamp(0., self.duration))
            .map_err(|_| "無效時間")?;
        self.player
            .try_seek(time)
            .map_err(|_| "此音訊無法跳轉".into())
    }
}
