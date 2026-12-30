//! Exposure and white balance, from the pictures as they come out: numbers only, no registers.
//!
//! The stock firmware takes the image processor's own measurements. Their scale is not known for certain, and the pixels
//! are there anyway.

/// The mains, whose lamps shine 100 or 120 times a second: an exposure of whole periods shows no bands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mains {
    Hz50,
    Hz60,
}
impl Mains {
    /// Lines of the sensor in a period of the light, times 4.
    const fn period(self) -> u32 {
        match self {
            Mains::Hz50 => 4 * 188,
            Mains::Hz60 => 627,
        }
    }
}

/// How long the sensor gathers light, and how much it amplifies: the brightness goes with the product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exposure {
    /// Lines, 53 microseconds each: 1 to 752
    pub lines: u16,
    /// Times 16: 16 for none, up to 200
    pub gain: u16,
}

const LEAST_LINES: u32 = 7;
/// Those of the stock firmware's table: a picture has little more
const MOST_LINES: u32 = 752;
const MOST_GAIN: u32 = 200;
pub const LEAST: u32 = LEAST_LINES * 16;
pub const MOST: u32 = MOST_LINES * MOST_GAIN;
/// Where the stock firmware starts
pub const FIRST: u32 = 376 * 27;

impl Exposure {
    /// The one with this product, as in the stock firmware's table: the most whole periods of the light, and the rest
    /// by the gain.
    pub fn of(product: u32, mains: Mains) -> Exposure {
        let product = product.clamp(LEAST, MOST);
        let periods = |n: u32| (n * mains.period() / 4).min(MOST_LINES);
        let lines = match (1..=4).rev().map(periods).find(|lines| lines * 16 <= product) {
            Some(lines) => lines,
            None => product / 16,
        };
        Exposure {
            lines: lines as u16,
            gain: (product / lines).clamp(16, MOST_GAIN) as u16,
        }
    }
    /// The sensor's register 0x00: how often doubled, and sixteenths (`0x2EF20` in the stock firmware).
    pub fn gain_register(self) -> u8 {
        let (mut gain, mut doubled) = (self.gain, 0);
        while gain > 0x1F && doubled < 5 {
            gain >>= 1;
            doubled += 1;
        }
        (gain.saturating_sub(16) + (doubled << 4)).min(0x7F) as u8
    }
}

/// Sums over some pixels, each colour from 0 to 255.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measured {
    pub pixels: u32,
    pub luminance: u32,
    /// Of the pixels that are neither dark nor at the limit of a colour
    pub usable: u32,
    pub colours: [u32; 3],
}

/// Looks at every 7th pixel: with 320 to a line they fall on all columns.
pub fn measure(pixels: &[u16]) -> Measured {
    let mut m = Measured::default();
    for p in pixels.iter().step_by(7) {
        let p = *p as u32;
        let c = [p >> 8 & 0xF8, p >> 3 & 0xFC, p << 3 & 0xF8];
        let y = (77 * c[0] + 150 * c[1] + 29 * c[2]) >> 8;
        m.pixels += 1;
        m.luminance += y;
        if y > 24 && c.iter().all(|c| *c < 240) {
            m.usable += 1;
            m.colours.iter_mut().zip(c).for_each(|(sum, c)| *sum += c);
        }
    }
    m
}

/// Mean luminance to reach
const TARGET: u32 = 110;

/// The next product after a picture made with `product`; the same when it is near enough. The picture's numbers grow
/// about with the root of the light, so the light goes with the square; half of the way at a time.
pub fn next_product(product: u32, m: &Measured) -> u32 {
    let mean = m.luminance / m.pixels.max(1);
    if mean.abs_diff(TARGET) <= 8 {
        return product;
    }
    let ratio = (TARGET * 256 / mean.max(1)).clamp(128, 384);
    (product * ratio / 256).clamp(LEAST, MOST)
}

/// The image processor's gains for red and blue, 64 for 1; green stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Balance {
    pub red: u16,
    pub blue: u16,
}
/// Where the stock firmware starts
pub const DAYLIGHT: Balance = Balance { red: 0xE6, blue: 0xD2 };
const GAINS: core::ops::RangeInclusive<u16> = 0x60..=0x1C0;

/// Goes a part of the way to a picture that is grey on the whole.
pub fn next_balance(b: Balance, m: &Measured) -> Balance {
    // A picture of few usable pixels says nothing
    if m.usable < m.pixels / 8 {
        return b;
    }
    let [red, green, blue] = m.colours.map(|c| (c / m.usable) as i32);
    let next = |gain: u16, mean: i32| {
        let off = green - mean;
        if off.abs() <= 2 {
            return gain;
        }
        let change = (gain as i32 * off / (4 * mean.max(1))).clamp(-16, 16);
        let change = if change == 0 { off.signum() } else { change };
        ((gain as i32 + change) as u16).clamp(*GAINS.start(), *GAINS.end())
    };
    Balance {
        red: next(b.red, red),
        blue: next(b.blue, blue),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows of the table at 0xA5354 in the stock firmware.
    #[test]
    fn exposures_as_in_the_stock_table() {
        for (lines, gain) in [
            (182, 16),
            (188, 16),
            (188, 30),
            (376, 16),
            (376, 23),
            (752, 23),
            (752, 200),
        ] {
            assert_eq!(
                Exposure::of(lines * gain, Mains::Hz50),
                Exposure {
                    lines: lines as u16,
                    gain: gain as u16
                }
            );
        }
        assert_eq!(Exposure::of(0, Mains::Hz50), Exposure { lines: 7, gain: 16 });
        assert_eq!(Exposure::of(u32::MAX, Mains::Hz60), Exposure { lines: 627, gain: 200 });
    }
    #[test]
    fn gains_of_the_sensor() {
        let reg = |gain| Exposure { lines: 1, gain }.gain_register();
        assert_eq!(
            [16, 17, 31, 32, 48, 64, 200].map(reg),
            [0, 1, 15, 0x10, 0x18, 0x20, 0x39]
        );
    }
    /// A sensor whose numbers go with the root of the light, and with the gains.
    #[test]
    fn both_settle() {
        for light in [1.0, 0.1, 4.0] {
            let (mut p, mut b) = (FIRST, DAYLIGHT);
            for _ in 0..60 {
                let c = |tint: f32, gain: u16| {
                    ((p as f32 * light * tint * gain as f32 / 200.0).sqrt() as u32).min(255) >> 3 & 31
                };
                let (r, g, bl) = (c(0.7, b.red), c(1.0, 200), c(1.2, b.blue));
                let m = measure(&[(r << 11 | g << 6 | bl) as u16; 700]);
                (p, b) = (next_product(p, &m), next_balance(b, &m));
                if p != MOST {
                    assert!(p > LEAST);
                }
            }
            let mean = (p as f32 * light).sqrt();
            assert!((90.0..135.0).contains(&mean), "{light}: {mean}");
            assert!(b.red > 0xE6 && b.blue < 0xD2, "{light}: {b:?}");
        }
    }
    #[test]
    fn dark_pictures_keep_their_balance() {
        let m = measure(&[0; 700]);
        assert_eq!(next_balance(DAYLIGHT, &m), DAYLIGHT);
        assert_eq!(next_product(MOST, &m), MOST);
    }
}
