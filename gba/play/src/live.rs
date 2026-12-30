//! The screen while the game runs, in files that ../watch.py shows: at most 20 times a second, and once a second at least.
use h92emu::bus::Screen;
use std::path::Path;
use std::time::{Duration, Instant};

pub struct Live {
    base: String,
    game: String,
    pub step: String,
    pub note: String,
    calls: u32,
    written: Option<Instant>,
}

impl Live {
    pub fn new(folder: &str, game: &str) -> Self {
        let game = Path::new(game)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let base = format!("{folder}/{}", std::process::id());
        Self {
            base,
            game,
            step: String::new(),
            note: String::new(),
            calls: 0,
            written: None,
        }
    }

    pub fn is_due(&mut self) -> bool {
        // The clock is not asked each time, which would take longer than the emulator's own work
        self.calls += 1;
        self.calls.is_multiple_of(100) && self.written.is_none_or(|w| w.elapsed() >= Duration::from_millis(50))
    }

    pub fn write(&mut self, screen: &Screen, time: f64, pace: Option<f64>) {
        self.written = Some(Instant::now());
        let pace = pace.map_or("null".into(), |p| format!("{p:.0}"));
        let [game, step, note] = [&self.game, &self.step, &self.note].map(|t| quoted(t));
        let state = format!(r#"{{"game": {game}, "time": {time:.1}, "pace": {pace}, "step": {step}, "note": {note}}}"#);
        self.replace("ppm", &screen.ppm());
        self.replace("json", state.as_bytes());
    }

    /// Puts a whole file in the place of the old one. The page can do without a picture, so an error is no reason to stop.
    fn replace(&self, kind: &str, data: &[u8]) {
        let (new, file) = (format!("{}.{kind}.new", self.base), format!("{}.{kind}", self.base));
        let _ = std::fs::write(&new, data).and_then(|()| std::fs::rename(&new, &file));
    }

    pub fn remove(&self) {
        for kind in ["json", "ppm"] {
            let _ = std::fs::remove_file(format!("{}.{kind}", self.base));
        }
    }
}

/// A text as JSON has it
fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}
