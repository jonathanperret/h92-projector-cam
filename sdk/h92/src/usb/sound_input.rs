//! The microphone as a sound input of the computer: USB audio class 1.0, for which macOS, Linux and Windows have a driver.
//! (Class 2.0 is for more channels and higher rates than there are here, and older versions of Windows lack it.)
//!
//! **The clocks.** The computer asks for a packet each millisecond by its own clock, the samples come by the camera's. So
//! the endpoint is asynchronous: the packets have as many samples as have come, 22 or 23, and the computer follows. One
//! less or one more keeps the store between its limits; after a delay the packets are longer until it is made up for.
//!
//! **Who hears.** The microphone starts when the computer has opened the input *and* taken a packet, and when the app
//! shows the sign ([`crate::microphone::draw_sign`]). Until then, while it is muted, and while the app itself listens,
//! the packets are silence. It goes off when the computer closes the input, or takes nothing for a while.
use super::composite::{Descriptors, Function};
use super::{Bus, Speed};
use crate::microphone::{millihertz, ForComputer};
use usb_device::bus::UsbBusAllocator;
use usb_device::class_prelude::*;
use usb_device::control::{Recipient, Request, RequestType};
use usb_device::endpoint::{IsochronousSynchronizationType, IsochronousUsageType};

/// Of the usual rates, one that the converter nearly has: it gives 22058.8, 0.04 percent more. (For 16000 it gives
/// 15957.4, 0.27 percent less.)
const RATE: u32 = 22_050;
/// The setting of the second interface that has the endpoint
const OPEN: u8 = 1;
/// Samples in a packet, at most
const LONGEST: usize = 64;

// The parts that the computer sees: the microphone, a switch to mute it, the way to the computer
const MICROPHONE: u8 = 1;
const SWITCH: u8 = 2;
const WAY_OUT: u8 = 3;
// Requests, and what they are about
const SET_CUR: u8 = 0x01;
const GET_CUR: u8 = 0x81;
const MUTE: u8 = 1;

pub(crate) struct SoundInput {
    first: u8,
    end: EndpointIn<'static, Bus>,
    ear: ForComputer,
    /// The computer has chosen the setting with the endpoint; it has taken a packet since
    open: bool,
    taken: bool,
    muted: bool,
    /// The microphone did not start: not again before the input is closed and opened
    broken: bool,
    pace: Pace,
    /// The next packet, made while the one before waits for the computer
    packet: [i16; LONGEST],
    samples: usize,
}

impl SoundInput {
    pub fn new(bus: &'static UsbBusAllocator<Bus>) -> SoundInput {
        let end = bus.isochronous(
            IsochronousSynchronizationType::Asynchronous,
            IsochronousUsageType::Data,
            2 * LONGEST as u16,
            1,
        );
        SoundInput {
            first: 0,
            end,
            ear: ForComputer::new(),
            open: false,
            taken: false,
            muted: false,
            broken: false,
            pace: Pace::new(millihertz(RATE)),
            packet: [0; LONGEST],
            samples: 0,
        }
    }
    fn close(&mut self) {
        (self.open, self.taken, self.broken, self.samples) = (false, false, false, 0);
        self.rest();
    }
    fn rest(&mut self) {
        self.ear.stop();
        self.ear.listens(false);
    }
    /// Makes the next packet: sound, or silence of the same length.
    fn prepare(&mut self) {
        let listens = self.taken && !self.muted && !self.broken;
        let shown = self.ear.listens(listens);
        if !(listens && shown) {
            self.ear.stop();
        }
        let waiting = self.ear.waiting();
        let (n, ready) = self.pace.next(waiting);
        self.samples = n;
        let packet = &mut self.packet[..n];
        packet.fill(0);
        if listens && shown {
            // Without enough samples it only keeps the microphone on
            let to = if ready { packet } else { &mut [] };
            self.broken = self.ear.read(RATE, to).is_err();
        }
    }
    /// What a request is about: the mute switch, or nothing that is here
    fn is_mute(&self, r: &Request) -> bool {
        let [part, interface] = r.index.to_be_bytes();
        // Channel 0 is all of them
        interface == self.first && part == SWITCH && r.value == (MUTE as u16) << 8
    }
    fn is_ours(&self, r: &Request) -> bool {
        r.request_type == RequestType::Class && r.recipient == Recipient::Interface && r.index as u8 == self.first
    }
}

impl UsbClass<Bus> for SoundInput {
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if self.is_ours(&r) {
            let _ = match r.request {
                GET_CUR if self.is_mute(&r) => x.accept_with(&[self.muted as u8]),
                _ => x.reject(),
            };
        }
    }
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if self.is_ours(&r) {
            let _ = match (r.request, x.data()) {
                (SET_CUR, &[on]) if self.is_mute(&r) => {
                    self.muted = on != 0;
                    if self.muted {
                        // At once, and what was made for the next packet is not sent
                        self.packet.fill(0);
                        self.rest();
                    }
                    x.accept()
                }
                _ => x.reject(),
            };
        }
    }
    fn endpoint_in_complete(&mut self, e: EndpointAddress) {
        self.taken |= self.open && e == self.end.address();
    }
}

impl Function for SoundInput {
    fn interfaces(&self) -> u8 {
        2
    }
    fn place(&mut self, first: u8) {
        self.first = first;
    }
    fn describe(&self, d: &mut Descriptors) {
        const AUDIO: u8 = 1;
        const CONTROL: [u8; 3] = [AUDIO, 1, 0];
        const STREAMING: [u8; 3] = [AUDIO, 2, 0];
        const OF_INTERFACE: u8 = 0x24;
        const OF_ENDPOINT: u8 = 0x25;
        let streaming = self.first + 1;
        d.association(self.first, 2, [AUDIO, 0, 0]);

        d.interface(self.first, 0, CONTROL);
        // Header: version 1.0, length of the four together, one streaming interface
        d.write(OF_INTERFACE, &[1, 0, 1, 9 + 12 + 9 + 9, 0, 1, streaming]);
        // Input terminal: a microphone, one channel
        d.write(OF_INTERFACE, &[2, MICROPHONE, 0x01, 0x02, 0, 1, 0, 0, 0, 0]);
        // Feature unit: mute, for all channels together
        d.write(OF_INTERFACE, &[6, SWITCH, MICROPHONE, 1, MUTE, 0, 0]);
        // Output terminal: USB
        d.write(OF_INTERFACE, &[3, WAY_OUT, 0x01, 0x01, 0, SWITCH, 0]);

        // At rest, without bandwidth
        d.interface(streaming, 0, STREAMING);
        d.interface(streaming, OPEN, STREAMING);
        // Numbers, about 13 ms old
        d.write(OF_INTERFACE, &[1, WAY_OUT, 13, 1, 0]);
        // One channel, 2 bytes, 16 bits, one rate
        let [a, b, c, _] = RATE.to_le_bytes();
        d.write(OF_INTERFACE, &[2, 1, 1, 2, 16, 1, a, b, c]);
        // Every millisecond: each frame, or each eighth part of one
        let interval = if d.speed() == Speed::High { 4 } else { 1 };
        d.endpoint(&self.end, 2 * LONGEST as u16, interval, &[0, 0]);
        d.write(OF_ENDPOINT, &[1, 0, 0, 0, 0]);
    }
    fn setting(&mut self, _: &Bus, interface: u8, setting: u8) {
        if interface == self.first + 1 {
            self.close();
            self.open = setting == OPEN;
        }
    }
    fn work(&mut self, _: &Bus) {
        while self.open {
            if self.samples == 0 {
                self.prepare();
            }
            let mut bytes = [0; 2 * LONGEST];
            for (to, sample) in bytes.as_chunks_mut().0.iter_mut().zip(&self.packet) {
                *to = sample.to_le_bytes();
            }
            if self.end.write(&bytes[..2 * self.samples]).is_err() {
                // The one before is still there
                break;
            }
            self.samples = 0;
        }
    }
}

/// How many samples go in each packet
struct Pace {
    /// In a second, in thousandths; what is left of it for the next packet
    millihertz: u64,
    rest: u64,
    /// Waits until enough samples are there
    filling: bool,
}
impl Pace {
    /// Never fewer than these stay, but for the blocks that come at once
    const MARGIN: usize = 64;
    fn new(millihertz: u64) -> Pace {
        Pace {
            millihertz,
            rest: 0,
            filling: true,
        }
    }
    /// For a packet: its length, and whether it is of sound. `waiting`: the samples there, and how many come at once.
    fn next(&mut self, waiting: Option<(usize, usize)>) -> (usize, bool) {
        self.rest += self.millihertz;
        let n = (self.rest / 1_000_000) as usize;
        self.rest %= 1_000_000;
        let Some((waiting, block)) = waiting else {
            self.filling = true;
            return (n, false);
        };
        let full = block + Self::MARGIN;
        if self.filling && waiting < full {
            return (n, false);
        }
        self.filling = false;
        let n = match waiting {
            w if w < Self::MARGIN / 2 => n - 1,
            // Two packets' worth of drift are left alone
            w if w > full + Self::MARGIN => (n + 1 + (w - full - Self::MARGIN) / (block / 2)).min(LONGEST),
            _ => n,
        };
        self.filling = waiting < n;
        (n, !self.filling)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BLOCK: usize = 224;
    /// Packets for a computer whose clock is `ppm` faster: how many samples waited, and the lengths.
    fn run(ppm: i64, packets: u64, late: Option<u64>) -> Vec<(usize, usize, bool)> {
        let mut pace = Pace::new(22_058_823);
        let (mut waiting, mut blocks) = (0, 0);
        let mut out = vec![];
        for i in 0..packets {
            if late.is_some_and(|l| (l..l + 100).contains(&i)) {
                continue;
            }
            // Nanoseconds by the camera's clock
            let now = i as i64 * (1_000_000 - ppm);
            let came = (now as u64 * 22_058_823 / 1_000_000_000_000) as usize / BLOCK;
            waiting += (came - blocks) * BLOCK;
            blocks = came;
            let (n, sound) = pace.next(Some((waiting, BLOCK)));
            waiting -= if sound { n } else { 0 };
            out.push((waiting, n, sound));
        }
        out
    }
    use alloc::{vec, vec::Vec};
    #[test]
    fn follows_either_clock() {
        for ppm in [-1000, -100, 0, 100, 1000] {
            let all = run(ppm, 200_000, None);
            let sound = &all[30..];
            assert!(sound.iter().all(|p| p.2), "a gap at {ppm}");
            assert!(sound.iter().all(|p| (21..=24).contains(&p.1)), "{ppm}");
            assert!(sound.iter().all(|p| p.0 < 2 * BLOCK), "{ppm}");
        }
    }
    #[test]
    fn makes_up_for_a_delay() {
        let all = run(0, 2000, Some(500));
        assert!(all[30..].iter().all(|p| p.2 && p.1 <= LONGEST));
        assert!(all[500].0 > 2000 && all[1200].0 < 2 * BLOCK, "{:?}", all[1200]);
    }
}
