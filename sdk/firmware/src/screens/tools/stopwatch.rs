//! Stop watch: minutes, seconds and tenths.
use super::*;
use crate::draw::W;
use h92::buttons::Button;

#[derive(Default)]
pub struct StopWatch {
    /// Of the turns that are over
    counted: Micros,
    running_since: Option<Micros>,
    /// Tenths of a second, as last drawn
    shown: u64,
}

/// It starts again at 0 after this.
const TENTHS_MAX: u64 = 100 * 60 * 10;

impl StopWatch {
    fn time(&self, now: Micros) -> Micros {
        self.counted + self.running_since.map_or(Micros(0), |since| now - since)
    }
    fn tenths(&self, now: Micros) -> u64 {
        self.time(now).as_millis() / 100 % TENTHS_MAX
    }
}

impl Screen for StopWatch {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let (t, tenths) = (v.texts(), self.tenths(v.now));
        let running = self.running_since.is_some();
        let time = format!("{}.{}", minutes_seconds(tenths / 10), tenths % 10);
        // From the left, so that the figures stay where they are while they change
        let width = art::HUGE.width(if tenths < 6000 { "0:00.0" } else { "00:00.0" });
        let colour = if running { GREEN } else { WHITE };
        c.text(&art::HUGE, (W - width) / 2, 100 - art::HUGE.height / 2, &time, colour);
        // The second goes round
        let lit = (tenths % 10) as i32;
        for i in 0..10 {
            let on = i <= lit && (running || tenths > 0);
            c.round(
                crate::draw::Area::new(62 + 20 * i, 158, 14, 14),
                7,
                if on { colour } else { NIGHT },
            );
        }
        match (running, tenths) {
            (true, _) => hints(c, &[(Picture::Check, t.stop)]),
            (false, 0) => hints(c, &[(Picture::Check, t.start)]),
            (false, _) => hints(c, &[(Picture::Left, t.zero), (Picture::Check, t.go_on)]),
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        match (input, self.running_since) {
            (Input::Press(Button::Ok), Some(_)) => {
                self.counted = self.time(cx.now);
                self.running_since = None;
            }
            (Input::Press(Button::Ok), None) => self.running_since = Some(cx.now),
            (Input::Press(Button::Left), None) => self.counted = Micros(0),
            _ => return Action::None,
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        let tenths = self.tenths(cx.now);
        if tenths == self.shown {
            return Action::None;
        }
        self.shown = tenths;
        Action::Draw
    }
    fn keeps_awake(&self) -> bool {
        self.running_since.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_only_while_it_runs() {
        let mut s = StopWatch {
            running_since: Some(Micros::from_secs(10)),
            ..Default::default()
        };
        assert_eq!(s.tenths(Micros::from_millis(12_340)), 23);
        s.counted = s.time(Micros::from_secs(12));
        s.running_since = None;
        assert_eq!(s.tenths(Micros::from_secs(99)), 20);
    }
}
