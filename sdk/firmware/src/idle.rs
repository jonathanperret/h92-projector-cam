//! What happens when nobody presses a button: the screen's light goes out, then the camera switches off.
use crate::settings::{Item, Settings};
use h92::Micros;

/// With the projector on, the stock firmware darkens the screen after this time, whatever its settings.
const DARK_WHILE_PROJECTING: Micros = Micros::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    Awake,
    /// The light is out; what the projector shows stays
    Dark,
    Off,
}

pub struct Now {
    /// Since the last button, or the last moment at which a screen asked to stay awake
    pub quiet: Micros,
    pub projector: bool,
    /// Since then or the end of what played without needing the screen
    pub unused: Micros,
    /// A charger or a computer is in: the battery is not at risk, so the camera stays on
    pub cable: bool,
}

pub fn state(settings: &Settings, now: Now) -> Idle {
    let after = |item: Item, quiet: Micros| {
        let limit = Micros::from_secs(60 * settings.minutes(item));
        limit > Micros(0) && quiet >= limit
    };
    if after(Item::AutoOff, now.unused) && !now.cable {
        Idle::Off
    } else if after(Item::ScreenOff, now.quiet) || now.projector && now.quiet >= DARK_WHILE_PROJECTING {
        Idle::Dark
    } else {
        Idle::Awake
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(s: &Settings, seconds: u64, projector: bool, cable: bool) -> Idle {
        let quiet = Micros::from_secs(seconds);
        let now = Now {
            quiet,
            unused: quiet,
            projector,
            cable,
        };
        state(s, now)
    }
    #[test]
    fn as_the_stock_firmware() {
        let s = Settings::default();
        assert_eq!(at(&s, 179, false, false), Idle::Awake);
        assert_eq!(at(&s, 180, false, false), Idle::Dark);
        assert_eq!(at(&s, 120, true, false), Idle::Dark);
        assert_eq!(at(&s, 300, true, false), Idle::Off);
        assert_eq!(at(&s, 300, false, true), Idle::Dark);
    }
    #[test]
    fn music_in_the_dark() {
        let now = |quiet, unused| Now {
            quiet: Micros::from_secs(quiet),
            unused: Micros::from_secs(unused),
            projector: false,
            cable: false,
        };
        let s = Settings::default();
        assert_eq!(state(&s, now(9000, 0)), Idle::Dark);
        assert_eq!(state(&s, now(9000, 300)), Idle::Off);
    }
    #[test]
    fn never() {
        let mut s = Settings::default();
        s.set(Item::ScreenOff, 0);
        s.set(Item::AutoOff, 0);
        assert_eq!(at(&s, 9000, false, false), Idle::Awake);
        assert_eq!(at(&s, 9000, true, false), Idle::Dark);
    }
}
