//! What a device that knows both speeds must say of itself (USB 2.0, 8.5 and 9.6), which `usb_device` does not know of.
//! It describes the device once; here its answers are changed on their way out, so that they fit the speed of the bus:
//!
//! - the largest packet of a bulk endpoint: 512 bytes at high speed, 64 at full speed;
//! - the interval of an interrupt endpoint: classes give milliseconds, high speed counts otherwise;
//! - the two descriptors for the speed that the bus has not: they are made of the usual ones.
//!
//! Isochronous endpoints are left as they are: their class asks [`super::described_speed`] and writes what fits.
use super::Speed;

const GET_DESCRIPTOR: [u8; 2] = [0x80, 6];
// Kinds of descriptors
const DEVICE: u8 = 1;
const CONFIGURATION: u8 = 2;
const ENDPOINT: u8 = 5;
const QUALIFIER: u8 = 6;
const OTHER_SPEED: u8 = 7;

const DEVICE_LENGTH: u8 = 18;

/// The largest bulk packet
pub(super) const fn bulk_packet(speed: Speed) -> usize {
    match speed {
        Speed::Full => 64,
        Speed::High => 512,
    }
}

/// What to do with the answer to the request that runs
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Answer {
    #[default]
    AsItIs,
    /// The device's descriptor is to become its qualifier
    Qualifier,
    Configuration(Configuration),
}
/// A configuration on its way out, in packets: where it is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Configuration {
    speed: Speed,
    kind: u8,
    at: usize,
    /// The part (a descriptor of its own) that the next byte belongs to: place in it, length, kind, type of endpoint
    place: u8,
    length: u8,
    part: u8,
    transfer: u8,
}

/// What `usb_device` is asked in the place of `setup`, and what becomes of its answer. `bus` is the speed of the bus, and
/// `both` whether the device knows both speeds: one that does not refuses the two special descriptors.
pub(super) fn translate(setup: [u8; 8], bus: Speed, both: bool) -> ([u8; 8], Answer) {
    if setup[..2] != GET_DESCRIPTOR || !both {
        return (setup, Answer::AsItIs);
    }
    let mut asked = setup;
    let answer = match setup[3] {
        CONFIGURATION => Answer::Configuration(Configuration::new(bus, CONFIGURATION)),
        OTHER_SPEED => {
            asked[3] = CONFIGURATION;
            Answer::Configuration(Configuration::new(bus.other(), OTHER_SPEED))
        }
        QUALIFIER => {
            asked[3] = DEVICE;
            (asked[6], asked[7]) = (DEVICE_LENGTH, 0);
            Answer::Qualifier
        }
        _ => Answer::AsItIs,
    };
    (asked, answer)
}

impl Speed {
    fn other(self) -> Speed {
        match self {
            Speed::Full => Speed::High,
            Speed::High => Speed::Full,
        }
    }
}

impl Answer {
    /// The speed that the class describes itself for, if it is asked to
    pub(super) fn speed(&self) -> Option<Speed> {
        match self {
            Answer::Configuration(c) => Some(c.speed),
            _ => None,
        }
    }
    /// Changes the next packet of the answer. Its new length.
    pub(super) fn change(&mut self, d: &mut [u8]) -> usize {
        match self {
            Answer::AsItIs => d.len(),
            Answer::Qualifier => {
                // The device's descriptor always fits in one packet
                if d.len() == DEVICE_LENGTH as usize {
                    (d[0], d[1], d[8], d[9]) = (10, QUALIFIER, d[17], 0);
                    return 10;
                }
                d.len()
            }
            Answer::Configuration(c) => {
                d.iter_mut().for_each(|b| c.byte(b));
                d.len()
            }
        }
    }
}

impl Configuration {
    fn new(speed: Speed, kind: u8) -> Configuration {
        Configuration {
            speed,
            kind,
            at: 0,
            place: 0,
            length: 0,
            part: 0,
            transfer: 0,
        }
    }
    fn byte(&mut self, b: &mut u8) {
        const BULK: u8 = 2;
        const INTERRUPT: u8 = 3;
        match self.place {
            0 => self.length = *b,
            1 => {
                self.part = *b;
                if self.at == 1 {
                    *b = self.kind;
                }
            }
            _ if self.part != ENDPOINT => {}
            3 => self.transfer = *b & 3,
            4 | 5 if self.transfer == BULK => {
                *b = (bulk_packet(self.speed) as u16).to_le_bytes()[self.place as usize - 4]
            }
            6 if self.transfer == INTERRUPT && self.speed == Speed::High => *b = high_speed_interval(*b),
            _ => {}
        }
        self.at += 1;
        self.place += 1;
        if self.place >= self.length {
            self.place = 0;
        }
    }
}

/// `n` milliseconds in the way of high speed: 2^(result - 1) x 125 microseconds, never longer than asked.
fn high_speed_interval(ms: u8) -> u8 {
    (ms.max(1) as u32 * 8).ilog2() as u8 + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn get(kind: u8, length: u8) -> [u8; 8] {
        [0x80, 6, 0, kind, 0, 0, length, 0]
    }
    /// One interface with a bulk endpoint each way, an interrupt one and an isochronous one
    const WHOLE: [u8; 46] = [
        9, 2, 46, 0, 1, 1, 0, 0xC0, 50, //
        9, 4, 0, 0, 4, 0xFF, 0, 0, 0, //
        7, 5, 0x81, 2, 0, 2, 0, //
        7, 5, 2, 2, 0, 2, 0, //
        7, 5, 0x86, 3, 8, 0, 10, //
        7, 5, 0x85, 5, 0, 2, 1,
    ];
    /// The configuration as it goes out in packets of `n` bytes
    fn sent(kind: u8, bus: Speed, n: usize) -> Vec<u8> {
        let (asked, mut answer) = translate(get(kind, 255), bus, true);
        assert_eq!(asked, get(CONFIGURATION, 255));
        let mut d = WHOLE;
        for packet in d.chunks_mut(n) {
            assert_eq!(answer.change(packet), packet.len());
        }
        d.to_vec()
    }

    #[test]
    fn configuration_for_each_speed() {
        let mut high = WHOLE;
        high[38] = 7;
        let mut full = WHOLE;
        (full[22], full[23], full[29], full[30]) = (64, 0, 64, 0);
        // However it is cut into packets
        for n in [1, 5, 8, 23, 64] {
            assert_eq!(sent(CONFIGURATION, Speed::High, n), high);
            assert_eq!(sent(CONFIGURATION, Speed::Full, n), full);
            let kind = |d: [u8; 46]| {
                let mut d = d;
                d[1] = OTHER_SPEED;
                d
            };
            assert_eq!(sent(OTHER_SPEED, Speed::Full, n), kind(high));
            assert_eq!(sent(OTHER_SPEED, Speed::High, n), kind(full));
        }
    }
    #[test]
    fn qualifier() {
        let (asked, mut answer) = translate(get(QUALIFIER, 10), Speed::High, true);
        assert_eq!(asked, get(DEVICE, 18));
        let mut d = [18, 1, 0x10, 2, 0xEF, 2, 1, 64, 9, 0x12, 1, 0, 0, 1, 1, 2, 3, 1];
        let n = answer.change(&mut d);
        assert_eq!(d[..n], [10, 6, 0x10, 2, 0xEF, 2, 1, 64, 1, 0]);
    }
    #[test]
    fn others_are_left_alone() {
        // A device of one speed: the request goes on, and is refused
        assert_eq!(
            translate(get(QUALIFIER, 10), Speed::Full, false),
            (get(QUALIFIER, 10), Answer::AsItIs)
        );
        let class = [0x81, 6, 0, 0x22, 0, 0, 64, 0];
        assert_eq!(translate(class, Speed::High, true), (class, Answer::AsItIs));
        assert_eq!(translate(get(3, 255), Speed::High, true), (get(3, 255), Answer::AsItIs));
    }
    #[test]
    fn intervals() {
        // 1 ms: 8 microframes; 10 ms: 8 ms; 255 ms: 128 ms
        assert_eq!([0, 1, 2, 10, 255].map(high_speed_interval), [4, 4, 5, 7, 11]);
    }
}
