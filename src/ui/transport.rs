use super::{App, Playback};
impl App {
    pub(super) fn start_song(&mut self, i: usize, seek: Option<f64>, remember: bool) {
        let song = &self.lib.songs[i];
        let volume = self.settings.volume as f32 / 100.;
        let Some(path) = &song.audio else {
            self.message = "尚無本機音訊，請先下載音樂".into();
            return;
        };
        match Playback::start(i, path, volume, seek) {
            Ok(p) => {
                self.queue.started(
                    &self.lib,
                    self.playback.as_ref().map(|p| p.song),
                    i,
                    remember,
                );
                self.playback = Some(p);
                self.last_line = None;
            }
            Err(e) => {
                self.message = e;
                if self.playback.as_ref().is_some_and(|p| p.ended()) {
                    self.playback = None
                }
            }
        }
    }
    pub(super) fn jump(&mut self, i: usize, j: usize) {
        let Some(time) = self.lib.songs[i].timeline.start(j) else {
            return;
        };
        self.last_line = None;
        if let Some(play) = &self.playback
            && play.song == i
            && !play.player.empty()
        {
            match play.seek(time) {
                Ok(()) => play.player.play(),
                Err(e) => self.message = e,
            }
        } else {
            self.start_song(i, Some(time), true)
        }
    }
    pub(super) fn advance(&mut self, previous: bool, ended: bool) {
        let Some(current) = self.playback.as_ref().map(|p| p.song) else {
            return;
        };
        if previous
            && let Some(play) = &self.playback
            && play.position() > 3.
        {
            if let Err(e) = play.seek(0.) {
                self.message = e;
            }
            return;
        }
        let target = self.queue.target(&self.lib, current, previous, ended);
        if let Some(i) = target {
            self.start_song(i, None, !previous)
        } else {
            self.playback = None
        }
    }
}
