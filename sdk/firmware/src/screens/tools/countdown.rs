//! Count down: a time is chosen, runs to 0, and rings.
use super::*;
use crate::draw::{Area, W};
use h92::buttons::Button;

const MINUTES_MAX: u64 = 99;
const SECONDS_STEP: u64 = 5;
const RING_FOR: Micros = Micros::from_secs(60);
/// One turn of the bell: notes at these times
const BELL: Micros = Micros::from_millis(1200);
const NOTES: [(u64, u32); 3] = [(0, 1047), (180, 1319), (360, 1568)];

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// With the field that the buttons change: the minutes, or the seconds
    Setting {
        seconds: bool,
    },
    Running {
        end: Micros,
    },
    Paused {
        left: Micros,
    },
    Ringing {
        since: Micros,
        played: u64,
    },
}

pub struct CountDown {
    /// Chosen, in seconds
    length: u64,
    state: State,
    /// Seconds, as last drawn
    shown: u64,
}
impl Default for CountDown {
    fn default() -> CountDown {
        CountDown {
            length: 180,
            state: State::Setting { seconds: false },
            shown: 0,
        }
    }
}

/// `length` with one field changed by a step; each goes round by itself.
fn changed(length: u64, seconds: bool, up: bool) -> u64 {
    let (m, s) = (length / 60, length % 60);
    let turn = |v: u64, step: u64, count: u64| {
        if up {
            (v + step) % count
        } else {
            (v + count - step) % count
        }
    };
    match seconds {
        false => turn(m, 1, MINUTES_MAX + 1) * 60 + s,
        true => m * 60 + turn(s, SECONDS_STEP, 60),
    }
}

impl CountDown {
    /// Whole seconds still to go: 0 only at the very end.
    fn left(&self, now: Micros) -> u64 {
        let left = match self.state {
            State::Setting { .. } => return self.length,
            State::Running { end } => end - now,
            State::Paused { left } => left,
            State::Ringing { .. } => Micros(0),
        };
        left.0.div_ceil(1_000_000)
    }
}

impl Screen for CountDown {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let (t, left) = (v.texts(), self.left(v.now));
        let colour = match self.state {
            State::Setting { .. } => WHITE,
            State::Paused { .. } => GREY,
            // The bell is also seen
            State::Ringing { since, .. } if (v.now - since).as_millis() / 300 % 2 == 0 => RED,
            State::Ringing { .. } => YELLOW,
            State::Running { .. } if left <= 10 => RED,
            State::Running { .. } => PINK,
        };
        let (font, text) = (&art::HUGE, minutes_seconds(left));
        let x = (W - font.width(&text)) / 2;
        let y = 88 - font.height / 2;
        if let State::Setting { seconds } = self.state {
            let colon = text.find(':').unwrap_or(0);
            let (field, from) = if seconds {
                (&text[colon + 1..], x + font.width(&text[..=colon]))
            } else {
                (&text[..colon], x)
            };
            c.round(Area::new(from - 6, 50, font.width(field) + 12, 76), 14, NIGHT);
        }
        c.text(font, x, y, &text, colour);
        // What is left, as a bar that gets shorter: to be seen without reading
        let track = Area::new(30, 148, W - 60, 22);
        c.round(track, 11, NIGHT);
        if self.length > 0 {
            let micros = match self.state {
                State::Running { end } => (end - v.now).0,
                _ => left * 1_000_000,
            };
            let part = (track.w as u64 * micros / (self.length * 1_000_000)) as i32;
            if part > 0 {
                c.round(Area::new(track.x, track.y, part.clamp(8, track.w), track.h), 11, colour);
            }
        }
        match self.state {
            State::Setting { .. } => hints(
                c,
                &[(Picture::Up, "+"), (Picture::Shutter, "-"), (Picture::Check, t.start)],
            ),
            State::Running { .. } => hints(c, &[(Picture::Check, t.stop)]),
            State::Paused { .. } => hints(c, &[(Picture::Left, t.zero), (Picture::Check, t.go_on)]),
            State::Ringing { .. } => c.centred(&art::BIG, W / 2, 212, t.time_is_up, colour),
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        use Input::{Click, Press, Repeat};
        let now = cx.now;
        self.state = match (self.state, input) {
            (State::Setting { .. }, Press(Button::Ok)) if self.length > 0 => State::Running {
                end: now + Micros::from_secs(self.length),
            },
            (State::Setting { seconds }, Press(Button::Left | Button::Right)) => State::Setting { seconds: !seconds },
            (State::Setting { seconds }, Click(Button::Projector)) => {
                self.length = changed(self.length, seconds, true);
                self.state
            }
            (State::Setting { seconds }, Press(Button::Shutter) | Repeat(Button::Shutter)) => {
                self.length = changed(self.length, seconds, false);
                self.state
            }
            (State::Running { end }, Press(Button::Ok)) => State::Paused { left: end - now },
            (State::Paused { left }, Press(Button::Ok)) => State::Running { end: now + left },
            (State::Paused { .. }, Press(Button::Left)) | (State::Ringing { .. }, Press(_)) => {
                State::Setting { seconds: false }
            }
            _ => return Action::None,
        };
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        let now = cx.now;
        match &mut self.state {
            State::Running { end } if now >= *end => {
                self.state = State::Ringing { since: now, played: 0 };
                return Action::Draw;
            }
            State::Ringing { since, .. } if now - *since >= RING_FOR => {
                self.state = State::Setting { seconds: false };
                return Action::Draw;
            }
            State::Ringing { since, played } => {
                let turns = NOTES.len() as u64;
                let (at, hz) = NOTES[(*played % turns) as usize];
                let due = Micros(*played / turns * BELL.0) + Micros::from_millis(at);
                if now - *since >= due {
                    *played += 1;
                    cx.board.tone(hz, 150);
                }
                return Action::Draw;
            }
            _ => {}
        }
        let left = self.left(now);
        // The bar moves between the seconds of a short time
        let shown = match self.state {
            State::Running { end } => (end - now).as_millis() / 200,
            _ => left,
        };
        if shown == self.shown {
            return Action::None;
        }
        self.shown = shown;
        Action::Draw
    }
    fn keeps_awake(&self) -> bool {
        matches!(self.state, State::Running { .. } | State::Ringing { .. })
    }
    fn wakes(&self) -> bool {
        matches!(self.state, State::Ringing { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fields_go_round() {
        assert_eq!(changed(180, false, true), 240);
        assert_eq!(changed(99 * 60 + 5, false, true), 5);
        assert_eq!(changed(0, true, false), 55);
        assert_eq!(changed(55, true, true), 0);
    }
}
