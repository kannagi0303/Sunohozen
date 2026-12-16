#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub enum Mode {
    #[default]
    Sequence,
    Shuffle,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sequence => "順序",
            Self::Shuffle => "亂序",
        }
    }
    pub fn cycle(self) -> Self {
        match self {
            Self::Sequence => Self::Shuffle,
            Self::Shuffle => Self::Sequence,
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}
impl Repeat {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "不循環",
            Self::All => "全部循環",
            Self::One => "單曲循環",
        }
    }
}
fn adjacent(
    queue: &[usize],
    current: usize,
    previous: bool,
    ended: bool,
    repeat: Repeat,
) -> Option<usize> {
    let pos = queue.iter().position(|v| *v == current)?;
    let n = queue.len();
    if repeat == Repeat::One && ended {
        return Some(current);
    }
    if previous {
        return Some(queue[(pos + n - 1) % n]);
    }
    if ended && repeat == Repeat::Off && pos + 1 == n {
        return None;
    }
    Some(queue[(pos + 1) % n])
}
#[derive(Default)]
pub struct Queue {
    pub mode: Mode,
    pub repeat: Repeat,
    shuffle_seen: Vec<String>,
    play_history: Vec<String>,
}
impl Queue {
    pub fn reset(&mut self) {
        self.play_history.clear();
        self.shuffle_seen.clear();
    }
    pub fn cycle_mode(&mut self) {
        self.shuffle_seen.clear();
        self.mode = self.mode.cycle();
    }
    pub fn started(
        &mut self,
        lib: &crate::library::Library,
        old: Option<usize>,
        i: usize,
        remember: bool,
    ) {
        if let Some(old) = old {
            if remember && old != i {
                self.play_history.push(lib.songs[old].key());
            }
        } else {
            self.shuffle_seen.clear();
        }
    }
    pub fn target(
        &mut self,
        lib: &crate::library::Library,
        current: usize,
        previous: bool,
        ended: bool,
    ) -> Option<usize> {
        let queue: Vec<_> = lib
            .families
            .iter()
            .flatten()
            .map(|(i, _)| *i)
            .filter(|i| lib.songs[*i].audio.is_some())
            .collect();
        if previous && self.mode == Mode::Shuffle {
            while let Some(key) = self.play_history.pop() {
                if let Some(i) = lib.songs.iter().position(|s| s.key() == key)
                    && queue.contains(&i)
                {
                    return Some(i);
                }
            }
        }

        if self.mode == Mode::Shuffle && !previous && !(ended && self.repeat == Repeat::One) {
            let key = lib.songs[current].key();
            if !self.shuffle_seen.contains(&key) {
                self.shuffle_seen.push(key.clone());
            }
            let mut remaining: Vec<_> = queue
                .iter()
                .copied()
                .filter(|&i| !self.shuffle_seen.contains(&lib.songs[i].key()))
                .collect();
            if remaining.is_empty() && (!ended || self.repeat == Repeat::All) {
                self.shuffle_seen.clear();
                self.shuffle_seen.push(key);
                remaining.extend(
                    queue
                        .iter()
                        .copied()
                        .filter(|&i| i != current || queue.len() == 1),
                );
            }
            if remaining.is_empty() {
                None
            } else {
                Some(remaining[getrandom::u32().unwrap_or_default() as usize % remaining.len()])
            }
        } else {
            adjacent(&queue, current, previous, ended, self.repeat)
        }
    }
}
