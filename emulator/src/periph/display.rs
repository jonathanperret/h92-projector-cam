//! 0xD0500000: the display controller, as far as the end of a picture, and the panel, an NV3030A (its name is in the
//! firmware's settings, 0xB219C). Read in the stock firmware: start at 0x15F4C, commands at 0x63FA8 and 0x63FE8,
//! interrupt
//! handler at 0x63E18, which gives the frame buffer back (0x77960).
//!
//! The stock firmware starts a picture on each edge of external line 0 (0x77890, set up at 0x77924): the panel's
//! tearing-effect output, IOC12, once per refresh (seen). Without it, it stops once its three frame buffers are full.
//! The projector's panel has a refresh of its own, on IOC13 and external line 1 (seen).
//!
//! Here a picture is taken from the frame buffer at once when it is started, and the panel gets it if its set-up (see
//! `panel`) and the settings of this controller are those of the stock firmware. If not, none is shown, the log marks
//! the start as not modelled, and `Bus::refused` says why.
//!
//! +0x188 interrupt enable, +0x18C interrupt status (write 1 to clear), bit 19 a picture has been sent; IRQ 0x3B
//! +0x1E0 address of the picture; +0x2C4 and +0x2D4 vertical and horizontal period; +0x2E4 order of the colours
//! +0x1FC picture processor on; with 0, zeros are sent in place of the picture (seen)
//! +0x2C0 bit 0 start, reads 0 again at once, long before the end (seen: docs/hardware/examples.md, square); bits 7-4 what is sent: 8 a command, 10 its data, 12
//!    pictures without end, 13 a picture (inferred, from the values written); +0x2EC the command or data. Modes 8 and 10
//!    are untried on the camera, and not modelled
//! +0x380, +0x384 R_RANDOM0 and 1 (the maker's names for related chips): a new random number at each read (inferred: the
//!    games take their pieces, places and enemies from the first, 0x70F7C)
use crate::log::Model;

const SENT: u32 = 1 << 19;
const START: u32 = 1;
/// Values of bits 7-4 of +0x2C0
const PICTURES: u32 = 12;
const PICTURE: u32 = 13;
/// Bit 13 of +0x2C0, for a bus of 8 bits (inferred, 0x16040)
const NARROW: u32 = 1 << 13;
/// Microseconds between two refreshes of the panel: 49.76 a second (seen, docs/hardware/examples.md, refresh)
const REFRESH_US: u64 = 20_097;
/// The same of the projector's panel. GUESS: 1 % slower. Its rate was not measured, but it rose 24 times in 24 periods of
/// the other, and not at the same moments (seen, the same example)
const PROJECTOR_REFRESH_US: u64 = 20_300;
/// How long both outputs stay at 1 after each refresh (seen)
const PULSE_US: u64 = 1_900;
/// What the stock firmware writes to R_PPU_ENABLE. With 0 the picture is not sent; which bit matters is not known.
const STOCK_ENABLE: u32 = 0x100_0080;
/// A picture is sent in 16.04 ms at a CPU clock of 144 MHz (seen, the same example)
const SEND_US: u64 = 16_040;
/// Where there is no register, first and last (seen: reading one gives the value read just before in the block)
const HOLES: [(u32, u32); 15] = [
    (0x0, 0xdc),
    (0xe4, 0xe4),
    (0xec, 0xec),
    (0x100, 0x100),
    (0x108, 0x174),
    (0x190, 0x1c8),
    (0x1d0, 0x1d0),
    (0x1d8, 0x1dc),
    (0x1e8, 0x1ec),
    (0x200, 0x234),
    (0x2b8, 0x2bc),
    (0x310, 0x35c),
    (0x374, 0x378),
    (0x39c, 0x39c),
    (0x3f0, 0x3fc),
];

/// A panel's tearing-effect output: IOC12 for the screen, IOC13 for the projector
struct Refresh {
    period_us: u64,
    /// Clock cycles since the last one
    elapsed: u64,
    /// 0 until the first one
    high: bool,
}

impl Refresh {
    fn new(period_us: u64) -> Self {
        Refresh {
            period_us,
            elapsed: 0,
            high: false,
        }
    }
    fn advance(&mut self, cycles: u64, hz: u64) {
        self.elapsed += cycles;
        let period = hz * self.period_us / 1_000_000;
        if self.elapsed >= period {
            self.elapsed %= period;
            self.high = true;
        }
        self.high &= self.elapsed < hz * PULSE_US / 1_000_000;
    }
}

pub struct Display {
    enable: u32,
    /// R_PPU_ENABLE
    processor: u32,
    status: u32,
    ctrl: u32,
    /// Address of the picture
    pub source: u32,
    v_period: u32,
    h_period: u32,
    colours: u32,
    /// A picture has begun, for the bus to fetch
    pub begun: bool,
    /// Mode 12: another picture follows each one
    endless: bool,
    /// Clock cycles since the picture on its way was started
    elapsed: Option<u64>,
    /// Of the screen, and of the projector
    refresh: [Refresh; 2],
    /// Clock cycles since power-on, and random numbers given
    clock: u64,
    given: u64,
    /// The value last read in the block
    last: u32,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            enable: 0,
            processor: 0,
            status: 0,
            ctrl: 0,
            source: 0,
            v_period: 0,
            h_period: 0,
            colours: 0,
            begun: false,
            endless: false,
            elapsed: None,
            refresh: [REFRESH_US, PROJECTOR_REFRESH_US].map(Refresh::new),
            clock: 0,
            given: 0,
            last: 0,
        }
    }
}

impl Display {
    pub fn advance(&mut self, cycles: u64, hz: u64) {
        self.clock += cycles;
        for r in &mut self.refresh {
            r.advance(cycles, hz);
        }
        if let Some(t) = &mut self.elapsed {
            *t += cycles;
            if *t >= hz * SEND_US / 1_000_000 {
                self.elapsed = self.endless.then_some(0);
                self.begun |= self.endless;
                self.status |= SENT;
            }
        }
    }
    /// The levels of IOC12 and IOC13: at 1 for a moment after each refresh of the screen, and of the projector.
    pub fn refreshes(&self) -> [bool; 2] {
        [0, 1].map(|i| self.refresh[i].high)
    }
    /// The picture processor is off: zeros go out in place of the picture.
    pub fn sends_zeros(&self) -> bool {
        self.processor == 0
    }
    /// Whether the pins are plain outputs now, with no picture on its way. That a command sent during one is lost is a
    /// GUESS.
    pub fn leaves_the_pins(&self) -> bool {
        self.ctrl == 0 && self.elapsed.is_none()
    }
    /// A picture is on its way.
    pub fn sending(&self) -> bool {
        self.elapsed.is_some()
    }
    /// Why the picture would not come out as it should, if so: only the stock firmware's settings are modelled.
    pub fn trouble(&self) -> Option<&'static str> {
        if (self.v_period, self.h_period, self.colours) != (0xef, 0x13f, 0) {
            Some("R_TFT2_V_PERIOD, R_TFT2_H_PERIOD and R_TFT2_LINE_RGB_ORDER are not 0xEF, 0x13F and 0")
        } else if self.ctrl & NARROW == 0 {
            Some("bit 13 of R_TFT2_CTRL is 0")
        } else {
            None
        }
    }
    /// 15 bits (seen), evenly spread (a GUESS). The stock firmware divides the number as a signed one (0x97434) and uses the
    /// remainder
    /// as a place in a table, so bit 31 cannot be set; it also takes the low 16 bits as signed (0x9454C). Here the
    /// number depends on the time and on how many came before, so the same run gives the same numbers.
    fn random(&mut self) -> u32 {
        self.given += 1;
        // The mixing steps of SplitMix64
        let mut v = (self.clock + self.given).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        v = (v ^ v >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ v >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        (v >> 49) as u32
    }
    /// `old` is the value last written there.
    pub fn read(&mut self, o: u32, old: u32) -> Option<(u32, Model)> {
        if HOLES.iter().any(|(a, b)| (*a..=*b).contains(&o)) {
            return Some((self.last, Model::Modelled));
        }
        let r = self.register(o);
        self.last = r.map_or(old, |(v, _)| v);
        r
    }
    fn register(&mut self, o: u32) -> Option<(u32, Model)> {
        match o {
            0x188 => Some((self.enable, Model::Modelled)),
            0x18c => Some((self.status, Model::Modelled)),
            0x1e0 => Some((self.source, Model::Modelled)),
            0x1fc => Some((self.processor, Model::Modelled)),
            0x2c0 => Some((self.ctrl, Model::Modelled)),
            0x2c4 => Some((self.v_period, Model::Modelled)),
            0x2d4 => Some((self.h_period, Model::Modelled)),
            0x2e4 => Some((self.colours, Model::Modelled)),
            0x380 | 0x384 => Some((self.random(), Model::Guess)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x188 => self.enable = v,
            0x18c => self.status &= !v,
            0x2c0 => {
                let mode = v >> 4 & 15;
                let pictures = v & START != 0 && matches!(mode, PICTURES | PICTURE);
                // A start during a picture is ignored (seen)
                if pictures && self.elapsed.is_none() {
                    self.elapsed = Some(0);
                    self.begun = true;
                }
                // GUESS: any other write ends the pictures without end, after the one on its way
                self.endless = pictures && mode == PICTURES;
                self.ctrl = v & !START;
                if v & START != 0 && !pictures {
                    return Model::Unmodelled;
                }
            }
            0x1e0 => self.source = v,
            0x1fc => {
                self.processor = v;
                if v != 0 && v != STOCK_ENABLE {
                    return Model::Guess;
                }
            }
            0x2c4 => self.v_period = v,
            0x2d4 => self.h_period = v,
            0x2e4 => self.colours = v,
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }
    pub fn pending(&self) -> bool {
        self.status & self.enable != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_register_gives_the_value_read_before() {
        let mut d = Display::default();
        d.write(0x1e0, 0x2012_cfc0);
        d.write(0x2c4, 0xef);
        for (o, v) in [(0x1e0, 0x2012_cfc0), (0x2c4, 0xef)] {
            assert_eq!(d.read(o, 0).unwrap().0, v);
            assert_eq!([0, 0x1c8, 0x3fc].map(|o| d.read(o, 5).unwrap().0), [v; 3]);
        }
        // A register that is not modelled keeps what was written, and counts as read too
        assert!(d.read(0x2e8, 0xff).is_none());
        assert_eq!(d.read(0x140, 0).unwrap().0, 0xff);
    }
}
