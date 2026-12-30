//! The computer at the other end of the USB cable: it notices the device, resets the bus, enumerates it as an
//! operating system does, then does the transfers it is asked for. From the USB 2.0 specification, chapters 7 to 9.
//!
//! One packet for each pipe every 12 microseconds at high speed: seen on the camera, 512 bytes each time with DMA. GUESSES:
//! every 50 microseconds at full speed, about what a real bus does; the same pace for all pipes and lengths; but
//! at high speed those of endpoint 0 come 1 microsecond after each other, and again if refused. Errors on
//! the cable and data toggles are not modelled, and frames only for isochronous endpoints, one packet in each.
use super::usb::{Answer, Speed, Usb};
use std::collections::{BTreeMap, VecDeque};

const NS_PER_MS: u64 = 1_000_000;
/// The specification's times: a connection is debounced, then the reset, then the device recovers
const DEBOUNCE: u64 = 100 * NS_PER_MS;
const RESET: u64 = 20 * NS_PER_MS;
/// Between two packets of a pipe, at full and at high speed
const ROUNDS: [u64; 2] = [50_000, 12_000];
/// Between two packets that go to an isochronous endpoint: a frame, as all our descriptors ask for
const FRAME: u64 = NS_PER_MS;
/// The same for endpoint 0 at high speed, whose packets are short
const SHORT: u64 = 1000;
/// A computer gives up a request after this
const PATIENCE: u64 = 5000 * NS_PER_MS;
const CONTROL_PACKET: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Stall,
    Timeout,
    /// The device went away
    Gone,
    /// A packet longer than the endpoint may send
    TooLong,
}
pub type Outcome = Result<Vec<u8>, Failure>;

#[derive(Debug, Clone)]
pub enum Transfer {
    /// The set-up packet, and the data to send if it goes that way
    Control([u8; 8], Vec<u8>),
    /// Up to so many bytes, or to the first short packet or stall
    In(usize),
    /// Ends with an empty packet if asked
    Out(Vec<u8>, bool),
}

struct Job {
    id: u64,
    transfer: Transfer,
    started: u64,
    /// Control transfers: 0 set-up, 1 data, 2 status
    stage: u8,
    sent: usize,
    /// When the last packet went, to an isochronous endpoint
    last: u64,
    ended: bool,
    got: Vec<u8>,
}

/// What the computer knows of the device once it is configured
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub speed: Speed,
    pub descriptor: Vec<u8>,
    pub configuration: Vec<u8>,
    /// Those that the device's descriptor names: maker, product, serial number
    pub strings: [Option<String>; 3],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    /// Bit 7: to the computer
    pub address: u8,
    /// 1 isochronous, 2 bulk, 3 interrupt
    pub kind: u8,
    pub largest: usize,
}
impl Endpoint {
    /// Whether the specification allows its packet size at this speed (5.6.3, 5.7.3, 5.8.3)
    fn allowed(&self, speed: Speed) -> bool {
        match (self.kind, speed) {
            (1, Speed::Full) => self.largest <= 1023,
            (2, Speed::Full) => [8, 16, 32, 64].contains(&self.largest),
            (3, Speed::Full) => self.largest <= 64,
            (2, Speed::High) => self.largest == 512,
            (_, Speed::High) => self.largest <= 1024,
            _ => false,
        }
    }
}
impl Device {
    /// Vendor and product
    pub fn id(&self) -> (u16, u16) {
        let word = |i: usize| u16::from_le_bytes([self.descriptor[i], self.descriptor[i + 1]]);
        (word(8), word(10))
    }
    pub fn endpoints(&self) -> Vec<Endpoint> {
        let mut found = vec![];
        let mut d = &self.configuration[..];
        while d.len() > 1 && (2..=d.len()).contains(&(d[0] as usize)) {
            let (one, rest) = d.split_at(d[0] as usize);
            if one[1] == 5 && one.len() >= 7 {
                found.push(Endpoint {
                    address: one[2],
                    kind: one[3] & 3,
                    largest: u16::from_le_bytes([one[4], one[5]]) as usize & 0x7ff,
                });
            }
            d = rest;
        }
        found
    }
}

/// What a computer hears while it has an isochronous endpoint open
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    address: u8,
    /// Length of a frame by the camera's clock, in nanoseconds: the two clocks are never quite the same
    frame: u64,
    next: u64,
    /// One for each frame; `None` if the device sent nothing
    pub packets: Vec<Option<Vec<u8>>>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Link {
    #[default]
    Nothing,
    /// Since when
    Seen(u64),
    Reset(u64),
    Ready,
}

#[derive(Default)]
pub struct Host {
    /// Nanoseconds
    now: u64,
    round: u64,
    /// The last packet of a control transfer that goes on, at high speed
    control: Option<u64>,
    link: Link,
    speed: Option<Speed>,
    pipes: BTreeMap<u8, VecDeque<Job>>,
    outcomes: BTreeMap<u64, Outcome>,
    stream: Option<Stream>,
    next: u64,
    /// The request of the enumeration that runs, and its step
    asked: Option<(u64, usize)>,
    known: Vec<Vec<u8>>,
    /// The port or a hub on the way has full speed only
    pub full_speed: bool,
    /// The device, once it is configured
    pub device: Option<Device>,
    /// Why the enumeration ended without
    pub failed: Option<String>,
    /// How often a device went away
    pub unplugged: u32,
}

/// The steps of the enumeration, and the descriptor that each asks for
const STEPS: [Step; 10] = [
    Step::Get(0x100, 64),
    Step::Address,
    Step::Get(0x100, 18),
    Step::Get(0x200, 9),
    Step::Whole,
    Step::Get(0x300, 255),
    Step::Name(14),
    Step::Name(15),
    Step::Name(16),
    Step::Configure,
];
enum Step {
    Get(u16, u16),
    Address,
    Whole,
    /// The string whose number is at this place of the device's descriptor
    Name(usize),
    Configure,
}
const DESCRIPTOR: usize = 2;
const CONFIGURATION: usize = 4;
const LANGUAGES: usize = 5;

pub fn get_descriptor(what: u16, language: u16, length: u16) -> [u8; 8] {
    let ([v0, v1], [i0, i1], [l0, l1]) = (
        what.to_le_bytes(),
        language.to_le_bytes(),
        length.to_le_bytes(),
    );
    [0x80, 6, v0, v1, i0, i1, l0, l1]
}

impl Host {
    /// Queues a transfer; `address` as in the endpoint's descriptor. Those of one endpoint are done in order.
    pub fn submit(&mut self, address: u8, transfer: Transfer) -> u64 {
        self.next += 1;
        let job = Job {
            id: self.next,
            transfer,
            started: self.now,
            stage: 0,
            sent: 0,
            last: 0,
            ended: false,
            got: vec![],
        };
        self.pipes.entry(address).or_default().push_back(job);
        self.next
    }
    pub fn done(&self, id: u64) -> bool {
        self.outcomes.contains_key(&id)
    }
    pub fn outcome(&mut self, id: u64) -> Option<Outcome> {
        self.outcomes.remove(&id)
    }
    /// Gives a transfer up. What it had received, if anything.
    pub fn cancel(&mut self, id: u64) -> Vec<u8> {
        for q in self.pipes.values_mut() {
            if let Some(i) = q.iter().position(|j| j.id == id) {
                return q.remove(i).unwrap().got;
            }
        }
        vec![]
    }

    /// Asks an isochronous endpoint for a packet every `frame` nanoseconds from now on, until `close`.
    pub fn open(&mut self, address: u8, frame: u64) {
        self.stream = Some(Stream {
            address,
            frame,
            next: self.now + frame,
            packets: vec![],
        });
    }
    pub fn close(&mut self) -> Option<Stream> {
        self.stream.take()
    }
    fn frames(&mut self, usb: &mut Usb) {
        let Some(s) = &mut self.stream else { return };
        let ends = self.device.iter().flat_map(Device::endpoints);
        let Some(e) = ends
            .filter(|e| e.kind == 1)
            .find(|e| e.address == s.address)
        else {
            return;
        };
        while self.now >= s.next {
            s.next += s.frame;
            s.packets
                .push(usb.give_isochronous(e.address & 15, e.largest));
        }
    }

    pub fn advance(&mut self, usb: &mut Usb, cycles: u64, hz: u64) {
        self.now += cycles * 1_000_000_000 / hz;
        if !usb.connected() {
            if self.link != Link::Nothing {
                self.gone();
            }
            return;
        }
        if self.link == Link::Ready {
            self.frames(usb);
        }
        match self.link {
            Link::Nothing => self.link = Link::Seen(self.now),
            Link::Seen(t) if self.now >= t + DEBOUNCE => {
                let speed = if self.full_speed || usb.full_speed_only() {
                    Speed::Full
                } else {
                    Speed::High
                };
                self.speed = Some(speed);
                usb.bus_reset(speed);
                self.link = Link::Reset(self.now);
            }
            Link::Reset(t) if self.now >= t + RESET => {
                self.link = Link::Ready;
                self.known.clear();
                self.failed = None;
                self.step(0);
            }
            Link::Ready if self.now >= self.round + self.pace() => {
                self.round = self.now;
                self.packets(usb, u8::MAX);
                self.enumerate();
            }
            // A round for endpoint 0 alone
            Link::Ready if self.control.is_some_and(|t| self.now >= t + SHORT) => {
                self.packets(usb, 0);
                self.enumerate();
            }
            _ => {}
        }
    }

    fn pace(&self) -> u64 {
        ROUNDS[(self.speed == Some(Speed::High)) as usize]
    }

    fn gone(&mut self) {
        self.link = Link::Nothing;
        self.device = None;
        self.asked = None;
        self.unplugged += 1;
        for j in std::mem::take(&mut self.pipes).into_values().flatten() {
            self.outcomes.insert(j.id, Err(Failure::Gone));
        }
    }

    /// Starts a step of the enumeration, or notes that there is nothing to do for it.
    fn step(&mut self, n: usize) {
        let known = |i: usize, at: usize| {
            let d = self.known.get(i);
            d.and_then(|d| d.get(at)).copied().unwrap_or(0) as u16
        };
        let setup = match STEPS[n] {
            Step::Get(what, length) => get_descriptor(what, 0, length),
            Step::Address => [0, 5, 7, 0, 0, 0, 0, 0],
            Step::Whole => {
                let header = CONFIGURATION - 1;
                get_descriptor(0x200, 0, known(header, 2) | known(header, 3) << 8)
            }
            Step::Name(at) => {
                let language = known(LANGUAGES, 2) | known(LANGUAGES, 3) << 8;
                match known(DESCRIPTOR, at) {
                    0 => {
                        self.known.push(vec![]);
                        return self.step(n + 1);
                    }
                    number => get_descriptor(0x300 | number, language, 255),
                }
            }
            Step::Configure => {
                let value = known(CONFIGURATION, 5) as u8;
                [0, 9, value, 0, 0, 0, 0, 0]
            }
        };
        let id = self.submit(0, Transfer::Control(setup, vec![]));
        self.asked = Some((id, n));
    }

    fn enumerate(&mut self) {
        let Some((id, n)) = self.asked else { return };
        let Some(outcome) = self.outcomes.remove(&id) else {
            return;
        };
        self.asked = None;
        let text = matches!(STEPS[n], Step::Name(_) | Step::Get(0x300, _));
        match outcome {
            Ok(d) => self.known.push(d),
            // A device may have no texts
            Err(Failure::Stall) if text => self.known.push(vec![]),
            Err(e) => {
                self.failed = Some(format!("step {n} of the enumeration: {e:?}"));
                return;
            }
        }
        if n + 1 < STEPS.len() {
            return self.step(n + 1);
        }
        let string = |i: usize| {
            let d = self.known[LANGUAGES + i].get(2..)?;
            let units = d.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c));
            Some(
                char::decode_utf16(units)
                    .map(|c| c.unwrap_or('?'))
                    .collect(),
            )
        };
        let device = Device {
            speed: self.speed.unwrap(),
            strings: [1, 2, 3].map(string),
            descriptor: self.known[DESCRIPTOR].clone(),
            configuration: self.known[CONFIGURATION].clone(),
        };
        let wrong = |e: &Endpoint| !e.allowed(device.speed);
        if let Some(e) = device.endpoints().into_iter().find(wrong) {
            self.failed = Some(format!("not allowed at this speed: {e:?}"));
            return;
        }
        self.device = Some(device);
    }

    /// One packet for each pipe, up to the address `last`
    fn packets(&mut self, usb: &mut Usb, last: u8) {
        self.control = None;
        let largest = |address: u8| match (self.device.as_ref(), self.speed) {
            (_, _) if address & 15 == 0 => CONTROL_PACKET,
            (Some(d), _) => {
                let e = d.endpoints().into_iter().find(|e| e.address == address);
                e.map_or(CONTROL_PACKET, |e| e.largest)
            }
            _ => CONTROL_PACKET,
        };
        let ends = self.device.iter().flat_map(Device::endpoints);
        let isochronous: Vec<u8> = ends.filter(|e| e.kind == 1).map(|e| e.address).collect();
        let pipes = self.pipes.keys().filter(|a| **a <= last);
        let sizes: Vec<_> = pipes.map(|a| (*a, largest(*a))).collect();
        for (address, largest) in sizes {
            let q = self.pipes.get_mut(&address).unwrap();
            let Some(job) = q.front_mut() else { continue };
            let end = match &job.transfer {
                Transfer::Control(..) if self.now > job.started + PATIENCE => {
                    Some(Err(Failure::Timeout))
                }
                Transfer::Out(d, _) if isochronous.contains(&address) => {
                    if self.now < job.last + FRAME {
                        continue;
                    }
                    let end = d.len().min(job.sent + largest);
                    usb.take_isochronous(address, &d[job.sent..end]);
                    (job.sent, job.last) = (end, self.now);
                    (end == d.len()).then(|| Ok(vec![]))
                }
                _ => job.packet(usb, address, largest),
            };
            if address == 0 && end.is_none() && self.speed == Some(Speed::High) {
                self.control = Some(self.now);
            }
            if let Some(end) = end {
                let id = q.pop_front().unwrap().id;
                self.outcomes.insert(id, end);
                if let Some(next) = q.front_mut() {
                    next.started = self.now;
                }
            }
        }
    }
}

impl Job {
    fn packet(&mut self, usb: &mut Usb, address: u8, largest: usize) -> Option<Outcome> {
        let endpoint = address & 15;
        match self.transfer.clone() {
            Transfer::In(n) => self.receive(usb, endpoint, largest, n),
            Transfer::Out(d, empty) => self.send(usb, endpoint, largest, &d, empty),
            Transfer::Control(setup, d) => {
                let length = u16::from_le_bytes([setup[6], setup[7]]) as usize;
                let to_host = setup[0] & 0x80 != 0;
                match self.stage {
                    0 => {
                        usb.take_setup(setup);
                        self.stage = if length == 0 { 2 } else { 1 };
                        None
                    }
                    1 => {
                        let end = if to_host {
                            self.receive(usb, 0, largest, length)
                        } else {
                            self.send(usb, 0, largest, &d, false)
                        };
                        match end? {
                            Ok(d) => self.got = d,
                            e => return Some(e),
                        }
                        self.stage = 2;
                        None
                    }
                    _ => {
                        // The status goes against the data, and to the computer if there are none
                        let status = if to_host && length > 0 {
                            usb.take(0, &[])
                        } else {
                            usb.give(0)
                        };
                        match status {
                            Answer::Nak => None,
                            Answer::Stall => Some(Err(Failure::Stall)),
                            _ => Some(Ok(std::mem::take(&mut self.got))),
                        }
                    }
                }
            }
        }
    }
    fn receive(&mut self, usb: &mut Usb, e: u8, largest: usize, n: usize) -> Option<Outcome> {
        match usb.give(e) {
            Answer::Data(d) => {
                if d.len() > largest || self.got.len() + d.len() > n {
                    return Some(Err(Failure::TooLong));
                }
                self.got.extend(&d);
                (d.len() < largest || self.got.len() == n)
                    .then(|| Ok(std::mem::take(&mut self.got)))
            }
            // What came before is good: the next transfer meets the stall
            Answer::Stall if !self.got.is_empty() => Some(Ok(std::mem::take(&mut self.got))),
            Answer::Stall => Some(Err(Failure::Stall)),
            _ => None,
        }
    }
    fn send(
        &mut self,
        usb: &mut Usb,
        e: u8,
        largest: usize,
        d: &[u8],
        empty: bool,
    ) -> Option<Outcome> {
        let next = &d[self.sent..d.len().min(self.sent + largest)];
        match usb.take(e, next) {
            Answer::Ack => {
                self.sent += next.len();
                self.ended = next.len() < largest || !empty;
                (self.sent == d.len() && self.ended).then(|| Ok(vec![]))
            }
            Answer::Stall => Some(Err(Failure::Stall)),
            _ => None,
        }
    }
}
