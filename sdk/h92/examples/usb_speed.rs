//! Tries USB at high speed, for `tools/usb_speed.py`: the computer has the camera connect again with other settings,
//! reads what happened, and measures endpoints 1 and 2, with every byte checked.
//!
//! Nobody needs to be at the camera. Without a computer at high speed for `H92_PATIENCE`, or without a request for `H92_QUIET`, it
//! connects at full speed and keeps its log for the computer; at full speed it goes back to the stock firmware's disk.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::chip::regs::usb::{RDLCIF_UDLC, RUDCCS_UDC, RUDC_STATUS};
use h92::chip::{regs::system::R_SYSTEM_MIPI_CTRL, usb as driver, Peripherals};
use h92::prelude::*;
use h92::usb::usb_device::class_prelude::*;
use h92::usb::usb_device::control::{Recipient, RequestType};
use h92::usb::usb_device::prelude::*;
use h92::usb::{disconnect, restart_to_loader, Bus, Speed, TEST_ID};

h92::entry!(main);
h92::about!("USB speed probe");

/// In ms. A test writes shorter ones here, by these names in the ELF file's table of symbols.
#[no_mangle]
static H92_PATIENCE: u32 = 8_000;
#[no_mangle]
static H92_QUIET: u32 = 25_000;
fn limit(ms: &'static u32) -> Micros {
    // SAFETY: a static. Volatile, as the compiler does not know that it is changed
    Micros::from_millis(unsafe { core::ptr::from_ref(ms).read_volatile() }.into())
}
const CONTROLLER: u32 = 0xD110_0000;
/// Words of the pattern that is sent and expected, over and over
const WORDS: usize = 0x4000;
const BYTES: usize = 4 * WORDS;

/// What the log says: time in microseconds since the connection, what, the low byte of rUDC_STATUS, two details
type Entry = [u8; 8];
const LOGGED: usize = 160;
#[derive(Clone, Copy)]
enum What {
    /// Detail: the speed allowed, 0 full or 1 high
    Connected = 1,
    Reset = 2,
    /// The flag that the SDK of related chips calls the end of a reset
    ResetEnd = 3,
    /// rUDC_STATUS is another
    Status = 4,
    /// Details: request, high byte of its value
    Request = 5,
    /// Detail: state of the device, 0 default, 1 addressed, 2 configured, 3 suspended
    State = 6,
    GivenUp = 7,
}
struct Log {
    entries: Vec<Entry>,
    start: Instant,
}
impl Log {
    fn add(&mut self, what: What, a: u8, b: u8) {
        if self.entries.len() < LOGGED {
            let t = (self.start.elapsed().0 as u32).to_le_bytes();
            let status = RUDC_STATUS.read() as u8;
            self.entries.push([t[0], t[1], t[2], t[3], what as u8, status, a, b]);
        }
    }
}

/// How to connect: 8 bytes, the first is the speed; then 8 for each change of a register: 0 before the computer sees the
/// device or 1 right after; 0 write, 1 set, 2 clear; two bytes, the offset, or 0x8000 + the number of a register of the
/// transceiver; four bytes, the value.
#[derive(Clone)]
struct Settings(Vec<u8>);
impl Settings {
    fn plain(speed: Speed) -> Settings {
        Settings(vec![(speed == Speed::High) as u8, 0, 0, 0, 0, 0, 0, 0])
    }
    fn speed(&self) -> Speed {
        if self.0[0] == 1 {
            Speed::High
        } else {
            Speed::Full
        }
    }
    fn changes(&self, stage: u8) -> impl Iterator<Item = &[u8; 8]> {
        self.0[8..].as_chunks::<8>().0.iter().filter(move |c| c[0] == stage)
    }
    fn apply(&self, stage: u8) {
        for c in self.changes(stage) {
            let at = u16::from_le_bytes([c[2], c[3]]);
            let value = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
            let new = |old: u32| match c[1] {
                0 => value,
                1 => old | value,
                _ => old & !value,
            };
            if at & 0x8000 != 0 {
                let old = driver::transceiver_register(at as u8).unwrap_or(0);
                let _ = driver::set_transceiver_register(at as u8, new(old as u32) as u8);
            } else {
                let p = (CONTROLLER + (at & 0xFFC) as u32) as *mut u32;
                // SAFETY: a register of the controller, which this app owns
                unsafe { p.write_volatile(new(p.read_volatile())) }
            }
        }
    }
}

fn transceiver() -> [u8; 32] {
    core::array::from_fn(|i| driver::transceiver_register(i as u8).unwrap_or(0xEE))
}

/// A measurement of one direction
#[derive(Clone, Copy, Default)]
struct Run {
    /// From the computer
    out: bool,
    dma: bool,
    /// Compare each piece as it comes, not only the last ones
    check: bool,
    /// Bytes in one DMA
    piece: usize,
    total: usize,
    done: usize,
    /// Words that were wrong, and the place of the first
    wrong: u32,
    first: u32,
    started: Option<Instant>,
    micros: u32,
}
impl Run {
    fn over(&self) -> bool {
        self.done >= self.total
    }
}

struct Probe<'a> {
    /// The device knows both speeds
    both: bool,
    to_computer: EndpointIn<'a, Bus>,
    from_computer: EndpointOut<'a, Bus>,
    small: EndpointIn<'a, Bus>,
    log: &'a mut Log,
    found: &'a [[u8; 32]; 2],
    pattern: &'a mut [u32],
    taken: &'a mut [u32],
    run: Run,
    asked: Instant,
    next: Option<Next>,
}
enum Next {
    Leave,
    Connect(Settings),
}

fn bytes(words: &[u32]) -> &[u8] {
    // SAFETY: any bytes are good bytes
    unsafe { core::slice::from_raw_parts(words.as_ptr().cast(), 4 * words.len()) }
}
fn bytes_mut(words: &mut [u32]) -> &mut [u8] {
    // SAFETY: and any bytes are good words
    unsafe { core::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), 4 * words.len()) }
}

impl Probe<'_> {
    /// Way, how, piece, total, seed of the pattern
    fn begin(&mut self, d: &[u8]) -> bool {
        let Ok(d) = <[u8; 16]>::try_from(d) else {
            return false;
        };
        let word = |i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
        let run = Run {
            out: d[0] & 1 != 0,
            dma: d[0] & 2 != 0,
            check: d[0] & 4 != 0,
            piece: word(4) as usize,
            total: word(8) as usize,
            ..Run::default()
        };
        let whole = |n: usize| n > 0 && n.is_multiple_of(driver::LONG_UNIT);
        if !whole(run.piece) || !whole(run.total) || !BYTES.is_multiple_of(run.piece) {
            return false;
        }
        driver::cancel_long();
        let seed = word(12);
        for (i, w) in self.pattern.iter_mut().enumerate() {
            *w = (i as u32).wrapping_mul(0x9E37_79B1) ^ seed;
        }
        self.taken.fill(0);
        self.run = run;
        if run.out {
            driver::one_packet_at_a_time(run.dma);
            if run.dma {
                return self.take_more();
            }
            driver::accept_packet();
        }
        true
    }
    fn piece(&self) -> usize {
        self.run.piece.min(self.run.total - self.run.done)
    }
    /// The next DMA from the computer
    fn take_more(&mut self) -> bool {
        let (at, n) = (self.run.done % BYTES, self.piece());
        // SAFETY: nobody reads `taken` until it is reported; it lives as long as the app
        unsafe { driver::receive_long(self.taken.as_mut_ptr().cast::<u8>().add(at), n) }.is_ok()
    }
    fn begun(&mut self) {
        self.run.started.get_or_insert_with(Instant::now);
    }
    /// `n` more bytes are done
    fn count(&mut self, n: usize) {
        let from = self.run.done;
        self.run.done += n;
        if self.run.over() {
            self.run.micros = self.run.started.map_or(0, |t| t.elapsed().0 as u32);
            if self.run.out && !self.run.check {
                // What was not compared on the way and is still there
                self.compare(self.run.total.saturating_sub(BYTES), self.run.total.min(BYTES));
            }
            if self.run.out && self.run.dma {
                driver::one_packet_at_a_time(false);
            }
        }
        if self.run.out && self.run.check {
            self.compare(from, n);
        }
    }
    fn compare(&mut self, from: usize, n: usize) {
        let mut at = from;
        while at < from + n {
            let place = at % BYTES;
            let part = (BYTES - place).min(from + n - at);
            let words = place / 4..(place + part) / 4;
            if self.taken[words.clone()] != self.pattern[words.clone()] {
                for i in words {
                    if self.taken[i] != self.pattern[i] {
                        if self.run.wrong == 0 {
                            self.run.first = (at - place + 4 * i) as u32;
                        }
                        self.run.wrong += 1;
                    }
                }
            }
            at += part;
        }
    }
    /// Sends what can go now.
    fn send_more(&mut self) {
        if self.run.out || self.run.over() || driver::long_active() {
            return;
        }
        let at = self.run.done % BYTES;
        if self.run.dma {
            let n = self.piece();
            // SAFETY: the pattern changes only after `cancel_long`
            if unsafe { driver::send_long(self.pattern.as_ptr().cast::<u8>().add(at), n) }.is_ok() {
                self.begun();
            }
        } else {
            let n = driver::bulk_packet().min(self.run.total - self.run.done);
            if self.to_computer.write(&bytes(self.pattern)[at..at + n]).is_ok() {
                self.begun();
                self.count(n);
            }
        }
    }
    /// The configuration for a speed, as descriptor type `kind`. The interval of endpoint 6 is 10 ms at full speed; at
    /// high speed 2^(7-1) microframes, 8 ms
    fn configuration(kind: u8, speed: Speed) -> [u8; 39] {
        let ([low, high], interval) = match speed {
            Speed::Full => (64u16.to_le_bytes(), 10),
            Speed::High => (512u16.to_le_bytes(), 7),
        };
        let mut d = [0; 39];
        d[..9].copy_from_slice(&[9, kind, 39, 0, 1, 1, 0, 0x80, 50]);
        d[9..18].copy_from_slice(&[9, 4, 0, 0, 3, 0xFF, 0, 0, 0]);
        d[18..25].copy_from_slice(&[7, 5, 0x81, 2, low, high, 0]);
        d[25..32].copy_from_slice(&[7, 5, 0x02, 2, low, high, 0]);
        d[32..].copy_from_slice(&[7, 5, 0x86, 3, 8, 0, interval]);
        d
    }
    /// The descriptors that depend on the speed: `usb_device` knows one speed only.
    fn describe(&self, x: ControlIn<Bus>) {
        let now = driver::speed();
        let other = if now == Speed::High { Speed::Full } else { Speed::High };
        let _ = match x.request().value >> 8 {
            2 => x.accept_with(&Self::configuration(2, now)),
            6 if self.both => x.accept_with(&[10, 6, 0x10, 2, 0, 0, 0, 64, 1, 0]),
            7 if self.both => x.accept_with(&Self::configuration(7, other)),
            _ => return,
        };
    }
    fn ours(&self, r: &control::Request) -> bool {
        r.request_type == RequestType::Vendor && r.recipient == Recipient::Device
    }
}

impl UsbClass<Bus> for Probe<'_> {
    fn reset(&mut self) {
        self.log.add(What::Reset, 0, 0);
        self.run = Run::default();
    }
    /// 1: a word at the address in value (high half) and index. 6: the measurement. 7: the log from entry `value`. 8: the
    /// transceiver's registers, as found (0), after it was off (1), now (2)
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if !self.ours(&r) {
            self.log.add(What::Request, r.request, (r.value >> 8) as u8);
            if r.request_type == RequestType::Standard && r.request == control::Request::GET_DESCRIPTOR {
                self.describe(x);
            }
            return;
        }
        self.asked = Instant::now();
        let at = (r.value as u32) << 16 | r.index as u32;
        let _ = match r.request {
            // The computer names registers and memory of the chip only
            1 if at.is_multiple_of(4) => x.accept_with(&unsafe { (at as *const u32).read_volatile() }.to_le_bytes()),
            6 => {
                let n = &self.run;
                let words = [n.over() as u32, n.done as u32, n.wrong, n.first, n.micros];
                x.accept_with(bytes(&words))
            }
            7 => {
                let left = self.log.entries.get(r.value as usize..).unwrap_or(&[]);
                x.accept_with(left[..left.len().min(16)].as_flattened())
            }
            8 => match r.value {
                n @ (0 | 1) => x.accept_with(&self.found[n as usize]),
                _ => x.accept_with(&transceiver()),
            },
            _ => x.reject(),
        };
    }
    /// 1: writes a word. 3: connects again, see `Settings`. 4: back to the disk. 5: begins a measurement. 9: sends the
    /// bytes on endpoint 6
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if !self.ours(&r) {
            self.log.add(What::Request, r.request, (r.value >> 8) as u8);
            return;
        }
        self.asked = Instant::now();
        let at = (r.value as u32) << 16 | r.index as u32;
        let d = x.data();
        let good = match r.request {
            1 if at.is_multiple_of(4) && d.len() == 4 => {
                let w = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
                unsafe { (at as *mut u32).write_volatile(w) }
                true
            }
            3 if d.len() >= 8 && d.len().is_multiple_of(8) => {
                self.next = Some(Next::Connect(Settings(d.to_vec())));
                true
            }
            4 => {
                self.next = Some(Next::Leave);
                true
            }
            5 => {
                let good = self.begin(d);
                self.send_more();
                good
            }
            9 => self.small.write(d).is_ok(),
            _ => false,
        };
        let _ = if good { x.accept() } else { x.reject() };
    }
    fn endpoint_in_complete(&mut self, e: EndpointAddress) {
        if e == self.to_computer.address() && self.run.dma && !self.run.out && !self.run.over() {
            self.count(self.piece());
        }
        self.send_more();
    }
    fn endpoint_out(&mut self, _: EndpointAddress) {
        if let Some(n) = driver::long_received() {
            // The first piece came before the clock started: it is not counted in the time
            self.begun();
            self.count(n);
            if self.run.over() {
                driver::accept_packet();
            } else {
                self.take_more();
            }
            return;
        }
        let mut b = [0; 128];
        let Ok(n) = self.from_computer.read(bytes_mut(&mut b)) else {
            return;
        };
        let at = self.run.done % BYTES;
        if self.run.out && !self.run.over() && at + n <= BYTES {
            bytes_mut(self.taken)[at..at + n].copy_from_slice(&bytes(&b)[..n]);
            self.begun();
            self.count(n);
        }
    }
}

struct Buffers {
    pattern: Vec<u32>,
    taken: Vec<u32>,
}

/// Connects, and serves the computer until it asks for something else or is silent.
fn connect(settings: &Settings, log: &mut Log, found: &[[u8; 32]; 2], memory: &mut Buffers) -> Option<Next> {
    let speed = settings.speed();
    // SAFETY: the bus of before is gone, and nothing else of this app uses USB
    let bus = UsbBusAllocator::new(Bus::new(unsafe { Peripherals::steal() }.usb, speed));
    let packet = if speed == Speed::High { 512 } else { 64 };
    let bulk = EndpointType::Bulk;
    let mut probe = Probe {
        both: speed == Speed::High,
        to_computer: bus.alloc(Some(0x81.into()), bulk, packet, 0).unwrap(),
        from_computer: bus.alloc(Some(2.into()), bulk, packet, 0).unwrap(),
        small: bus.interrupt(8, 10),
        log,
        found,
        pattern: &mut memory.pattern,
        taken: &mut memory.taken,
        run: Run::default(),
        asked: Instant::now(),
        next: None,
    };
    let texts = StringDescriptors::default().product("H92 speed probe");
    let builder = UsbDeviceBuilder::new(&bus, TEST_ID).strings(&[texts]).unwrap();
    let mut device = builder.max_packet_size_0(64).unwrap().build();
    if settings.changes(0).next().is_some() {
        // It was there for some microseconds, too short for a computer to notice
        const DISCONNECT: u32 = 1 << 31;
        RUDCCS_UDC.set(DISCONNECT);
        sleep(Micros::from_millis(300));
        settings.apply(0);
        RUDCCS_UDC.clear(DISCONNECT);
    }
    settings.apply(1);
    probe.log.start = Instant::now();
    probe.log.add(What::Connected, settings.0[0], 0);
    probe.asked = Instant::now();

    let mut state = UsbDeviceState::Default;
    let mut status = RUDC_STATUS.read();
    let mut configured = false;
    while probe.next.is_none() {
        const RESET_END: u32 = 1 << 19;
        if RDLCIF_UDLC.any(RESET_END) {
            RDLCIF_UDLC.write(RESET_END);
            probe.log.add(What::ResetEnd, 0, 0);
        }
        let now = RUDC_STATUS.read();
        if core::mem::replace(&mut status, now) != now {
            probe.log.add(What::Status, 0, 0);
        }
        device.poll(&mut [&mut probe]);
        probe.send_more();
        if core::mem::replace(&mut state, device.state()) != state {
            probe.log.add(What::State, state as u8, 0);
            configured |= state == UsbDeviceState::Configured;
        }
        let limit = if configured || speed == Speed::Full {
            limit(&H92_QUIET)
        } else {
            limit(&H92_PATIENCE)
        };
        if probe.asked.elapsed() > limit {
            probe.log.add(What::GivenUp, configured as u8, 0);
            return None;
        }
    }
    // The computer has its answer by then
    let end = Instant::now();
    while end.elapsed() < Micros::from_millis(100) {
        device.poll(&mut [&mut probe]);
    }
    probe.next
}

fn say(h: &mut H92, text: &str) {
    let white = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    h.screen.clear(Rgb565::BLACK).ok();
    Text::new(text, Point::new(20, 40), white).draw(&mut h.screen).ok();
    // Nothing depends on the picture
    let _ = h.screen.show();
}

fn main(mut h: H92) {
    // The link of every app would serve the controller in the interrupt
    h.usb.stop();
    // As the stock firmware left them, if its disk was there; then after the transceiver was off
    let as_found = transceiver();
    disconnect();
    R_SYSTEM_MIPI_CTRL.clear(0x8100);
    sleep(Micros::from_millis(10));
    let found = [as_found, transceiver()];

    let mut memory = Buffers {
        pattern: vec![0; WORDS],
        taken: vec![0; WORDS],
    };
    let mut log = Log {
        entries: Vec::with_capacity(LOGGED),
        start: Instant::now(),
    };
    let mut settings = Settings::plain(Speed::High);
    loop {
        say(
            &mut h,
            match settings.speed() {
                Speed::High => "USB probe: high speed",
                Speed::Full => "USB probe: full speed",
            },
        );
        match connect(&settings, &mut log, &found, &mut memory) {
            Some(Next::Connect(s)) => {
                settings = s;
                log.entries.clear();
            }
            // The log stays, for the computer to read
            None if settings.speed() == Speed::High => settings = Settings::plain(Speed::Full),
            None | Some(Next::Leave) => break,
        }
        disconnect();
    }
    restart_to_loader()
}
