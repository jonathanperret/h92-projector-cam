//! What is in front of the camera: the pictures that the emulated image sensor takes.
use crate::pixels::Line;

#[derive(Clone, Default)]
pub enum Scene {
    /// Colour bars, a grey ramp, a red corner at the top left, and a white square that goes from left to right
    #[default]
    Test,
    /// The same picture again and again, until another takes its place
    Still(Picture),
}

/// Red, green and blue, one byte each
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

/// White, yellow, cyan, green, magenta, red, blue, black
const BARS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [0, 0, 0],
];
/// Pictures that the white square of the test picture takes to come back
const ROUND: u64 = 64;

impl Picture {
    pub fn new(width: usize, height: usize, rgb: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 || rgb.len() != 3 * width * height {
            return Err("the size of the picture does not fit its data".into());
        }
        Ok(Picture { width, height, rgb })
    }

    /// A binary PPM file (P6, 8 bits per colour)
    pub fn from_ppm(d: &[u8]) -> Result<Self, String> {
        let mut at = 0;
        let mut words = Vec::new();
        while words.len() < 4 {
            match d.get(at) {
                None => return Err("not a complete PPM file".into()),
                Some(b'#') => at += d[at..].iter().take_while(|b| **b != b'\n').count(),
                Some(b) if b.is_ascii_whitespace() => at += 1,
                Some(_) => {
                    let n = d[at..].iter().take_while(|b| !b.is_ascii_whitespace());
                    let n = n.count();
                    words.push(String::from_utf8_lossy(&d[at..at + n]).into_owned());
                    at += n;
                }
            }
        }
        if words[0] != "P6" || words[3] != "255" {
            return Err("the picture must be a binary PPM file (P6) with 8 bits per colour".into());
        }
        let size = |w: &str| w.parse::<usize>().map_err(|e| e.to_string());
        let (w, h) = (size(&words[1])?, size(&words[2])?);
        let n = w.saturating_mul(h).saturating_mul(3);
        let rgb = d.get(at + 1..).and_then(|d| d.get(..n));
        Picture::new(w, h, rgb.ok_or("not a complete PPM file")?.to_vec())
    }

    fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let at = 3 * (y * self.width + x);
        [self.rgb[at], self.rgb[at + 1], self.rgb[at + 2]]
    }
}

impl Scene {
    /// Picture number `n`, filling `width` x `height`; what does not fit the proportions `shape` is cut off evenly.
    pub fn take(&self, n: u64, width: usize, height: usize, shape: (usize, usize)) -> Vec<Line> {
        let of = |pixel: &dyn Fn(usize, usize) -> [u8; 3]| {
            (0..height)
                .map(|y| Line {
                    yuv: false,
                    pixels: (0..width).map(|x| pixel(x, y)).collect(),
                })
                .collect()
        };
        match self {
            Scene::Test => of(&|x, y| test_pixel(n, x, y, width, height)),
            Scene::Still(p) => {
                let w = p.width.min(p.height * shape.0 / shape.1).max(1);
                let h = p.height.min(p.width * shape.1 / shape.0).max(1);
                let (left, top) = ((p.width - w) / 2, (p.height - h) / 2);
                of(&|x, y| p.pixel(left + x * w / width, top + y * h / height))
            }
        }
    }
}

fn test_pixel(n: u64, x: usize, y: usize, width: usize, height: usize) -> [u8; 3] {
    let side = height / 8;
    let left = (n % ROUND) as usize * (width - side) / ROUND as usize;
    if x < side && y < side {
        return [200, 30, 30];
    }
    if (left..left + side).contains(&x) && (5 * side..6 * side).contains(&y) {
        return [255; 3];
    }
    if y < 4 * side {
        BARS[x * 8 / width]
    } else if y < 6 * side {
        [40, 70, 110]
    } else {
        [(x * 255 / width) as u8; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_cut_to_shape() {
        // 4 x 1: red, green, blue, white, taken with a square shape: only one of the two in the middle stays
        let ppm = b"P6 # size\n4 1\n255\n\xff\0\0\0\xff\0\0\0\xff\xff\xff\xff";
        let s = Scene::Still(Picture::from_ppm(ppm).unwrap());
        let l = s.take(0, 2, 2, (1, 1));
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].pixels, [[0, 255, 0]; 2]);
        assert_eq!(s.take(0, 4, 1, (4, 1))[0].pixels[3], [255; 3]);
        assert!(Picture::from_ppm(b"P6 4 1 255 ").is_err());
    }
}
