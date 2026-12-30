//! What is done to a photo before it is kept.
use alloc::format;
use alloc::string::String;
use h92::image::{Error, Image};

/// What the image sensor gives: a photo or video is never larger than this.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// Its middle, which fills the screen
    #[default]
    Middle,
    /// All of it
    Whole,
}
impl Size {
    /// In the order of the settings' values
    pub const ALL: [Size; 2] = [Size::Middle, Size::Whole];
    pub fn of(setting: u8) -> Size {
        Size::ALL[setting as usize % Size::ALL.len()]
    }
    pub fn zooms(self) -> &'static [Zoom; 4] {
        match self {
            Size::Middle => &ZOOMS,
            Size::Whole => &WHOLE_ZOOMS,
        }
    }
    /// Width and height of a photo without zoom, and of a video.
    pub fn pixels(self) -> (usize, usize) {
        self.zooms()[0].photo
    }
}
pub fn label((w, h): (usize, usize)) -> String {
    format!("{w}×{h}")
}

/// What the zoom takes from the middle of a photo, and of a live picture. A photo's width must be a multiple of 16, or
/// the stock firmware does not show it.
pub struct Zoom {
    pub label: &'static str,
    pub photo: (usize, usize),
    pub live: (usize, usize),
}
const fn zoom(label: &'static str, photo: (usize, usize), live: (usize, usize)) -> Zoom {
    Zoom { label, photo, live }
}
/// The photo keeps the pixels that are there: it is not enlarged. The first is all of it.
static ZOOMS: [Zoom; 4] = [
    zoom("1×", (960, 720), (320, 240)),
    zoom("1.5×", (640, 480), (214, 160)),
    zoom("2×", (480, 360), (160, 120)),
    zoom("3×", (320, 240), (106, 80)),
];

static WHOLE_ZOOMS: [Zoom; 4] = [
    zoom("1×", (1280, 720), (320, 180)),
    zoom("1.5×", (848, 480), (212, 120)),
    zoom("2×", (640, 360), (160, 90)),
    zoom("3×", (432, 240), (108, 60)),
];

/// The middle of a picture, `width` x `height` pixels in lines of `from_width`.
pub fn middle(from: &[u16], from_width: usize, (width, height): (usize, usize)) -> Result<Image, Error> {
    let mut to = Image::new(width, height)?;
    let left = (from_width - width) / 2;
    let above = (from.len() / from_width - height) / 2;
    let lines = from.chunks_exact(from_width).skip(above);
    for (to, from) in to.pixels_mut().chunks_exact_mut(width).zip(lines) {
        to.copy_from_slice(&from[left..left + width]);
    }
    Ok(to)
}

/// A change of all the colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Grey,
    Sepia,
    Negative,
    Strong,
    Warm,
    Cold,
}
impl Effect {
    pub const ALL: [Effect; 7] = [
        Effect::None,
        Effect::Grey,
        Effect::Sepia,
        Effect::Negative,
        Effect::Strong,
        Effect::Warm,
        Effect::Cold,
    ];
    fn of(self, [r, g, b]: [i32; 3]) -> [i32; 3] {
        let light = (77 * r + 150 * g + 29 * b) >> 8;
        match self {
            Effect::None => [r, g, b],
            Effect::Grey => [light; 3],
            Effect::Sepia => [light * 9 / 8 + 12, light * 15 / 16, light * 11 / 16],
            Effect::Negative => [255 - r, 255 - g, 255 - b],
            Effect::Strong => [r, g, b].map(|c| light + (c - light) * 7 / 4),
            Effect::Warm => [r * 5 / 4, g, b * 3 / 4],
            Effect::Cold => [r * 3 / 4, g, b * 5 / 4],
        }
    }
    /// The new pixel for an old one.
    pub fn pixel(self, p: u16) -> u16 {
        let (r, g, b) = (p as i32 >> 11, p as i32 >> 5 & 63, p as i32 & 31);
        let [r, g, b] = self
            .of([r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2])
            .map(|c| c.clamp(0, 255) as u16);
        // Green has a bit more, which would tint a grey
        let g = if self == Effect::Grey { r >> 3 << 3 | r >> 5 } else { g };
        (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zooms() {
        for size in Size::ALL {
            let (w, h) = size.pixels();
            for z in size.zooms() {
                // Nearly the same shape, as the width is a multiple of 16
                let wide = (z.photo.0 * h).abs_diff(z.photo.1 * w);
                assert!(z.photo.0 % 16 == 0 && wide <= 16 * h, "{}", z.label);
                let live = (z.live.0 * z.photo.1).abs_diff(z.live.1 * z.photo.0);
                assert!(live <= 2 * z.photo.0, "{}", z.label);
            }
        }
        let from: alloc::vec::Vec<u16> = (0..48).collect();
        assert_eq!(
            middle(&from, 8, (4, 2)).unwrap().pixels(),
            [18, 19, 20, 21, 26, 27, 28, 29]
        );
    }
    #[test]
    fn effects() {
        for p in [0, 0xFFFF, 0x1234, 0xF800] {
            assert_eq!(Effect::None.pixel(p), p);
            assert_eq!(Effect::Negative.pixel(Effect::Negative.pixel(p)), p);
        }
        assert_eq!(Effect::Strong.pixel(0xFFFF), 0xFFFF);
        let grey = Effect::Grey.pixel(0xF800);
        assert_eq!((grey >> 11, grey >> 5 & 63, grey & 31), (9, 18, 9));
    }
}
