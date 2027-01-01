//! The H92 SDK's own loader: takes an app from the computer over the serial port, checks it, and starts it. For
//! `tools/run_app.py`, which has the other half ([`usb_loader.py`](../../../../tools/usb_loader.py)). Nothing of it needs the flash.
//!
//! The computer asks, the camera answers, one thing at a time. Numbers have their low byte first, CRCs are those of zlib.
//!
//! | Question | |
//! |---|---|
//! | 0 | `H92>` |
//! | 4 | Operation, then the number of the question, which comes back in the answer, then 0, 0 |
//! | 8, 12 | Two numbers |
//! | 16 | CRC-32 of the bytes before |
//! | 20 | For `P` only: data, then its CRC-32 |
//!
//! | Operation | Numbers | Answer's value |
//! |---|---|---|
//! | `I` | | The largest image that there is room for |
//! | `B` | Size | The size. A new image begins, all zeros; the one before is forgotten |
//! | `P` | Offset, length of the data, 4096 at most | End of the data |
//! | `G` | Entry point, CRC-32 of the whole image | That CRC. The image goes to address 0 and starts |
//! | `D` | "8006", its complement | 0. The BootROM's download mode starts |
//!
//! Answer: `H92<`, state ([`State`]), number of the question, 0, 0, value, CRC-32 of the bytes before.
//!
//! A question that is damaged gets no answer, and what is left of one that was cut short is forgotten after
//! [`SILENCE`]: the computer asks again.
use crate::program::{Program, LARGEST, TAIL};
use crate::Micros;
use alloc::vec::Vec;

const QUESTION: &[u8; 4] = b"H92>";
const ANSWER: &[u8; 4] = b"H92<";
const HEAD: usize = 20;
const MOST: usize = 4096;
#[cfg_attr(not(target_os = "none"), allow(dead_code))] // the camera's part only
const SILENCE: Micros = Micros::from_millis(500);
const DOWNLOAD: u32 = u32::from_le_bytes(*b"8006");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum State {
    /// Unknown, out of order, or outside of the image
    Refused = 0,
    Done = 1,
    WrongCrc = 2,
    TooLarge = 3,
}

/// CRC-32 as of zlib, going on from `crc`, which begins and ends with [`!0`](u32) and its complement.
pub(crate) fn crc32(crc: u32, d: &[u8]) -> u32 {
    d.iter().fold(crc, |c, b| {
        (0..8).fold(c ^ *b as u32, |c, _| c >> 1 ^ 0xEDB8_8320 & (c & 1).wrapping_neg())
    })
}
fn crc_of(d: &[u8]) -> u32 {
    !crc32(!0, d)
}
fn word(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

type Reply = [u8; 16];
/// What to do once the answer has gone
enum Then {
    GoOn,
    Start(Program),
    Download,
}

/// The conversation, without the hardware.
#[derive(Default)]
struct Talk {
    input: Vec<u8>,
    /// The image under way: its size, and its words with room for `exec`
    image: Option<(usize, Vec<u32>)>,
}
impl Talk {
    /// Answers the next question that is there as a whole.
    fn next(&mut self) -> Option<(Reply, Then)> {
        loop {
            let start = (0..self.input.len()).find(|i| {
                let d = &self.input[*i..];
                d.starts_with(&QUESTION[..d.len().min(4)])
            });
            self.input.drain(..start.unwrap_or(self.input.len()));
            let head = self.input.get(..HEAD)?;
            let length = if head[4] == b'P' { word(head, 12) as usize } else { 0 };
            if crc_of(&head[..16]) != word(head, 16) || length > MOST {
                self.input.remove(0);
                continue;
            }
            let end = if head[4] == b'P' { HEAD + length + 4 } else { HEAD };
            if self.input.len() < end {
                return None;
            }
            let question: Vec<u8> = self.input.drain(..end).collect();
            let (state, value, then) = self.answer(&question);
            let mut a = [0; 16];
            a[..4].copy_from_slice(ANSWER);
            (a[4], a[5]) = (state as u8, question[5]);
            a[8..12].copy_from_slice(&value.to_le_bytes());
            let crc = crc_of(&a[..12]);
            a[12..].copy_from_slice(&crc.to_le_bytes());
            return Some((a, then));
        }
    }
    fn answer(&mut self, q: &[u8]) -> (State, u32, Then) {
        let (a, b) = (word(q, 8), word(q, 12));
        let no = |state, value| (state, value, Then::GoOn);
        match q[4] {
            b'I' => no(State::Done, room()),
            b'B' => {
                self.image = None;
                if a == 0 || a > LARGEST {
                    return no(State::TooLarge, LARGEST);
                }
                let words = a.next_multiple_of(16) as usize / 4 + TAIL;
                let mut image = Vec::new();
                if image.try_reserve_exact(words).is_err() {
                    return no(State::TooLarge, room());
                }
                image.resize(words, 0);
                self.image = Some((a as usize, image));
                no(State::Done, a)
            }
            b'P' => {
                let data = &q[HEAD..HEAD + b as usize];
                if crc_of(data) != word(q, HEAD + data.len()) {
                    return no(State::WrongCrc, a);
                }
                let part = self
                    .bytes()
                    .and_then(|d| d.get_mut(a as usize..)?.get_mut(..data.len()));
                let Some(part) = part else { return no(State::Refused, a) };
                part.copy_from_slice(data);
                no(State::Done, a + b)
            }
            b'G' => {
                let Some(d) = self.bytes() else {
                    return no(State::Refused, 0);
                };
                if !a.is_multiple_of(4) || a as usize >= d.len() {
                    return no(State::Refused, a);
                }
                let crc = crc_of(d);
                if crc != b {
                    return no(State::WrongCrc, crc);
                }
                match self.image.take() {
                    Some((_, image)) => (State::Done, crc, Then::Start(Program { entry: a, image })),
                    None => no(State::Refused, 0),
                }
            }
            b'D' if (a, b) == (DOWNLOAD, !DOWNLOAD) => (State::Done, 0, Then::Download),
            _ => no(State::Refused, 0),
        }
    }
    fn bytes(&mut self) -> Option<&mut [u8]> {
        let (size, words) = self.image.as_mut()?;
        // SAFETY: the bytes of the words, of which there are more than `size` / 4
        Some(unsafe { core::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), *size) })
    }
}

#[cfg(target_os = "none")]
fn room() -> u32 {
    (crate::heap_free() as u32).saturating_sub(0x1_0000).min(LARGEST)
}
#[cfg(not(target_os = "none"))]
fn room() -> u32 {
    LARGEST
}

#[cfg(target_os = "none")]
mod camera {
    use super::*;
    use crate::usb::{disconnect, identity, Bus, Speed};
    use crate::{exec, rt, screen, sleep, Instant};
    use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
    use embedded_graphics::pixelcolor::Rgb565;
    use embedded_graphics::prelude::*;
    use embedded_graphics::text::Text;
    use gpcv2247f::{gpio, system, Peripherals};
    use usb_device::bus::UsbBusAllocator;
    use usbd_serial::SerialPort;

    const TEXT: &str = "Ready for an app\nfrom the computer.\n\nPower button: leave";
    /// Without a cable the loader ends after this
    const ALONE: Micros = Micros::from_secs(10);

    /// The loader, on a camera that has just been cleared of the app before.
    pub(crate) fn run(p: Peripherals) -> ! {
        // SAFETY: the light of the screen, taken once: nothing of the app is left
        let light = unsafe { p.pins.output(gpio::number('C', 5), false) };
        let mut screen = screen::Screen::new(p.display, p.image_conv, &p.pins, light, false);
        let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
        let _ = screen.clear(Rgb565::BLACK);
        let _ = Text::new(TEXT, Point::new(20, 90), style).draw(&mut screen);
        let _ = screen.show();

        let bus = UsbBusAllocator::new(Bus::new(p.usb, Speed::Full));
        let mut port = SerialPort::new_with_store(&bus, [0u8; 512], [0u8; 128]);
        let mut device = identity(&bus, "H92 loader").composite_with_iads().build();
        let mut talk = Talk::default();
        let (mut heard, mut with_cable) = (Instant::now(), Instant::now());
        // The button may still be held from what brought us here
        let mut armed = false;
        loop {
            device.poll(&mut [&mut port]);
            let mut packet = [0; 512];
            match port.read(&mut packet) {
                Ok(n) if n > 0 => {
                    talk.input.extend(&packet[..n]);
                    heard = Instant::now();
                }
                _ if heard.elapsed() > SILENCE => talk.input.clear(),
                _ => {}
            }
            if let Some((answer, then)) = talk.next() {
                let asked = Instant::now();
                let mut left = &answer[..];
                // Its flush too: the last bytes may wait in the port
                while (!left.is_empty() || port.flush().is_err()) && asked.elapsed() < SILENCE {
                    device.poll(&mut [&mut port]);
                    left = &left[port.write(left).unwrap_or(0)..];
                }
                if !matches!(then, Then::GoOn) {
                    let gone = Instant::now();
                    while gone.elapsed() < Micros::from_millis(100) {
                        device.poll(&mut [&mut port]);
                    }
                    disconnect();
                }
                match then {
                    Then::GoOn => {}
                    Then::Start(program) => exec::start(program, 0),
                    Then::Download => rt::download_mode(),
                }
                heard = Instant::now();
            }
            if system::external_power() {
                with_cable = Instant::now();
            }
            let button = system::power_button();
            armed |= !button;
            if button && armed || with_cable.elapsed() > ALONE {
                disconnect();
                while system::power_button() {
                    sleep(Micros::from_millis(10));
                }
                exec::leave()
            }
        }
    }
}
#[cfg(target_os = "none")]
pub(crate) use camera::run;

#[cfg(test)]
mod tests {
    use super::*;

    fn question(op: u8, a: u32, b: u32, data: Option<&[u8]>) -> Vec<u8> {
        let mut q = QUESTION.to_vec();
        q.extend([op, 9, 0, 0]);
        q.extend(a.to_le_bytes());
        q.extend(b.to_le_bytes());
        q.extend(crc_of(&q).to_le_bytes());
        if let Some(d) = data {
            q.extend(d);
            q.extend(crc_of(d).to_le_bytes());
        }
        q
    }
    fn ask(t: &mut Talk, q: &[u8]) -> Option<(u8, u32, Then)> {
        t.input.extend(q);
        let (a, then) = t.next()?;
        assert_eq!((&a[..4], a[5], word(&a, 12)), (&ANSWER[..], 9, crc_of(&a[..12])));
        Some((a[4], word(&a, 8), then))
    }
    fn state(t: &mut Talk, q: &[u8]) -> Option<u8> {
        ask(t, q).map(|a| a.0)
    }
    const DATA: [u8; 21] = [5; 21];
    fn put(at: u32) -> Vec<u8> {
        question(b'P', at, 21, Some(&DATA))
    }

    #[test]
    fn the_usual_course() {
        assert_eq!(crc_of(b"123456789"), 0xCBF4_3926);
        let t = &mut Talk::default();
        assert_eq!(state(t, &question(b'B', 40, 0, None)), Some(1));
        let (state, value, _) = ask(t, &put(3)).unwrap();
        assert_eq!((state, value), (1, 24));
        let mut whole = [0; 40];
        whole[3..24].copy_from_slice(&DATA);
        // A wrong CRC starts nothing, and the image stays
        assert!(matches!(ask(t, &question(b'G', 4, 1, None)), Some((2, _, Then::GoOn))));
        let go = question(b'G', 4, crc_of(&whole), None);
        let Some((1, _, Then::Start(p))) = ask(t, &go) else {
            panic!()
        };
        assert_eq!((p.entry, p.image.len(), p.image[1]), (4, 12 + TAIL, 0x0505_0505));
        assert_eq!(super::super::tests::zeros(&p.image[6..]), true);
        assert!(matches!(ask(t, &go), Some((0, _, Then::GoOn))));
    }
    #[test]
    fn what_is_refused() {
        let t = &mut Talk::default();
        assert_eq!(state(t, &put(0)), Some(0));
        assert_eq!(state(t, &question(b'B', 0, 0, None)), Some(3));
        assert_eq!(state(t, &question(b'B', LARGEST + 1, 0, None)), Some(3));
        assert_eq!(state(t, &question(b'B', 40, 0, None)), Some(1));
        for at in [20, 40, 41, u32::MAX] {
            assert_eq!(state(t, &put(at)), Some(0));
        }
        assert_eq!(state(t, &question(b'G', 2, 0, None)), Some(0));
        assert_eq!(state(t, &question(b'G', 40, 0, None)), Some(0));
        assert_eq!(state(t, &question(b'D', DOWNLOAD, DOWNLOAD, None)), Some(0));
        assert!(matches!(
            ask(t, &question(b'D', DOWNLOAD, !DOWNLOAD, None)),
            Some((1, 0, Then::Download))
        ));
        let mut q = put(0);
        q[30] ^= 1;
        assert_eq!(state(t, &q), Some(2));
    }
    #[test]
    fn noise_and_pieces() {
        let t = &mut Talk::default();
        let q = question(b'B', 40, 0, None);
        for n in 1..q.len() {
            assert_eq!(state(t, &q[..n]), None);
            assert_eq!(state(t, &q[n..]), Some(1));
        }
        // One cut short, then a whole one, without the silence between them
        assert_eq!(state(t, &[b"noise H92>H9", &q[..11], &q[..]].concat()), Some(1));
        let mut bad = q.clone();
        for at in 0..bad.len() {
            bad[at] ^= 0x10;
            assert_eq!(state(t, &bad), None);
            assert_eq!(state(t, &q), Some(1), "{at}");
            bad[at] ^= 0x10;
        }
        // A length that is too large is not waited for
        assert_eq!(state(t, &question(b'P', 0, MOST as u32 + 1, None)), None);
        assert_eq!(state(t, &q), Some(1));
        assert!(t.input.is_empty());
    }
}
