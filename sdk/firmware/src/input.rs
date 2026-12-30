//! From keys going down and up to what a screen wants to know. Of two keys at once,
//! only the last to go down counts.
use h92::keys::{Event, Key};
use h92::Micros;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Goes down
    Press(Key),
    /// Held for a while and still held: again and again, for the four keys that move or change something
    Repeat(Key),
    /// Let go before [`Input::Hold`]
    Click(Key),
    /// Held for long: once
    Hold(Key),
}

/// The stock firmware's long press: 90 ticks of 10 ms
const HOLD: Micros = Micros::from_millis(900);
const HOLD_POWER: Micros = Micros::from_millis(1000);
const REPEAT_AFTER: Micros = Micros::from_millis(500);
const REPEAT_EVERY: Micros = Micros::from_millis(120);

struct Down {
    key: Key,
    since: Micros,
    held: bool,
    repeat_at: Micros,
}

/// At first it ignores the key that is held from the start, the power key most often.
#[derive(Default)]
pub struct Inputs {
    down: Option<Down>,
    ready: bool,
}

impl Inputs {
    pub fn holds(&self, key: Key) -> bool {
        self.down.as_ref().is_some_and(|d| d.key == key)
    }
    /// `event` is what the keys did, if anything. Call it at least every 20 ms.
    pub fn step(&mut self, event: Option<Event>, now: Micros) -> Option<Input> {
        match event {
            Some(Event::Pressed(key)) if self.ready || key != Key::Power => {
                self.ready = true;
                self.down = Some(Down {
                    key,
                    since: now,
                    held: false,
                    repeat_at: now + REPEAT_AFTER,
                });
                Some(Input::Press(key))
            }
            Some(Event::Pressed(_)) => None,
            Some(Event::Released(key, _)) => {
                self.ready = true;
                let down = self.down.take_if(|d| d.key == key)?;
                (!down.held).then_some(Input::Click(key))
            }
            None => self.still_down(now),
        }
    }
    fn still_down(&mut self, now: Micros) -> Option<Input> {
        let down = self.down.as_mut()?;
        let limit = if down.key == Key::Power { HOLD_POWER } else { HOLD };
        if !down.held && now >= down.since + limit {
            down.held = true;
            return Some(Input::Hold(down.key));
        }
        let repeats = matches!(down.key, Key::Left | Key::Right | Key::Shutter);
        if repeats && now >= down.repeat_at {
            down.repeat_at = now + REPEAT_EVERY;
            return Some(Input::Repeat(down.key));
        }
        None
    }
}

/// Up, down, left and right as steps in a list: the projector's key is above, the camera's below.
pub fn step_of(input: Input) -> Option<i32> {
    match input {
        Input::Press(Key::Right | Key::Shutter) | Input::Repeat(Key::Right | Key::Shutter) => Some(1),
        Input::Press(Key::Left) | Input::Repeat(Key::Left) | Input::Click(Key::Projector) => Some(-1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: fn(u64) -> Micros = Micros::from_millis;

    #[test]
    fn a_click_and_a_hold() {
        let mut i = Inputs::default();
        assert_eq!(
            i.step(Some(Event::Pressed(Key::Projector)), MS(0)),
            Some(Input::Press(Key::Projector))
        );
        assert_eq!(
            i.step(Some(Event::Released(Key::Projector, MS(200))), MS(200)),
            Some(Input::Click(Key::Projector))
        );
        i.step(Some(Event::Pressed(Key::Projector)), MS(300));
        assert_eq!(i.step(None, MS(1190)), None);
        assert_eq!(i.step(None, MS(1200)), Some(Input::Hold(Key::Projector)));
        assert_eq!(i.step(None, MS(1210)), None);
        assert_eq!(i.step(Some(Event::Released(Key::Projector, MS(1000))), MS(1300)), None);
    }
    #[test]
    fn the_power_key_held_from_the_start_counts_only_after_it_was_let_go() {
        let mut i = Inputs::default();
        assert_eq!(i.step(Some(Event::Pressed(Key::Power)), MS(300)), None);
        assert_eq!(i.step(None, MS(5000)), None);
        assert_eq!(i.step(Some(Event::Released(Key::Power, MS(5000))), MS(5300)), None);
        assert_eq!(
            i.step(Some(Event::Pressed(Key::Power)), MS(6000)),
            Some(Input::Press(Key::Power))
        );
        assert_eq!(i.step(None, MS(7000)), Some(Input::Hold(Key::Power)));
    }
    #[test]
    fn switched_on_with_another_key_held() {
        let mut i = Inputs::default();
        assert_eq!(i.step(Some(Event::Pressed(Key::Power)), MS(300)), None);
        i.step(Some(Event::Pressed(Key::Ok)), MS(300));
        assert_eq!(i.step(None, MS(1250)), Some(Input::Hold(Key::Ok)));
        assert_eq!(i.step(None, MS(5000)), None);
        assert_eq!(i.step(Some(Event::Released(Key::Power, MS(5000))), MS(5300)), None);
    }
    #[test]
    fn of_two_keys_the_last_counts() {
        let mut i = Inputs::default();
        i.step(Some(Event::Pressed(Key::Left)), MS(0));
        i.step(Some(Event::Pressed(Key::Ok)), MS(100));
        assert_eq!(i.step(Some(Event::Released(Key::Left, MS(200))), MS(200)), None);
        assert_eq!(
            i.step(Some(Event::Released(Key::Ok, MS(200))), MS(300)),
            Some(Input::Click(Key::Ok))
        );
    }
    #[test]
    fn moves_on_while_held() {
        let mut i = Inputs::default();
        i.step(Some(Event::Pressed(Key::Right)), MS(0));
        let n = (1..=85)
            .filter_map(|t| i.step(None, MS(t * 10)))
            .filter(|i| *i == Input::Repeat(Key::Right));
        assert_eq!(n.count(), 3);
    }
}
