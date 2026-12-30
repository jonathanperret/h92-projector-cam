//! What a program on the computer does with the camera over USB, for the tests: each call runs the camera until it has
//! its answer.
use crate::machine::{Machine, Stop};
pub use crate::periph::usb::Speed;
pub use crate::periph::usb_host::{
    get_descriptor, Device, Endpoint, Failure, Outcome, Stream, Transfer,
};

/// Bit of the power inputs that tells of a cable
const CABLE: u32 = 1 << 2;
const STEP: f64 = 0.0002;

impl Machine {
    /// Puts in the cable to a computer. It enumerates every device that the camera shows from now on.
    pub fn plug_in_computer(&mut self) {
        self.bus.per.usb.computer = true;
        self.bus.per.sys.power |= CABLE;
    }
    /// Waits for a device to be configured.
    pub fn enumerated(&mut self, seconds: f64) -> Result<Device, String> {
        self.usb_until(seconds, |m| m.bus.per.usb.host.device.is_some())?;
        let host = &self.bus.per.usb.host;
        let why = || host.failed.clone().unwrap_or("no device".into());
        host.device.clone().ok_or_else(why)
    }
    /// Runs until `done`, or for `seconds`. An error if the camera stops.
    pub fn usb_until(
        &mut self,
        seconds: f64,
        done: impl Fn(&Machine) -> bool,
    ) -> Result<bool, String> {
        let mut left = seconds;
        while !done(self) {
            if left <= 0.0 {
                return Ok(false);
            }
            match self.run_for(STEP) {
                Stop::Limit => left -= STEP,
                s => return Err(format!("the camera stopped: {s:?}")),
            }
        }
        Ok(true)
    }
    /// One transfer, given up after `seconds`: what has come until then, or `Timeout` if that is nothing.
    pub fn usb_transfer(&mut self, address: u8, transfer: Transfer, seconds: f64) -> Outcome {
        let id = self.bus.per.usb.host.submit(address, transfer);
        let mut left = seconds;
        loop {
            if let Some(o) = self.bus.per.usb.host.outcome(id) {
                return o;
            }
            if left <= 0.0 {
                let got = self.bus.per.usb.host.cancel(id);
                return Some(got).filter(|d| !d.is_empty()).ok_or(Failure::Timeout);
            }
            left -= STEP;
            match self.run_for(STEP) {
                Stop::Limit => {}
                // The chip restarts, so the device goes
                Stop::Reset => return Err(Failure::Gone),
                s => panic!("the camera stopped: {s:?}"),
            }
        }
    }
    /// Chooses an alternate setting of an interface.
    pub fn set_interface(&mut self, interface: u8, setting: u8) -> Outcome {
        self.control_out([1, 11, setting, 0, interface, 0], &[])
    }
    /// The packets of an isochronous endpoint for `seconds`, one for each frame of `frame` nanoseconds.
    pub fn usb_stream(
        &mut self,
        address: u8,
        frame: u64,
        seconds: f64,
    ) -> Result<Vec<Option<Vec<u8>>>, String> {
        self.bus.per.usb.host.open(address, frame);
        self.usb_until(seconds, |_| false)?;
        let stream = self.bus.per.usb.host.close();
        Ok(stream.map_or(vec![], |s| s.packets))
    }
    /// The whole pictures that a webcam sends in `seconds`, without the one that was on its way at the start. From the USB
    /// video class 1.0, 2.4.3.3.
    pub fn usb_pictures(&mut self, address: u8, seconds: f64) -> Result<Vec<Vec<u8>>, String> {
        self.start_pictures(address);
        self.usb_until(seconds, |_| false)?;
        self.end_pictures()
    }
    /// As `usb_pictures`, while the computer does other things: from here to `end_pictures`.
    pub fn start_pictures(&mut self, address: u8) {
        let speed = self.bus.per.usb.host.device.as_ref().map(|d| d.speed);
        let frame = match speed {
            Some(Speed::Full) => 1_000_000,
            _ => 125_000,
        };
        self.bus.per.usb.host.open(address, frame);
    }
    pub fn end_pictures(&mut self) -> Result<Vec<Vec<u8>>, String> {
        let stream = self.bus.per.usb.host.close();
        let packets = stream.map_or(vec![], |s| s.packets);
        // The first one may have begun before
        let (mut found, mut picture, mut whole) = (vec![], vec![], false);
        let mut last = None;
        for p in packets.into_iter().flatten() {
            let head = p[0] as usize;
            if head < 2 || head > p.len() || p[1] & 0x80 == 0 {
                return Err(format!(
                    "not a video packet: {:x?}",
                    &p[..head.min(p.len())]
                ));
            }
            let number = p[1] & 1;
            if last.replace(number).is_some_and(|n| n != number) {
                if !picture.is_empty() {
                    return Err("a picture without an end".into());
                }
                whole = true;
            }
            picture.extend(&p[head..]);
            if p[1] & 2 != 0 {
                let d = std::mem::take(&mut picture);
                if whole {
                    found.push(d);
                }
            }
        }
        Ok(found)
    }
    pub fn control_in(&mut self, setup: [u8; 8]) -> Outcome {
        self.usb_transfer(0, Transfer::Control(setup, vec![]), 6.0)
    }
    /// `setup` without its length, which is that of `data`
    pub fn control_out(&mut self, setup: [u8; 6], data: &[u8]) -> Outcome {
        let mut whole = [0; 8];
        whole[..6].copy_from_slice(&setup);
        whole[6..].copy_from_slice(&(data.len() as u16).to_le_bytes());
        self.usb_transfer(0, Transfer::Control(whole, data.to_vec()), 6.0)
    }
    /// Up to `n` bytes from a bulk or interrupt endpoint, `address` with its bit 7
    pub fn usb_in(&mut self, address: u8, n: usize, seconds: f64) -> Outcome {
        self.usb_transfer(address, Transfer::In(n), seconds)
    }
    pub fn usb_out(&mut self, address: u8, data: &[u8], seconds: f64) -> Outcome {
        self.usb_transfer(address, Transfer::Out(data.to_vec(), false), seconds)
    }
}
