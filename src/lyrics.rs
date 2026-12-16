use serde::Deserialize;
pub fn clean(raw: &str) -> String {
    let mut rest = raw;
    let mut result = String::new();
    while let Some((before, after)) = rest.split_once('[') {
        let Some((_, tail)) = after.split_once(']') else {
            break;
        };
        result.push_str(before);
        rest = tail;
    }
    result.push_str(rest);
    let mut lines = Vec::new();
    let normalized = result.replace("\r\n", "\n").replace('\r', "\n");
    for line in normalized.lines().map(str::trim_end) {
        if !line.is_empty() || lines.last() != Some(&"") {
            lines.push(line)
        }
    }
    lines.join("\n").trim().into()
}

#[derive(Deserialize)]
struct Alignment {
    audio_id: String,
    status: String,
    words: Vec<Word>,
}
#[derive(Deserialize)]
struct Word {
    word: String,
    start_s: f64,
    end_s: f64,
    success: Option<bool>,
}
#[derive(PartialEq)]
pub struct Piece {
    pub text: String,
    pub start: f64,
    pub end: f64,
}
#[derive(Default)]
pub struct Timeline(pub Vec<Vec<Piece>>);
impl Timeline {
    pub fn parse(raw: &[u8], id: &str) -> Option<Self> {
        let data: Alignment = serde_json::from_slice(raw).ok()?;
        if id.is_empty() || data.audio_id != id || data.status != "complete" {
            return None;
        }
        let mut lines = vec![Vec::new()];
        for w in data.words {
            if w.start_s < 0. || w.end_s < w.start_s {
                return None;
            }
            for (n, text) in w.word.replace('\r', "").split('\n').enumerate() {
                if n > 0 {
                    lines.push(Vec::new())
                }
                if !text.is_empty() {
                    lines.last_mut()?.push(Piece {
                        text: text.to_string(),
                        start: if w.success == Some(false) {
                            f64::INFINITY
                        } else {
                            w.start_s
                        },
                        end: w.end_s,
                    });
                }
            }
        }
        lines.retain(|l| !l.is_empty());
        if !lines.is_empty() && !lines.iter().flatten().any(|p| p.start.is_finite()) {
            return None;
        }
        Some(Self(lines))
    }
    pub fn start(&self, j: usize) -> Option<f64> {
        self.0
            .get(j)?
            .iter()
            .map(|p| p.start)
            .filter(|t| t.is_finite())
            .min_by(f64::total_cmp)
    }
    pub fn simultaneous(&self, a: usize, b: usize) -> bool {
        matches!((self.start(a),self.start(b)),(Some(x),Some(y)) if (x-y).abs()<0.001)
    }
    pub fn active(&self, pos: f64) -> Option<usize> {
        self.0.iter().rposition(|l| {
            l.iter().any(|p| p.start <= pos)
                && l.iter().any(|p| p.start.is_finite() && p.end >= pos)
        })
    }
}
pub struct Lines {
    pub current: usize,
    pub start: f64,
    pub prev: Option<(usize, f64)>,
    pub next: Option<(usize, f64)>,
}
impl Timeline {
    pub fn lines(&self, pos: f64, active: Option<usize>) -> Lines {
        let j = active
            .or_else(|| {
                (0..self.0.len())
                    .filter_map(|n| Some((n, self.start(n)?)))
                    .filter(|(_, start)| *start <= pos)
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|v| v.0)
            })
            .unwrap_or(0);
        let start = self.start(j).unwrap_or(0.);
        let mut prev = None;
        let mut next = None;
        for n in 0..self.0.len() {
            let Some(time) = self.start(n) else { continue };
            if time < start - 0.001 && prev.is_none_or(|(_, v)| time > v) {
                prev = Some((n, time))
            }
            if time > start + 0.001 && next.is_none_or(|(_, v)| time < v) {
                next = Some((n, time))
            }
        }
        Lines {
            current: j,
            start,
            prev,
            next,
        }
    }
}
