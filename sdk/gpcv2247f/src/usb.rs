//! The USB device controller (`soc/usb.md`), as a bus of the crate [`usb_device`]: the classes written for that crate
//! work, within what the hardware has.
//!
//! - **Endpoints have fixed numbers.** Three bulk ones go to the computer (1, 8, 10) and three from it (9, 2, 11), and
//!   three interrupt ones to the computer (6, 4, 3: at most 8, 32 and 64 bytes). There is no interrupt endpoint from
//!   the computer. The isochronous one for sound (7, at most 256 bytes) is supported, that for video (5) is not.
//! - The two directions of a pair (1 and 2, 8 and 9, 10 and 11) share one queue, so the first endpoints given out are 1
//!   and 9. A class with more than three bulk endpoints is refused.
//! - The controller answers most standard requests itself. The driver tells `usb_device` of a new configuration as if
//!   the request had come, so that its state is right.
//!
//! No DMA: the processor moves the data.
use crate::reg::Reg;
use crate::regs::system::R_SYSTEM_MIPI_CTRL;
use crate::regs::usb::*;
use crate::time::{sleep, Instant, Micros};
use crate::{peripherals, TimedOut};
use core::cell::{Cell, RefCell};
use critical_section::Mutex;
use usb_device::bus::{PollResult, UsbBus};
use usb_device::endpoint::{EndpointAddress, EndpointType};
use usb_device::{Result, UsbDirection, UsbError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    /// 12 Mbit/s: bulk packets of up to 64 bytes, which most classes for `usb_device` use
    #[default]
    Full,
    /// 480 Mbit/s if the computer has it: bulk packets of 512 bytes. The classes must be made for it.
    High,
}

// RDLCIF_UDLC
const RESET: u32 = 1;
const SETUP: u32 = 1 << 2;
const EP0_OUT: u32 = 1 << 3;
const EP0_IN: u32 = 1 << 4;
const SUSPEND: u32 = 1 << 16;
const RESUME: u32 = 1 << 17;
const CONFIGURED: u32 = 1 << 18;
/// What the stock firmware enables after a reset
const ALWAYS: u32 = RESET | SETUP | SUSPEND | RESUME | CONFIGURED;
// RSTANDARD_REQ_IF
const REQUESTS: u32 = 0x303;
const STALL_CLEARED: u32 = 1 << 1;
const INTERFACE_SET: u32 = 1 << 9;
// REP0_CTRL
const DIRECTION_IN: u32 = 1;
const SETUP_THERE: u32 = 3 << 1;
const SEND: u32 = 1 << 3;
const TAKEN: u32 = 1 << 5;
const EP0_ON: u32 = 1 << 8;
// RUDCCS_UDC
const SOFT_RESET: u32 = 1 << 18;
const DISCONNECT: u32 = 1 << 31;
/// Not known what these do: the BootROM and the stock firmware both set them at start
const LOW_HALF: u32 = 0xFFFF;
// RUDLC_SET0, RUDLC_SET1
const SOFT_DISCONNECT: u32 = 1;
const SELF_POWERED: u32 = 1;
const DISCONNECT_TOO: u32 = 1 << 2;
const FULL_SPEED_ONLY: u32 = 1 << 4;
/// R_SYSTEM_MIPI_CTRL: the transceiver is off
const TRANSCEIVER_OFF: u32 = 0x8100;
// DMA registers
const DMA_LENGTH_WRITABLE: u32 = 1 << 27;
const DMA_EMPTY: u32 = 1 << 29;
const DMA_EMPTY_DONE: u32 = 1 << 30;
// REP7CTL. In RDLCIF_UDLC, a packet of endpoint 7 was sent
const SOUND_ON: u32 = 9;
const SOUND_EMPTY: u32 = 1 << 7;
const SOUND_SENT: u32 = 1 << 23;
// Control registers of the bulk pairs
const STOP: u32 = 1;
const FLUSH: u32 = 1 << 2;
const PACKET_TAKEN: u32 = 1 << 3;
const PACKET_READY: u32 = 1 << 4;
/// Halves' registers: which half is current
const HALF_1: u32 = 1 << 2;

const CONTROL_SIZE: usize = 64;
/// The isochronous endpoint for sound, and its queue
const SOUND: u8 = 7;
const SOUND_SIZE: usize = 256;
/// How long the computer must see nothing to notice that the device has changed: a hub looks every 100 ms or so
const UNPLUGGED: Micros = Micros::from_millis(250);

/// A pair of bulk endpoints
struct Pair {
    ctrl: Reg,
    halves: Reg,
    /// Set when a packet is received
    half: u32,
    /// Low byte of the received length in either half; the high byte is in the next register
    lengths: [Reg; 2],
    data: Reg,
    lanes: Reg,
    dma: Reg,
    flags: Reg,
    enables: Reg,
    /// First, its number, what switches it on, its flag. In, then out
    ends: [(u8, u32, u32); 2],
}
const PAIRS: [Pair; 3] = [
    Pair {
        ctrl: REP12_CTRL,
        halves: RUDC_AS_CTRL,
        half: 1,
        lengths: [REP12_POCNTL, REP12_CNTRL],
        data: REP12_PIPO,
        lanes: REP12_VB,
        dma: RUDC_EP12DMA,
        flags: RDLCIF_UDLC,
        enables: RDLCIE_UDLC,
        ends: [(1, 1 << 8, 1 << 6), (2, 1 << 9, 1 << 7)],
    },
    Pair {
        ctrl: REP89_CTRL,
        halves: REP89_PPC,
        half: 1,
        lengths: [REP89_CNT0, REP89_CNT1],
        data: REP89_FIFO,
        lanes: REP89_VB,
        dma: REP89_DMA,
        flags: RNEWEP_IF,
        enables: RNEWEP_IE,
        ends: [(8, 1 << 7, 1 << 4), (9, 1 << 8, 1 << 5)],
    },
    Pair {
        ctrl: REPAB_CTRL,
        halves: REPAB_PPC,
        half: 2,
        lengths: [REPAB_CNT0, REPAB_CNT1],
        data: REPAB_FIFO,
        lanes: REPAB_VB,
        dma: REPAB_DMA,
        flags: RNEWEP_IF,
        enables: RNEWEP_IE,
        ends: [(10, 1 << 7, 1 << 10), (11, 1 << 8, 1 << 11)],
    },
];
/// Interrupt endpoints: number, control register (data 8 bytes further, lanes 12), size, flag in RDLCIF_UDLC. The
/// smallest first.
const SMALL: [(u8, Reg, usize, u32); 3] = [
    (6, REP6CS, 8, 1 << 22),
    (4, REP4CS, 32, 1 << 20),
    (3, REP3CS, 64, 1 << 14),
];
/// The endpoints given out first, for bulk to the computer and from it: (pair, direction)
const ORDER: [[usize; 3]; 2] = [[0, 1, 2], [1, 0, 2]];
/// Endpoints of bits 0 to 7 of RUDC_STALL_CTRL; 8 bits further they end the stall
const STALLS: [u8; 8] = [0, 1, 2, 3, 8, 9, 10, 11];

/// The control transfer that runs
#[derive(Clone, Copy, Default)]
struct Control {
    /// Not from the computer: nothing goes out
    ours: bool,
    to_computer: bool,
    expected: usize,
    done: usize,
    /// The packet that goes ends the answer
    last: bool,
}

#[derive(Default)]
struct State {
    /// Endpoints given out, a bit each
    allocated: [u16; 2],
    configured: bool,
    /// A set-up packet that `usb_device` has not read yet
    setup: Option<[u8; 8]>,
    control: Control,
    /// To be reported as sent, though nothing had to go
    sent: bool,
    /// Packets that wait to be sent; that wait to be read
    busy: u16,
    waiting: u16,
    stalled: [u16; 2],
}

/// When the computer last lost sight of the camera, in microseconds since the start
static UNPLUGGED_AT: Mutex<Cell<u64>> = Mutex::new(Cell::new(0));

pub struct Usb {
    #[allow(dead_code)] // held, so that nobody else has the controller
    token: peripherals::Usb,
    speed: Speed,
    state: Mutex<RefCell<State>>,
}

impl Usb {
    pub fn new(token: peripherals::Usb, speed: Speed) -> Usb {
        Usb {
            token,
            speed,
            state: Mutex::new(RefCell::default()),
        }
    }
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        critical_section::with(|cs| f(&mut self.state.borrow(cs).borrow_mut()))
    }
}

/// Goes from the bus, as if the cable were pulled, and stops the controller, whoever used it. The computer needs a
/// quarter of a second to notice: a new connection waits for that.
pub fn disconnect() {
    if R_SYSTEM_MIPI_CTRL.read() & TRANSCEIVER_OFF == TRANSCEIVER_OFF {
        return;
    }
    RUDLC_SET1.set(DISCONNECT_TOO);
    RUDLC_SET0.set(SOFT_DISCONNECT);
    RUDCCS_UDC.set(DISCONNECT);
    RDLCIE_UDLC.write(0);
    RSTANDARD_REQ_IE.write(0);
    RNEWEP_IE.write(0);
    RUDC_IRQ_ENABLE.write(0);
    for dma in [RUDC_EP12DMA, RUDC_EP7DMA, REP89_DMA, REPAB_DMA] {
        dma.write(0);
    }
    // Whatever becomes of the reset, the transceiver goes off
    let _ = reset_controller();
    RUDLC_SET0.set(SOFT_DISCONNECT);
    R_SYSTEM_MIPI_CTRL.set(TRANSCEIVER_OFF);
    let now = Instant::now().as_micros();
    critical_section::with(|cs| UNPLUGGED_AT.borrow(cs).set(now));
}

/// After [`disconnect`], for the BootROM: it takes for granted that two switches are as at power-on. The computer still sees
/// nothing.
pub fn leave_to_bootrom() {
    RUDLC_SET1.clear(DISCONNECT_TOO | FULL_SPEED_ONLY);
    R_SYSTEM_MIPI_CTRL.clear(TRANSCEIVER_OFF);
}

fn reset_controller() -> core::result::Result<(), TimedOut> {
    RUDCCS_UDC.set(SOFT_RESET);
    let done = (0..1_000_000).any(|_| !RUDCCS_UDC.any(SOFT_RESET));
    RUDCCS_UDC.set(DISCONNECT);
    done.then_some(()).ok_or(TimedOut)
}

/// The transceiver's settings of the stock firmware, for high speed; what they mean is not known
fn tune_transceiver() {
    for (register, value) in [(1, 0x3B), (0xC, 0x83), (0xE, 0x79), (0x15, 0xC), (0x16, 0), (0x18, 5)] {
        RUDPHYI2CDR.write(register << 8 | value);
        RUDPHYI2CCR.write(7);
        let _ = RUDPHYI2CCR.wait_clear(1, Micros(1000));
    }
}

impl Pair {
    fn stop(&self) {
        self.ctrl.set(STOP);
        // Both, and the two bits above them, as the BootROM and the stock firmware do
        self.ctrl.clear(self.ends[0].1 * 0xF);
        self.ctrl.clear(STOP);
    }
    /// What both programs do at a bus reset
    fn reset(&self) {
        self.stop();
        self.empty_dma();
    }
    fn empty_dma(&self) {
        self.dma.write(DMA_LENGTH_WRITABLE);
        self.dma.set(DMA_EMPTY);
        // If it never ends there is nothing better to do than to go on
        let _ = self.dma.wait_set(DMA_EMPTY_DONE, Micros(1000));
    }
    fn send(&self, d: &[u8]) {
        let (_, on, flag) = self.ends[0];
        self.stop();
        self.ctrl.set(FLUSH);
        self.halves.set(1);
        self.ctrl.set(on);
        fill(self.lanes, self.data, d);
        self.flags.write(flag);
        self.enables.set(flag);
        self.ctrl.set(PACKET_READY);
    }
    /// Lets one packet in.
    fn listen(&self) {
        let (_, on, flag) = self.ends[1];
        self.stop();
        self.dma.write(DMA_LENGTH_WRITABLE);
        self.halves.set(self.half);
        self.ctrl.set(FLUSH);
        self.flags.write(flag);
        self.enables.set(flag);
        self.ctrl.set(on);
    }
    fn received(&self) -> usize {
        let low = self.lengths[self.halves.any(HALF_1) as usize];
        ((low.read() & 0xFF) | (low.step(1, 4).read() & 0xFF) << 8) as usize
    }
    /// Its flag, if it is up and enabled; it is then down again.
    fn event(&self, end: usize) -> bool {
        event(self.flags, self.enables, self.ends[end].2)
    }
}

fn event(flags: Reg, enables: Reg, flag: u32) -> bool {
    let up = flags.read() & enables.read() & flag != 0;
    if up {
        enables.clear(flag);
        flags.write(flag);
    }
    up
}

/// The bytes that count in a word with `n` left to send
const fn lanes(n: usize) -> u32 {
    if n >= 4 {
        0xF
    } else {
        (1 << n) - 1
    }
}

fn fill(lanes_reg: Reg, data: Reg, d: &[u8]) {
    for word in d.chunks(4) {
        let mut w = [0; 4];
        w[..word.len()].copy_from_slice(word);
        lanes_reg.write(lanes(word.len()));
        data.write(u32::from_le_bytes(w));
    }
}

/// Both programs write which bytes count before they read, too.
fn drain(lanes_reg: Reg, data: Reg, to: &mut [u8]) {
    for part in to.chunks_mut(4) {
        lanes_reg.write(lanes(part.len()));
        part.copy_from_slice(&data.read().to_le_bytes()[..part.len()]);
    }
}

/// The alternate setting that the computer has chosen for an interface below 8: the controller serves that request itself,
/// and `usb_device` does not hear of it. Classes are polled after each such request.
pub fn alternate_setting(interface: u8) -> u8 {
    (REPIFALTIF.read() >> (4 * (interface as u32 & 7)) & 0xF) as u8
}

/// What waits in the queue for sound is not sent.
fn stop_sound() {
    REP7CTL.clear(SOUND_ON);
    REP7CTL.set(SOUND_EMPTY);
    REP7CTL.clear(SOUND_EMPTY);
    RDLCIE_UDLC.clear(SOUND_SENT);
    RDLCIF_UDLC.write(SOUND_SENT);
}

/// One packet, in the order of the stock firmware's code, which nothing calls there.
fn send_sound(d: &[u8]) {
    REP7CTL.set(SOUND_ON);
    REP7CTL.set(SOUND_EMPTY);
    REP7CTL.clear(SOUND_EMPTY);
    fill(REP7VB, REP7FIFO, d);
    RDLCIF_UDLC.write(SOUND_SENT);
    RDLCIE_UDLC.set(SOUND_SENT);
}

impl Control {
    fn of(setup: [u8; 8]) -> Control {
        Control {
            ours: false,
            to_computer: setup[0] & 0x80 != 0,
            expected: u16::from_le_bytes([setup[6], setup[7]]) as usize,
            done: 0,
            last: false,
        }
    }
    /// `usb_device` ends an answer of whole packets with an empty one, even when the computer has all that it asked for
    /// and expects none.
    fn superfluous(&self, len: usize) -> bool {
        self.ours || len == 0 && self.to_computer && self.expected > 0 && self.done >= self.expected
    }
    fn send(d: &[u8]) {
        REP0_CTRL.set(DIRECTION_IN);
        REP0_CNTR.write(0);
        fill(REP0_VB, REP0_FIFO, d);
        REP0_CNTR.write(d.len() as u32);
        RDLCIF_UDLC.write(EP0_IN);
        RDLCIE_UDLC.set(EP0_IN);
        REP0_CTRL.set(SEND | EP0_ON);
    }
    fn listen() {
        REP0_CTRL.set(TAKEN);
        REP0_CTRL.clear(DIRECTION_IN);
        RDLCIF_UDLC.write(EP0_OUT);
        RDLCIE_UDLC.set(EP0_OUT);
        REP0_CTRL.set(EP0_ON);
    }
}

/// Whether the driver tells `usb_device` of this request: the controller serves the other standard ones, as in the stock
/// firmware, which does nothing should one arrive.
fn wanted(setup: [u8; 8]) -> bool {
    const GET_DESCRIPTOR: u8 = 6;
    setup[0] & 0x60 != 0 || setup[1] == GET_DESCRIPTOR
}
const SET_CONFIGURATION_1: [u8; 8] = [0, 9, 1, 0, 0, 0, 0, 0];

impl State {
    fn allocate(
        &mut self,
        speed: Speed,
        direction: UsbDirection,
        wanted: Option<EndpointAddress>,
        kind: EndpointType,
        size: u16,
    ) -> Result<EndpointAddress> {
        let d = (direction == UsbDirection::Out) as usize;
        let largest = match speed {
            Speed::Full => 64,
            Speed::High => 512,
        };
        let free = |n: &u8| !self.allocated(*n, d) && wanted.is_none_or(|w| w.index() == *n as usize);
        let number = match kind {
            EndpointType::Control if size as usize <= CONTROL_SIZE => Some(0).filter(free),
            // Nor the other direction of the same pair, whose queue it is too
            EndpointType::Bulk if size <= largest => {
                let pairs = ORDER[d].iter().map(|i| &PAIRS[*i]);
                let mut pairs = pairs.filter(|p| !self.allocated(p.ends[1 - d].0, 1 - d));
                pairs.find(|p| free(&p.ends[d].0)).map(|p| p.ends[d].0)
            }
            EndpointType::Interrupt if direction == UsbDirection::In => {
                let mut fit = SMALL.iter().filter(|e| e.2 >= size as usize);
                fit.find(|e| free(&e.0)).map(|e| e.0)
            }
            EndpointType::Isochronous { .. } if direction == UsbDirection::In && size as usize <= SOUND_SIZE => {
                Some(SOUND).filter(free)
            }
            _ => return Err(UsbError::Unsupported),
        };
        let number = number.ok_or(UsbError::EndpointOverflow)?;
        self.allocated[d] |= 1 << number;
        Ok(EndpointAddress::from_parts(number as usize, direction))
    }
    fn allocated(&self, number: u8, direction: usize) -> bool {
        self.allocated[direction] >> number & 1 != 0
    }
    /// The pairs in use: neither program ever touches the third
    fn pairs(&self) -> impl Iterator<Item = &'static Pair> {
        let used = self.allocated[0] | self.allocated[1];
        PAIRS.iter().filter(move |p| used >> p.ends[0].0 & 3 != 0)
    }
    /// The endpoints from the computer that are in use
    fn listeners(&self) -> impl Iterator<Item = &'static Pair> {
        let out = self.allocated[1];
        PAIRS.iter().filter(move |p| out >> p.ends[1].0 & 1 != 0)
    }
    fn configure(&mut self) {
        self.pairs().for_each(Pair::stop);
        self.stop_sound();
        (self.configured, self.busy, self.waiting, self.stalled) = (true, 0, 0, [0; 2]);
        self.listeners().for_each(Pair::listen);
        self.setup = Some(SET_CONFIGURATION_1);
        self.control = Control {
            ours: true,
            ..Control::of(SET_CONFIGURATION_1)
        };
    }
    fn stop_sound(&mut self) {
        if self.allocated(SOUND, 0) {
            stop_sound();
            self.busy &= !(1 << SOUND);
        }
    }
    /// Reads a set-up packet; whether `usb_device` must see it.
    fn take_setup(&mut self) -> bool {
        // Both programs look at this: the flag alone does not mean that there is a packet for the program
        if !REP0_CTRL.any(SETUP_THERE) {
            return false;
        }
        let words = [REP0_SETUP_FIFO.read(), REP0_SETUP_FIFO.read()];
        let mut setup = [0; 8];
        setup[..4].copy_from_slice(&words[0].to_le_bytes());
        setup[4..].copy_from_slice(&words[1].to_le_bytes());
        if !wanted(setup) {
            return false;
        }
        // What is left of the transfer before it
        RDLCIF_UDLC.write(EP0_IN | EP0_OUT);
        self.busy &= !1;
        self.waiting &= !1;
        self.stalled = self.stalled.map(|s| s & !1);
        self.sent = false;
        self.control = Control::of(setup);
        if !self.control.to_computer && self.control.expected > 0 {
            Control::listen();
        }
        self.setup = Some(setup);
        true
    }
    fn events(&mut self) -> PollResult {
        if event(RDLCIF_UDLC, RDLCIE_UDLC, RESET) {
            return PollResult::Reset;
        }
        let (mut ep_setup, mut ep_out, mut ep_in_complete) = (0, 0, 0);
        if core::mem::take(&mut self.sent) {
            ep_in_complete |= 1;
        }
        // One at a time: the set-up packet after a configuration waits for the next call
        if self.up(CONFIGURED) {
            self.configure();
            ep_setup |= 1;
        } else if self.setup.is_none() && ep_in_complete == 0 && self.up(SETUP) && self.take_setup() {
            ep_setup |= 1;
        }
        let answered = RSTANDARD_REQ_IF.read() & REQUESTS;
        if answered != 0 {
            RSTANDARD_REQ_IF.write(answered);
        }
        if answered & STALL_CLEARED != 0 {
            self.stalled = self.stalled.map(|s| s & 1);
        }
        if answered & INTERFACE_SET != 0 {
            // A packet of before must not begin what the computer hears next
            self.stop_sound();
        }
        if event(RDLCIF_UDLC, RDLCIE_UDLC, SOUND_SENT) {
            ep_in_complete |= 1 << SOUND;
        }
        if event(RDLCIF_UDLC, RDLCIE_UDLC, EP0_IN) {
            self.busy &= !1;
            ep_in_complete |= 1;
            let c = &self.control;
            if c.to_computer && c.expected > 0 && c.last {
                Control::listen();
            }
        }
        if event(RDLCIF_UDLC, RDLCIE_UDLC, EP0_OUT) {
            self.waiting |= 1;
            ep_out |= 1;
        }
        for (n, .., flag) in SMALL {
            if event(RDLCIF_UDLC, RDLCIE_UDLC, flag) {
                ep_in_complete |= 1 << n;
            }
        }
        for p in &PAIRS {
            if p.event(0) {
                ep_in_complete |= 1 << p.ends[0].0;
            }
            if p.event(1) {
                ep_out |= 1 << p.ends[1].0;
            }
        }
        self.busy &= !ep_in_complete;
        self.waiting |= ep_out;
        // Without an endpoint: `usb_device` then polls the classes, which look at `alternate_setting`
        if ep_setup | ep_out | ep_in_complete != 0 || answered & INTERFACE_SET != 0 {
            return PollResult::Data {
                ep_out,
                ep_in_complete,
                ep_setup,
            };
        }
        if self.up(SUSPEND) {
            return PollResult::Suspend;
        }
        if self.up(RESUME) {
            return PollResult::Resume;
        }
        PollResult::None
    }
    /// One of the flags that stay enabled
    fn up(&self, flag: u32) -> bool {
        let up = RDLCIF_UDLC.any(flag);
        if up {
            RDLCIF_UDLC.write(flag);
        }
        up
    }

    fn write(&mut self, n: u8, d: &[u8]) -> Result<usize> {
        if self.busy >> n & 1 != 0 || n != 0 && !self.configured {
            return Err(UsbError::WouldBlock);
        }
        if n == 0 {
            if d.len() > CONTROL_SIZE {
                return Err(UsbError::BufferOverflow);
            }
            if self.control.superfluous(d.len()) {
                self.sent = true;
                return Ok(d.len());
            }
            let c = &mut self.control;
            c.done += d.len();
            c.last = d.len() < CONTROL_SIZE || c.done >= c.expected;
            Control::send(d);
        } else if let Some((_, ctrl, size, flag)) = SMALL.into_iter().find(|s| s.0 == n) {
            if d.len() > size {
                return Err(UsbError::BufferOverflow);
            }
            fill(ctrl.step(3, 4), ctrl.step(2, 4), d);
            RDLCIF_UDLC.write(flag);
            RDLCIE_UDLC.set(flag);
            ctrl.set(9);
        } else if n == SOUND {
            if d.len() > SOUND_SIZE {
                return Err(UsbError::BufferOverflow);
            }
            send_sound(d);
        } else {
            let p = PAIRS.iter().find(|p| p.ends[0].0 == n);
            let p = p.ok_or(UsbError::InvalidEndpoint)?;
            if d.len() > largest() {
                return Err(UsbError::BufferOverflow);
            }
            p.send(d);
        }
        self.busy |= 1 << n;
        Ok(d.len())
    }

    fn read(&mut self, n: u8, to: &mut [u8]) -> Result<usize> {
        if n == 0 {
            if let Some(setup) = self.setup.take() {
                let to = to.get_mut(..8).ok_or(UsbError::BufferOverflow)?;
                to.copy_from_slice(&setup);
                return Ok(8);
            }
        }
        if self.waiting >> n & 1 == 0 {
            return Err(UsbError::WouldBlock);
        }
        if n == 0 {
            let len = REP0_CNTR.read() as usize & 0x7F;
            self.waiting &= !1;
            let part = to.get_mut(..len);
            let fits = part.is_some();
            if let Some(part) = part {
                drain(REP0_VB, REP0_FIFO, part);
            }
            self.control.done += len;
            let c = &self.control;
            if !c.to_computer && c.done < c.expected && len == CONTROL_SIZE {
                Control::listen();
            } else {
                REP0_CTRL.set(TAKEN);
            }
            return fits.then_some(len).ok_or(UsbError::BufferOverflow);
        }
        let p = PAIRS.iter().find(|p| p.ends[1].0 == n);
        let p = p.ok_or(UsbError::InvalidEndpoint)?;
        let len = p.received();
        let to = to.get_mut(..len).ok_or(UsbError::BufferOverflow)?;
        drain(p.lanes, p.data, to);
        p.ctrl.set(PACKET_TAKEN);
        self.waiting &= !(1 << n);
        p.listen();
        Ok(len)
    }
}

/// The largest bulk packet at the speed of the bus
fn largest() -> usize {
    const FULL_SPEED: u32 = 1 << 1;
    if RUDC_STATUS.any(FULL_SPEED) {
        64
    } else {
        512
    }
}

impl UsbBus for Usb {
    fn alloc_ep(
        &mut self,
        direction: UsbDirection,
        wanted: Option<EndpointAddress>,
        kind: EndpointType,
        size: u16,
        _interval: u8,
    ) -> Result<EndpointAddress> {
        let speed = self.speed;
        self.with(|s| s.allocate(speed, direction, wanted, kind, size))
    }

    /// Connects. Waits first until the computer has noticed that what was there before has gone.
    fn enable(&mut self) {
        disconnect();
        let until = critical_section::with(|cs| UNPLUGGED_AT.borrow(cs).get()) + UNPLUGGED.0;
        sleep(Micros(until.saturating_sub(Instant::now().as_micros())));
        R_SYSTEM_MIPI_CTRL.clear(TRANSCEIVER_OFF);
        sleep(Micros::from_millis(10));
        // If it fails there is nothing better to do than to go on: the computer sees nothing, or a broken device
        let _ = reset_controller();
        REP5CTL.set(2);
        REP5CTL.clear(2);
        for p in &PAIRS {
            p.empty_dma();
            p.dma.write(DMA_LENGTH_WRITABLE);
        }
        RUDC_IRQ_ENABLE.write(0);
        RUDLC_SET2.write(1);
        RUDLC_SET0.set(0x34);
        let slow = if self.speed == Speed::Full { FULL_SPEED_ONLY } else { 0 };
        RUDLC_SET1.modify(|v| v & !(DISCONNECT_TOO | FULL_SPEED_ONLY) | SELF_POWERED | slow);
        REP0_CTRL.write(TAKEN);
        RUDC_STALL_CTRL.write(0x3700);
        REP0_CNTR.write(0);
        REP12_CTRL.set(FLUSH);
        USB_358.set(FLUSH);
        for r in [REP5CTL, REP5EN, USB_160] {
            r.clear(1);
        }
        REP12_CTRL.write(0);
        RUDC_AS_CTRL.write(0);
        for flags in [RDLCIF_UDLC, RSTANDARD_REQ_IF, RNEWEP_IF, RUDC_IRQ_FLAG] {
            flags.write(!0);
        }
        RDLCIE_UDLC.write(ALWAYS);
        RUDCCS_UDC.set(LOW_HALF);
        RSTANDARD_REQ_IE.write(REQUESTS);
        RUDLC_SET0.clear(SOFT_DISCONNECT);
        RUDCCS_UDC.clear(DISCONNECT);
        if self.speed == Speed::High {
            tune_transceiver();
        }
    }

    fn reset(&self) {
        self.with(|s| {
            s.pairs().for_each(Pair::reset);
            s.stop_sound();
            RNEWEP_IE.write(0);
            RDLCIE_UDLC.write(ALWAYS);
            *s = State {
                allocated: s.allocated,
                ..State::default()
            };
        })
    }

    /// The controller has set it already.
    fn set_device_address(&self, _: u8) {}

    fn write(&self, ep: EndpointAddress, d: &[u8]) -> Result<usize> {
        if ep.is_out() {
            return Err(UsbError::InvalidEndpoint);
        }
        self.with(|s| s.write(ep.index() as u8, d))
    }
    fn read(&self, ep: EndpointAddress, to: &mut [u8]) -> Result<usize> {
        if ep.is_in() {
            return Err(UsbError::InvalidEndpoint);
        }
        self.with(|s| s.read(ep.index() as u8, to))
    }

    fn set_stalled(&self, ep: EndpointAddress, stalled: bool) {
        let (n, d) = (ep.index() as u8, ep.is_out() as usize);
        let Some(bit) = STALLS.iter().position(|e| *e == n) else {
            return;
        };
        self.with(|s| {
            // The next set-up packet ends that of endpoint 0
            let both = if n == 0 {
                s.stalled[0] | s.stalled[1]
            } else {
                s.stalled[d]
            };
            if both >> n & 1 == stalled as u16 || n == 0 && !stalled {
                return;
            }
            let (on, off) = (1 << bit, 1 << (bit + 8));
            RUDC_STALL_CTRL.modify(|v| if stalled { v & !off | on } else { v & !on | off });
            s.stalled[d] = s.stalled[d] & !(1 << n) | (stalled as u16) << n;
        })
    }
    fn is_stalled(&self, ep: EndpointAddress) -> bool {
        self.with(|s| s.stalled[ep.is_out() as usize] >> ep.index() & 1 != 0)
    }

    fn suspend(&self) {}
    fn resume(&self) {}

    fn poll(&self) -> PollResult {
        self.with(State::events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use usb_device::endpoint::{IsochronousSynchronizationType, IsochronousUsageType};

    fn ask(s: &mut State, d: UsbDirection, kind: EndpointType, size: u16) -> Result<u8> {
        s.allocate(Speed::Full, d, None, kind, size).map(u8::from)
    }

    #[test]
    fn endpoints_in_order() {
        use EndpointType::*;
        use UsbDirection::*;
        let mut b = State::default();
        assert_eq!(ask(&mut b, Out, Control, 64), Ok(0));
        assert_eq!(ask(&mut b, In, Control, 64), Ok(0x80));
        assert_eq!(ask(&mut b, In, Interrupt, 8), Ok(0x86));
        assert_eq!(ask(&mut b, In, Interrupt, 8), Ok(0x84));
        assert_eq!(ask(&mut b, In, Interrupt, 64), Ok(0x83));
        assert_eq!(ask(&mut b, In, Interrupt, 1), Err(UsbError::EndpointOverflow));
        assert_eq!(ask(&mut b, Out, Interrupt, 8), Err(UsbError::Unsupported));
        let sound = Isochronous {
            synchronization: IsochronousSynchronizationType::Asynchronous,
            usage: IsochronousUsageType::Data,
        };
        assert_eq!(ask(&mut b, Out, sound, 64), Err(UsbError::Unsupported));
        assert_eq!(ask(&mut b, In, sound, 257), Err(UsbError::Unsupported));
        assert_eq!(ask(&mut b, In, sound, 256), Ok(0x87));
        assert_eq!(ask(&mut b, In, sound, 64), Err(UsbError::EndpointOverflow));
        assert_eq!(ask(&mut b, Out, Bulk, 64), Ok(9));
        assert_eq!(ask(&mut b, In, Bulk, 64), Ok(0x81));
        assert_eq!(ask(&mut b, In, Bulk, 512), Err(UsbError::Unsupported));
        assert_eq!(ask(&mut b, Out, Bulk, 64), Ok(11));
        // Pair 10, 11 is taken by 11
        assert_eq!(ask(&mut b, In, Bulk, 64), Err(UsbError::EndpointOverflow));
        let high = State::default().allocate(Speed::High, In, None, Bulk, 512);
        assert_eq!(high.map(u8::from), Ok(0x81));
    }
    #[test]
    fn requests() {
        assert!(wanted([0x80, 6, 0, 1, 0, 0, 18, 0]));
        assert!(wanted([0x21, 0x20, 0, 0, 0, 0, 7, 0]));
        assert!(!wanted(SET_CONFIGURATION_1));
        let whole = Control {
            done: 64,
            ..Control::of([0x80, 6, 0, 1, 0, 0, 64, 0])
        };
        assert!(whole.superfluous(0));
        let short = Control { expected: 255, ..whole };
        assert!(!short.superfluous(0) && !short.superfluous(5));
        // The status of a transfer from the computer is an empty packet too
        assert!(!Control::of([0x21, 0x22, 1, 0, 0, 0, 0, 0]).superfluous(0));
    }
    #[test]
    fn bytes_that_count() {
        assert_eq!([1, 2, 3, 4, 64].map(lanes), [1, 3, 7, 15, 15]);
    }
}
