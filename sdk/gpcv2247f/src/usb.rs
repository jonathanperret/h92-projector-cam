//! The USB device controller (`soc/usb.md`), as a bus of the crate [`usb_device`]: the classes written for that crate
//! work, within what the hardware has.
//!
//! - **Endpoints have fixed numbers.** One bulk endpoint goes to the computer (1) and one comes from it (2), and three
//!   interrupt ones go to the computer (6, 4, 3: at most 8, 32 and 64 bytes). There is no interrupt endpoint from the
//!   computer. The isochronous one for sound (7, at most 256 bytes) is supported, that for
//!   video (5) is not.
//! - **The two bulk endpoints share one queue**, so they take turns: 2 listens but while a packet waits on 1, which can
//!   only be written once what came on 2 has been read. A class must therefore read what comes, whatever it has to say.
//! - The controller answers most standard requests itself. The driver tells `usb_device` of a new configuration as if
//!   the request had come, so that its state is right.
//!
//! - **Large control requests.** `usb_device` takes 128 bytes from the computer at most. A vendor request with more, up to
//!   [`LARGE`], is received here: the class sees it once all data are there, as a request without data, and finds them
//!   with [`large_data`].
//!
//! The processor moves the packets that the classes read and write. Much at once goes by DMA: [`send_long`] and
//! [`receive_long`].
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

mod long;

pub use long::{
    accept_packet, cancel_long, long_active, long_left, long_received, one_packet_at_a_time, receive_long, send_long,
    LONG_UNIT,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    /// 12 Mbit/s: bulk packets of up to 64 bytes, which most classes for `usb_device` use
    #[default]
    Full,
    /// 480 Mbit/s if the computer and all hubs on the way have it, 12 if not: see [`speed`]. The classes must be made for
    /// both: they ask for bulk endpoints of 512 bytes, send packets of [`bulk_packet`], and describe themselves for each
    /// speed, which `usb_device` does not do for them.
    High,
}

// RDLCIF_UDLC
const RESET: u32 = 1;
const SETUP: u32 = 1 << 2;
const EP0_OUT: u32 = 1 << 3;
const EP0_IN: u32 = 1 << 4;
const BULK_SENT: u32 = 1 << 6;
const BULK_RECEIVED: u32 = 1 << 7;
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
/// A packet has been received
const PACKET_THERE: u32 = 1 << 6;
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
// REP12_CTRL, the bulk endpoints
const STOP: u32 = 1;
const FLUSH: u32 = 1 << 2;
const PACKET_TAKEN: u32 = 1 << 3;
const PACKET_READY: u32 = 1 << 4;
const IN_ON: u32 = 1 << 8;
const OUT_ON: u32 = 1 << 9;
/// RUDC_AS_CTRL: which half of the queue is current
const HALF_1: u32 = 1 << 2;
/// The numbers of the bulk endpoints
const TO_COMPUTER: u8 = 1;
const FROM_COMPUTER: u8 = 2;

/// The time of a bulk packet of 64 bytes at full speed, with its handshake
const LONGEST_PACKET: Micros = Micros(60);

const CONTROL_SIZE: usize = 64;
/// The most that a vendor request can bring from the computer
pub const LARGE: usize = 4096;
/// What `usb_device` can receive with a request
const SMALL_REQUEST: usize = 128;
/// The isochronous endpoint for sound, and its queue
const SOUND: u8 = 7;
const SOUND_SIZE: usize = 256;
/// How long the computer must see nothing to notice that the device has changed: a hub looks every 100 ms or so
const UNPLUGGED: Micros = Micros::from_millis(250);

/// Interrupt endpoints: number, control register (data 8 bytes further, lanes 12), size, flag in RDLCIF_UDLC. The
/// smallest first.
const SMALL: [(u8, Reg, usize, u32); 3] = [
    (6, REP6CS, 8, 1 << 22),
    (4, REP4CS, 32, 1 << 20),
    (3, REP3CS, 64, 1 << 14),
];
/// Endpoints up to this one have a bit of RUDC_STALL_CTRL; 8 bits further it ends the stall
const LAST_THAT_STALLS: u8 = 3;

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
    /// The data go to `LARGE_DATA`
    large: bool,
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
    /// A bulk packet has gone, and endpoint 2 does not listen again yet: the next packet may follow at once
    turned: bool,
    stalled: [u16; 2],
}

/// When the computer last lost sight of the camera, in microseconds since the start
static UNPLUGGED_AT: Mutex<Cell<u64>> = Mutex::new(Cell::new(0));

/// TRIAL, to go once the camera has decided: ways to receive on endpoint 0
#[derive(Clone, Copy, PartialEq)]
enum Off {
    Never,
    Before,
    After,
}
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// The flag alone
    Flag,
    /// Flag down, bit 6, enable off, flag down again: as in 1420bf7, without its wait and with it
    Twice,
    TwiceWait,
    /// Enable off, flag down, bit 6: as in the stock firmware
    Bit,
}
#[derive(Clone, Copy)]
struct Variant {
    /// EP0_ON goes off, against the reading of the packet
    off: Off,
    look: Look,
    /// Data that are there with their set-up packet stay; with bit 6 only
    keeps: bool,
    keeps_bit: bool,
    /// EP0_ON goes off after a packet to the computer
    in_off: bool,
}
const fn variant(off: Off, look: Look, keeps: bool, keeps_bit: bool, in_off: bool) -> Variant {
    Variant {
        off,
        look,
        keeps,
        keeps_bit,
        in_off,
    }
}
/// tools/usb_check.py names them
pub const VARIANTS: usize = 10;
static WAYS: [Variant; VARIANTS] = [
    variant(Off::Before, Look::Flag, true, false, true),
    variant(Off::Never, Look::Flag, false, false, false),
    variant(Off::After, Look::Flag, false, false, false),
    variant(Off::Never, Look::Flag, true, false, true),
    variant(Off::After, Look::Flag, true, false, true),
    variant(Off::After, Look::Bit, true, false, true),
    variant(Off::Before, Look::Bit, true, false, true),
    variant(Off::Before, Look::Twice, true, true, true),
    variant(Off::Before, Look::TwiceWait, true, false, true),
    variant(Off::Before, Look::TwiceWait, true, true, true),
];
#[derive(Clone, Copy)]
struct Trial {
    way: usize,
    good_at: u64,
    /// Until then the processor is busy after each answer, as with other interrupts: the next set-up packet and its data come
    /// before the driver looks
    busy_until: u64,
    /// Data there with their set-up packet; flags without bit 6; returns to the first way
    counts: [u32; 3],
}
static TRIAL: Mutex<Cell<Trial>> = Mutex::new(Cell::new(Trial {
    way: 0,
    good_at: 0,
    busy_until: 0,
    counts: [0; 3],
}));
fn trial() -> Trial {
    critical_section::with(|cs| TRIAL.borrow(cs).get())
}
fn change_trial(f: impl FnOnce(&mut Trial)) {
    critical_section::with(|cs| {
        let mut t = TRIAL.borrow(cs).get();
        f(&mut t);
        TRIAL.borrow(cs).set(t);
    })
}
fn way() -> Variant {
    WAYS[trial().way]
}
/// The way, and the counts
pub fn trial_state() -> [u32; 4] {
    let t = trial();
    [t.way as u32, t.counts[0], t.counts[1], t.counts[2]]
}
/// A good request has come: 1 s more
pub fn trial_good() {
    let now = Instant::now().as_micros();
    change_trial(|t| t.good_at = now);
}
/// Another way from now on, the processor busy for 500 ms or not
pub fn trial_way(way: usize, busy: bool) {
    let now = Instant::now().as_micros();
    change_trial(|t| (t.way, t.good_at, t.busy_until) = (way % VARIANTS, now, if busy { now + 500_000 } else { 0 }));
}

/// The data of a large request, and how many there are
static LARGE_DATA: Mutex<RefCell<([u8; LARGE], usize)>> = Mutex::new(RefCell::new(([0; LARGE], 0)));

/// The data of the vendor request that a class has just been given without any: empty if it had none.
pub fn large_data<T>(f: impl FnOnce(&[u8]) -> T) -> T {
    critical_section::with(|cs| {
        let d = LARGE_DATA.borrow_ref(cs);
        f(&d.0[..d.1])
    })
}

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
    let connected = let_go();
    long::forget();
    if !connected {
        return;
    }
    let now = Instant::now().as_micros();
    critical_section::with(|cs| UNPLUGGED_AT.borrow(cs).set(now));
}

/// What [`disconnect`] does, without the time. False if the transceiver is off already: the controller is not touched then, since an
/// access to it may never be answered (`soc/usb.md`).
pub(crate) fn let_go() -> bool {
    if R_SYSTEM_MIPI_CTRL.read() & TRANSCEIVER_OFF == TRANSCEIVER_OFF {
        return false;
    }
    RUDLC_SET1.set(DISCONNECT_TOO);
    RUDLC_SET0.set(SOFT_DISCONNECT);
    RUDCCS_UDC.set(DISCONNECT);
    RDLCIE_UDLC.write(0);
    RSTANDARD_REQ_IE.write(0);
    RNEWEP_IE.write(0);
    RUDC_IRQ_ENABLE.write(0);
    for dma in [RUDC_EP12DMA, RUDC_EP7DMA] {
        dma.write(0);
    }
    long::forget();
    // Whatever becomes of the reset, the transceiver goes off
    let _ = reset_controller();
    RUDLC_SET0.set(SOFT_DISCONNECT);
    R_SYSTEM_MIPI_CTRL.set(TRANSCEIVER_OFF);
    true
}

/// After [`let_go`], for the BootROM: the transceiver, on. The controller must be left alone for some ms.
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
pub(crate) fn transceiver_on() {
    R_SYSTEM_MIPI_CTRL.clear(TRANSCEIVER_OFF);
}
/// Then: the BootROM takes for granted that these switches are as at power-on. The computer still sees nothing.
#[cfg_attr(not(target_os = "none"), allow(dead_code))]
pub(crate) fn leave_to_bootrom() {
    RUDLC_SET1.clear(DISCONNECT_TOO | FULL_SPEED_ONLY);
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
        // Without the settings the link may still work
        let _ = set_transceiver_register(register, value);
    }
}
/// Reads a register of the transceiver, which has its own bus behind the controller. It must be on.
pub fn transceiver_register(number: u8) -> core::result::Result<u8, TimedOut> {
    RUDPHYI2CDR.write((number as u32) << 8);
    transceiver_command(1 << 2)?;
    Ok(RUDPHYI2CDR.read() as u8)
}
pub fn set_transceiver_register(number: u8, value: u8) -> core::result::Result<(), TimedOut> {
    RUDPHYI2CDR.write((number as u32) << 8 | value as u32);
    transceiver_command(1 << 2 | 1 << 1)
}
fn transceiver_command(what: u32) -> core::result::Result<(), TimedOut> {
    const GO: u32 = 1;
    RUDPHYI2CCR.write(what | GO);
    RUDPHYI2CCR.wait_clear(GO, Micros(1000))
}

fn stop_bulk() {
    REP12_CTRL.set(STOP);
    // Both, and the two bits above them, as the BootROM and the stock firmware do
    REP12_CTRL.clear(IN_ON * 0xF);
    REP12_CTRL.clear(STOP);
}
fn empty_dma() {
    RUDC_EP12DMA.write(DMA_LENGTH_WRITABLE);
    RUDC_EP12DMA.set(DMA_EMPTY);
    // If it never ends there is nothing better to do than to go on
    let _ = RUDC_EP12DMA.wait_set(DMA_EMPTY_DONE, Micros(1000));
}
/// Stops both bulk endpoints, so that the queue can be used for something else. Not if a packet has come: it stays in the
/// queue, and `events` will tell of it.
fn stop_listening() -> Result<()> {
    stop_bulk();
    if RDLCIE_UDLC.any(BULK_RECEIVED) {
        // It listened, and a packet may be on its way
        sleep(LONGEST_PACKET);
        if RDLCIF_UDLC.any(BULK_RECEIVED) {
            return Err(UsbError::WouldBlock);
        }
        RDLCIE_UDLC.clear(BULK_RECEIVED);
    }
    Ok(())
}
/// The bulk endpoints are stopped.
fn send_bulk(d: &[u8]) {
    REP12_CTRL.set(FLUSH);
    RUDC_AS_CTRL.set(1);
    REP12_CTRL.set(IN_ON);
    fill(REP12_VB, REP12_PIPO, d);
    RDLCIF_UDLC.write(BULK_SENT);
    RDLCIE_UDLC.set(BULK_SENT);
    REP12_CTRL.set(PACKET_READY);
}
/// Lets one packet in.
fn listen_bulk() {
    stop_bulk();
    RUDC_EP12DMA.write(DMA_LENGTH_WRITABLE);
    RUDC_AS_CTRL.set(1);
    REP12_CTRL.set(FLUSH);
    RDLCIF_UDLC.write(BULK_RECEIVED);
    RDLCIE_UDLC.set(BULK_RECEIVED);
    REP12_CTRL.set(OUT_ON);
}
fn bulk_received() -> usize {
    // The low byte; the high one is in the next register
    let low = if RUDC_AS_CTRL.any(HALF_1) {
        REP12_CNTRL
    } else {
        REP12_POCNTL
    };
    ((low.read() & 0xFF) | (low.step(1, 4).read() & 0xFF) << 8) as usize
}

/// A flag of RDLCIF_UDLC, if it is up and enabled; it is then down again, and not enabled.
fn event(flag: u32) -> bool {
    let up = RDLCIF_UDLC.read() & RDLCIE_UDLC.read() & flag != 0;
    if up {
        RDLCIE_UDLC.clear(flag);
        RDLCIF_UDLC.write(flag);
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
    (settings() >> (4 * (interface as u32 & 7)) & 0xF) as u8
}
/// Those of the interfaces 0 to 7, 4 bits for each
pub fn settings() -> u32 {
    REPIFALTIF.read()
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
            large: setup[0] & 0xE0 == 0x40
                && (SMALL_REQUEST + 1..=LARGE).contains(&(u16::from_le_bytes([setup[6], setup[7]]) as usize)),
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
        // A smaller one would lose packets at high speed, where the size is fixed
        let fits = size <= largest && (speed == Speed::Full || size == largest);
        let free = |n: &u8| !self.allocated(*n, d) && wanted.is_none_or(|w| w.index() == *n as usize);
        let number = match kind {
            EndpointType::Control if size as usize <= CONTROL_SIZE => Some(0).filter(free),
            EndpointType::Bulk if fits => Some([TO_COMPUTER, FROM_COMPUTER][d]).filter(free),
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
    /// Endpoint 2 listens again, if it is in use and nothing is in the queue.
    fn listen(&mut self) {
        self.turned = false;
        let queue = self.busy >> TO_COMPUTER & 1 | self.waiting >> FROM_COMPUTER & 1;
        let already = RDLCIE_UDLC.any(BULK_RECEIVED);
        if self.configured && queue == 0 && !already && self.allocated(FROM_COMPUTER, 1) && long::may_listen() {
            listen_bulk();
        }
    }
    fn configure(&mut self) {
        stop_bulk();
        self.stop_sound();
        // Those of endpoint 0 are left from the transfer before
        RDLCIE_UDLC.clear(BULK_SENT | BULK_RECEIVED | EP0_IN | EP0_OUT);
        RDLCIF_UDLC.write(EP0_IN | EP0_OUT);
        cancel_long();
        long::forget();
        (self.configured, self.busy, self.waiting, self.stalled) = (true, 0, 0, [0; 2]);
        self.listen();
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
        // Endpoint 0 may still be open for the empty packet that ended the transfer before: if the processor was busy, the
        // data of this request have come through it already, and must stay. That packet itself has no bytes
        let v = way();
        if v.keeps {
            REP0_CTRL.clear(EP0_ON);
        }
        let brings_data = setup[0] & 0x80 == 0 && setup[6..] != [0, 0];
        let came = brings_data && RDLCIF_UDLC.any(EP0_OUT) && REP0_CNTR.read() & 0x7F != 0;
        change_trial(|t| t.counts[0] += came as u32);
        let there = came && v.keeps && (!v.keeps_bit || REP0_CTRL.any(PACKET_THERE));
        // What is left of the transfer before it
        RDLCIF_UDLC.write(if there { EP0_IN } else { EP0_IN | EP0_OUT });
        self.busy &= !1;
        self.waiting &= !1;
        // That a refusal ends with the next set-up packet by itself is not seen on the camera: this ends it in any case
        if (self.stalled[0] | self.stalled[1]) & 1 != 0 {
            RUDC_STALL_CTRL.modify(|v| v & !1 | 1 << 8);
        }
        self.stalled = self.stalled.map(|s| s & !1);
        self.sent = false;
        self.control = Control::of(setup);
        if there {
            RDLCIE_UDLC.set(EP0_OUT);
        } else if brings_data {
            Control::listen();
        }
        critical_section::with(|cs| LARGE_DATA.borrow_ref_mut(cs).1 = 0);
        if self.control.large {
            [setup[6], setup[7]] = [0, 0];
        }
        self.setup = Some(setup);
        !self.control.large
    }
    fn ep0_packet(&mut self, look: Look) -> bool {
        let there = || REP0_CTRL.any(PACKET_THERE);
        if matches!(look, Look::Flag | Look::Bit) {
            if !event(EP0_OUT) {
                return false;
            }
            change_trial(|t| t.counts[1] += !there() as u32);
            if look == Look::Flag || there() {
                return true;
            }
            RDLCIE_UDLC.set(EP0_OUT);
            return false;
        }
        if RDLCIF_UDLC.read() & RDLCIE_UDLC.read() & EP0_OUT == 0 {
            return false;
        }
        RDLCIF_UDLC.write(EP0_OUT);
        let mut good = there();
        change_trial(|t| t.counts[1] += !good as u32);
        if !good && look == Look::TwiceWait {
            good = (0..100).any(|_| there());
        }
        if good {
            RDLCIE_UDLC.clear(EP0_OUT);
            RDLCIF_UDLC.write(EP0_OUT);
        }
        good
    }
    /// Back to the first way after 1 s without a good request, whatever state this one has left
    fn watch_trial(&mut self) {
        let t = trial();
        if t.way != 0 && Instant::now().as_micros() - t.good_at > 1_000_000 {
            change_trial(|t| (t.way, t.counts[2]) = (0, t.counts[2] + 1));
            REP0_CTRL.clear(EP0_ON);
            REP0_CTRL.set(TAKEN);
            RDLCIE_UDLC.clear(EP0_IN | EP0_OUT);
            RDLCIF_UDLC.write(EP0_IN | EP0_OUT);
            self.busy &= !1;
            self.waiting &= !1;
            (self.setup, self.control, self.sent) = (None, Control::default(), false);
        }
    }
    /// A packet of a large request. Whether it was the last one.
    fn take_large(&mut self) -> bool {
        let len = REP0_CNTR.read() as usize & 0x7F;
        critical_section::with(|cs| {
            let (data, had) = &mut *LARGE_DATA.borrow_ref_mut(cs);
            let part = len.min(self.control.expected - *had);
            drain(REP0_VB, REP0_FIFO, &mut data[*had..*had + part]);
            *had += part;
            if way().off == Off::After {
                REP0_CTRL.clear(EP0_ON);
            }
            let last = len < CONTROL_SIZE || *had == self.control.expected;
            if last {
                REP0_CTRL.set(TAKEN);
                self.control.large = false;
            } else {
                Control::listen();
            }
            last
        })
    }
    fn events(&mut self) -> PollResult {
        if event(RESET) {
            return PollResult::Reset;
        }
        self.watch_trial();
        let v = way();
        if long::look() || self.turned {
            self.listen();
        }
        let (mut ep_setup, mut ep_out, mut ep_in_complete) = (0, 0, 0);
        if core::mem::take(&mut self.sent) {
            ep_in_complete |= 1;
        }
        // One at a time: the set-up packet after a configuration waits for the next call
        if self.up(CONFIGURED) {
            self.configure();
            ep_setup |= 1;
        } else if (self.setup.is_none() || self.control.large)
            && ep_in_complete == 0
            && self.up(SETUP)
            && self.take_setup()
        {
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
        if event(SOUND_SENT) {
            ep_in_complete |= 1 << SOUND;
        }
        // After each packet endpoint 0 is off until the driver opens it for the next, as in the stock firmware (`0x10B2C`,
        // `0x10BB4`): the data of a new request would else come before `listen`, which throws away what is there
        if event(EP0_IN) {
            if v.in_off {
                REP0_CTRL.clear(EP0_ON);
            }
            self.busy &= !1;
            ep_in_complete |= 1;
            let c = &self.control;
            if c.to_computer && c.expected > 0 && c.last {
                Control::listen();
                let start = Instant::now();
                if start.as_micros() < trial().busy_until {
                    while start.elapsed() < Micros(500) {}
                }
            }
        }
        // Not with a set-up packet: `usb_device` then looks at nothing else of endpoint 0, and the data of the same request,
        // which may be there already, would be lost. The flag stays up for the next call. The stock firmware takes one event
        // at a time too (`0x5C67C`)
        // Nor if a set-up packet has come since it was looked for: the data are its own then. One reading of both flags tells
        let old = ep_setup == 0 && RDLCIF_UDLC.read() & (SETUP | EP0_OUT) == EP0_OUT;
        if (old || !v.keeps) && self.ep0_packet(v.look) {
            if v.off == Off::Before {
                REP0_CTRL.clear(EP0_ON);
            }
            if self.control.large {
                ep_setup |= self.take_large() as u16;
            } else {
                self.waiting |= 1;
                ep_out |= 1;
            }
        }
        for (n, .., flag) in SMALL {
            if event(flag) {
                ep_in_complete |= 1 << n;
            }
        }
        if event(BULK_SENT) {
            ep_in_complete |= 1 << TO_COMPUTER;
            self.turned = true;
        }
        if event(BULK_RECEIVED) {
            ep_out |= 1 << FROM_COMPUTER;
            long::unread(true);
        }
        self.busy &= !ep_in_complete;
        self.waiting |= ep_out;
        let (sent, received) = long::events();
        ep_in_complete |= (sent as u16) << TO_COMPUTER;
        ep_out |= (received as u16) << FROM_COMPUTER;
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
        } else if n == TO_COMPUTER {
            if d.len() > bulk_packet() {
                return Err(UsbError::BufferOverflow);
            }
            if self.waiting >> FROM_COMPUTER & 1 != 0 || long_active() {
                return Err(UsbError::WouldBlock);
            }
            stop_listening()?;
            send_bulk(d);
        } else {
            return Err(UsbError::InvalidEndpoint);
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
            if way().off == Off::After {
                REP0_CTRL.clear(EP0_ON);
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
        let len = bulk_received();
        let to = to.get_mut(..len).ok_or(UsbError::BufferOverflow)?;
        drain(REP12_VB, REP12_PIPO, to);
        REP12_CTRL.set(PACKET_TAKEN);
        self.waiting &= !(1 << n);
        long::unread(false);
        self.listen();
        Ok(len)
    }
}

/// The speed of the bus, once the computer has reset it
pub fn speed() -> Speed {
    const FULL_SPEED: u32 = 1 << 1;
    if RUDC_STATUS.any(FULL_SPEED) {
        Speed::Full
    } else {
        Speed::High
    }
}
/// The largest bulk packet at the speed of the bus: 64 or 512 bytes. A shorter one ends a transfer.
pub fn bulk_packet() -> usize {
    match speed() {
        Speed::Full => 64,
        Speed::High => 512,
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
        empty_dma();
        RUDC_EP12DMA.write(DMA_LENGTH_WRITABLE);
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
            stop_bulk();
            empty_dma();
            RUDC_IRQ_ENABLE.write(0);
            long::forget();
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
        if n > LAST_THAT_STALLS {
            return;
        }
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
            let (on, off) = (1 << n, 1 << (n + 8));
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
        assert_eq!(ask(&mut b, Out, Bulk, 64), Ok(2));
        assert_eq!(ask(&mut b, In, Bulk, 512), Err(UsbError::Unsupported));
        assert_eq!(ask(&mut b, In, Bulk, 64), Ok(0x81));
        assert_eq!(ask(&mut b, In, Bulk, 64), Err(UsbError::EndpointOverflow));
        assert_eq!(ask(&mut b, Out, Bulk, 64), Err(UsbError::EndpointOverflow));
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
        let large = |kind, len: u16| Control::of([kind, 1, 0, 0, 0, 0, len as u8, (len >> 8) as u8]).large;
        assert!(large(0x41, 129) && large(0x40, 4096));
        assert!(!large(0x41, 128) && !large(0x41, 4097) && !large(0xC1, 200) && !large(0x21, 200));
        // The status of a transfer from the computer is an empty packet too
        assert!(!Control::of([0x21, 0x22, 1, 0, 0, 0, 0, 0]).superfluous(0));
    }
    #[test]
    fn bytes_that_count() {
        assert_eq!([1, 2, 3, 4, 64].map(lanes), [1, 3, 7, 15, 15]);
    }
}
