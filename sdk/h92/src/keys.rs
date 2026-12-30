//! The six keys and the battery (`camera/keys.md`).
//!
//! Five keys share one analogue input, so of those only one is seen at a time. The power key has its own.
//!
//! A program on the computer can press them too ([`crate::remote`]); a real key comes first.
use crate::remote;
use gpcv2247f::adc::Adc;
use gpcv2247f::time::{sleep, Instant, Micros};
use gpcv2247f::{peripherals, system};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Left, top: a projection screen. Up, in games
    Projector,
    /// Left, middle: a triangle
    Left,
    /// Left, bottom. Held for 3 seconds, it always restarts the camera
    Power,
    /// Right, top: a camera. Down, in games
    Shutter,
    /// Right, middle: a triangle
    Right,
    /// Right, bottom: a check mark
    Ok,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Pressed(Key),
    /// With the time that the key was held
    Released(Key, Micros),
}

/// Above this the input shows a key, below it the battery.
const NO_KEY: u16 = 1400;
/// Below this the stock firmware switches off.
const EMPTY: u16 = 415;
/// The stock firmware's steps of the battery's symbol.
const STEPS: [u16; 5] = [435, 455, 465, 485, 495];
const INPUT: u8 = 0;
/// The input passes through the values of other keys on its way, so a reading counts once it came three times.
const SAME: u8 = 3;
const PACE: Micros = Micros(4000);

fn key_of(value: u16) -> Option<Key> {
    Some(match value {
        0..=NO_KEY => return None,
        1401..=1900 => Key::Projector,
        1901..=2400 => Key::Right,
        2401..=2900 => Key::Left,
        2901..=3400 => Key::Ok,
        _ => Key::Shutter,
    })
}

pub struct Keys {
    adc: Adc,
    /// The last reading, how often it came in a row, when
    last: Option<Key>,
    times: u8,
    at: Instant,
    /// What is held, and since when
    held: Option<(Key, Instant)>,
    battery: u16,
}

impl Keys {
    pub(crate) fn new(token: peripherals::Adc) -> Keys {
        let mut keys = Keys {
            adc: Adc::new(token),
            last: None,
            times: 0,
            at: Instant::now(),
            held: None,
            battery: 0,
        };
        if let Ok(v) = keys.adc.read(INPUT) {
            if v <= NO_KEY {
                keys.battery = v;
            }
        }
        keys
    }
    /// What has changed since the last call. Call it often, at least every 20 ms: it never waits.
    pub fn poll(&mut self) -> Option<Event> {
        remote::turn();
        let now = Instant::now();
        if now - self.at < PACE {
            return None;
        }
        self.at = now;
        let value = self.adc.read(INPUT).ok()?;
        let (key, power) = remote::pressed(now);
        let key = key_of(value).or(key);
        let key = key.or((power || system::power_key()).then_some(Key::Power));
        if key != self.last {
            (self.last, self.times) = (key, 0);
        }
        self.times = (self.times + 1).min(SAME);
        if self.times < SAME {
            return None;
        }
        if key.is_none() {
            self.battery = value;
            remote::battery(value);
        }
        let event = match (self.held, key) {
            (Some((old, since)), new) if new != Some(old) => {
                self.held = None;
                Some(Event::Released(old, now - since))
            }
            (None, Some(new)) => {
                self.held = Some((new, now));
                Some(Event::Pressed(new))
            }
            _ => None,
        };
        if let Some(event) = event {
            remote::key_event(event);
        }
        event
    }
    /// As [`Keys::poll`], for a program that calls it only once a picture: while a key is changing it waits until that is
    /// certain, some 10 ms.
    pub fn poll_settled(&mut self) -> Option<Event> {
        for _ in 0..SAME {
            let event = self.poll();
            if event.is_some() || self.times >= SAME {
                return event;
            }
            sleep(PACE);
        }
        None
    }
    /// The key that is held, as of the last [`Keys::poll`].
    pub fn held(&self) -> Option<Key> {
        self.held.map(|h| h.0)
    }
    /// How long it has been held.
    pub fn held_for(&self) -> Micros {
        self.held.map_or(Micros(0), |h| h.1.elapsed())
    }
    /// Waits until a key is pressed.
    pub fn wait(&mut self) -> Key {
        loop {
            if let Some(Event::Pressed(k)) = self.poll() {
                return k;
            }
        }
    }
    /// The battery as the converter gives it, when last seen: 495 and more is full, below 415 the stock firmware
    /// switches off.
    pub fn battery_raw(&self) -> u16 {
        self.battery
    }
    /// The battery in the stock firmware's steps, 0 to 5; `None` when it is empty: switch off.
    pub fn battery_level(&self) -> Option<u8> {
        level(self.battery)
    }
    /// Waits until no key is held.
    pub fn wait_released(&mut self) {
        while key_of(self.adc.read(INPUT).unwrap_or(0)).is_some() || system::power_key() {
            sleep(PACE)
        }
        while self.poll().is_some() || self.held.is_some() {}
    }
}
fn level(raw: u16) -> Option<u8> {
    (raw >= EMPTY).then(|| STEPS.iter().filter(|s| raw >= **s).count() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values_measured_on_the_camera() {
        let seen = [
            (1781, Key::Projector),
            (2473, Key::Left),
            (3701, Key::Shutter),
            (2126, Key::Right),
            (2938, Key::Ok),
        ];
        assert!(seen.iter().all(|(v, k)| key_of(*v) == Some(*k)));
        assert_eq!(key_of(521), None);
    }
    #[test]
    fn battery() {
        assert_eq!((level(414), level(415), level(510)), (None, Some(0), Some(5)));
    }
}
