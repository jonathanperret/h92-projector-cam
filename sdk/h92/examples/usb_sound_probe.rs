//! Looks at endpoint 7, isochronous and meant for sound, from the computer (`tools/usb_sound_probe.py`): what makes it
//! send? The computer sends lists of register accesses; the app does one list at the start and another each time a packet
//! has gone, so that new orders can be tried without a new app. Endpoint 5, for video, is there to compare. The data are
//! numbers: the microphone is never used. It goes back to the stock firmware's disk by itself when asked, or after `QUIET`
//! without a request.
#![no_std]
#![no_main]
use h92::chip::mem::bus_address;
use h92::chip::peripherals::Peripherals;
use h92::chip::reg::Reg;
use h92::chip::regs::usb::{RDLCIF_UDLC, RUDC_EP12DMA};
use h92::prelude::*;
use h92::usb::usb_device::class_prelude::*;
use h92::usb::usb_device::control::{Recipient, RequestType};
use h92::usb::usb_device::descriptor::descriptor_type::{ENDPOINT, INTERFACE};
use h92::usb::usb_device::prelude::*;
use h92::usb::{restart_to_loader, Bus, Speed, TEST_ID};

h92::entry!(main);
h92::about!("USB sound probe");

const QUIET: Micros = Micros::from_secs(20);
/// Interface, endpoint and its settings. The stock firmware's webcam has 5 in the settings 1 to 3 of interface 1; the
/// maker's software kit has 7 in setting 5 of interface 3. More settings would not fit: `usb_device` has 128 bytes for all
/// descriptors.
const STREAMS: [(usize, u8, &[u8]); 2] = [(1, 0x85, &[1]), (3, 0x87, &[1, 2, 4, 5])];
const SIZE: usize = 256;
const DMA_BYTES: usize = 2048;
/// The controller's registers
const BLOCK: usize = 0x600;
const LOG: usize = 128;
/// Flags of rDLCIF_UDLC: a packet of endpoint 5 or 7 was sent; DMA done, likewise
const SENT: u32 = 1 << 21 | 1 << 23;
const DMA_SENT: u32 = 1 << 24 | 1 << 25;

#[repr(C, align(16))]
struct Numbers([u32; DMA_BYTES / 4]);

struct Probe<'a> {
    interfaces: [InterfaceNumber; 4],
    /// Given out by the driver, which then stops it when the computer chooses a setting
    sound: EndpointIn<'a, Bus>,
    numbers: Box<Numbers>,
    /// What to do at the start, and at each flag of `on`: operation << 16 | register, value
    lists: [Vec<(u32, u32)>; 2],
    on: u32,
    log: Vec<u32>,
    /// Lists done; flags seen
    turns: u32,
    sent: u32,
    dma_sent: u32,
    began: Instant,
    /// Milliseconds from the start to the last flag
    last: u32,
    asked: Instant,
    leave: bool,
    speed: Option<Speed>,
}

fn reg(offset: usize) -> Reg {
    RUDC_EP12DMA.step(offset / 4, 4)
}

impl Probe<'_> {
    fn run(&mut self, list: usize) {
        for &(op, value) in &self.lists[list] {
            let offset = (op & 0xFFFF) as usize;
            if offset >= BLOCK || offset % 4 != 0 {
                continue;
            }
            let r = reg(offset);
            match op >> 16 {
                0 => r.write(value),
                1 => r.set(value),
                2 => r.clear(value),
                // If it never comes, the registers tell
                3 => drop(r.wait_clear(value, Micros(1000))),
                4 => drop(r.wait_set(value, Micros(1000))),
                // So many bytes to a queue, whose register for the bytes that count comes next: a mark, the length,
                // the number of the list's turn, then bytes that count up
                5 => {
                    let n = (value as usize).min(SIZE);
                    let mut d: [u8; SIZE] = core::array::from_fn(|i| i as u8);
                    (d[0], d[1]) = (0xA5, n as u8);
                    d[2..4].copy_from_slice(&(self.turns as u16).to_le_bytes());
                    for word in d[..n].chunks(4) {
                        let mut w = [0; 4];
                        w[..word.len()].copy_from_slice(word);
                        reg(offset + 4).write((1 << word.len()) - 1);
                        r.write(u32::from_le_bytes(w));
                    }
                }
                6 => r.write(bus_address(self.numbers.0.as_ptr())),
                7 if self.log.len() < LOG => self.log.push(r.read()),
                8 => h92::sleep(Micros(value.min(2000) as u64)),
                _ => {}
            }
        }
        self.turns += 1;
    }
    fn watch(&mut self) {
        let up = RDLCIF_UDLC.read() & (SENT | DMA_SENT);
        if up != 0 {
            RDLCIF_UDLC.write(up);
            self.flags(up);
        }
    }
    fn flags(&mut self, up: u32) {
        self.sent += (up & SENT != 0) as u32;
        self.dma_sent += (up & DMA_SENT != 0) as u32;
        self.last = self.began.elapsed().as_millis() as u32;
        if up & self.on != 0 {
            self.run(1);
        }
    }
}

impl UsbClass<Bus> for Probe<'_> {
    fn get_configuration_descriptors(&self, w: &mut DescriptorWriter) -> h92::usb::usb_device::Result<()> {
        // One packet of sound each millisecond
        let interval = match h92::chip::usb::speed() {
            Speed::Full => 1,
            Speed::High => 4,
        };
        for (n, i) in self.interfaces.into_iter().enumerate() {
            w.interface(i, 0xFF, 0, 0)?;
            // By hand: `usb_device` has one setting for each endpoint
            for (_, endpoint, settings) in STREAMS.into_iter().filter(|s| s.0 == n) {
                for &setting in settings {
                    w.write(INTERFACE, &[i.into(), setting, 1, 0xFF, 0, 0, 0])?;
                    let size = SIZE.to_le_bytes();
                    let interval = if endpoint == 0x85 { 1 } else { interval };
                    w.write(ENDPOINT, &[endpoint, 5, size[0], size[1], interval])?;
                }
            }
        }
        Ok(())
    }
    /// 1: a word at the address in value (high half) and index. 2: the counters. 3: the log, from word `index` on
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if r.request_type != RequestType::Vendor || r.recipient != Recipient::Device {
            return;
        }
        self.asked = Instant::now();
        let at = (r.value as u32) << 16 | r.index as u32;
        let words = |x: ControlIn<Bus>, from: &[u32]| {
            let mut b = [0; 64];
            let n = 4 * from.len().min(16);
            b.chunks_mut(4)
                .zip(from)
                .for_each(|(b, w)| b.copy_from_slice(&w.to_le_bytes()));
            x.accept_with(&b[..n])
        };
        let _ = match r.request {
            // The computer names registers and memory of the chip only
            1 if at % 4 == 0 => words(x, &[unsafe { (at as *const u32).read_volatile() }]),
            2 => words(x, &[self.turns, self.sent, self.dma_sent, self.last]),
            3 => words(x, self.log.get(r.index as usize..).unwrap_or(&[])),
            _ => x.reject(),
        };
    }
    /// 1: writes a word. 4: back to the disk. 5: the first list, then the second at each flag of the mask in value (high
    /// half) and index. 6: more of the list `value`, 8 bytes for each step. 7: no list any more. 8: connects again, at
    /// high speed if value is 1
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if r.request_type != RequestType::Vendor || r.recipient != Recipient::Device {
            return;
        }
        self.asked = Instant::now();
        let at = (r.value as u32) << 16 | r.index as u32;
        let _ = match (r.request, <[u8; 4]>::try_from(x.data())) {
            (1, Ok(w)) if at % 4 == 0 => {
                unsafe { (at as *mut u32).write_volatile(u32::from_le_bytes(w)) }
                x.accept()
            }
            (4, _) => {
                self.leave = true;
                x.accept()
            }
            (5, _) => {
                (self.turns, self.sent, self.dma_sent, self.last) = (0, 0, 0, 0);
                self.log.clear();
                RDLCIF_UDLC.write(SENT | DMA_SENT);
                self.on = at;
                self.began = Instant::now();
                self.run(0);
                x.accept()
            }
            (6, _) if r.value < 2 => {
                for step in x.data().as_chunks::<8>().0 {
                    let word = |i: usize| u32::from_le_bytes([step[i], step[i + 1], step[i + 2], step[i + 3]]);
                    self.lists[r.value as usize].push((word(0), word(4)));
                }
                x.accept()
            }
            (7, _) => {
                self.on = 0;
                self.lists.iter_mut().for_each(Vec::clear);
                x.accept()
            }
            (8, _) => {
                self.speed = Some(if r.value == 1 { Speed::High } else { Speed::Full });
                x.accept()
            }
            _ => x.reject(),
        };
    }
    /// If a list enables the flag, the driver sees it first.
    fn endpoint_in_complete(&mut self, e: EndpointAddress) {
        if e == self.sound.address() {
            self.flags(1 << 23);
        }
    }
}

/// Until the computer asks for the disk, or for another speed, or nothing at all
fn device(speed: Speed) -> Option<Speed> {
    // One device at a time: this function has ended the one before
    let bus = UsbBusAllocator::new(Bus::new(unsafe { Peripherals::steal() }.usb, speed));
    let sound = bus.isochronous(
        IsochronousSynchronizationType::Asynchronous,
        IsochronousUsageType::Data,
        SIZE as u16,
        1,
    );
    let mut probe = Probe {
        interfaces: core::array::from_fn(|_| bus.interface()),
        sound,
        numbers: Box::new(Numbers(core::array::from_fn(|i| 0x5A00_0000 | i as u32))),
        lists: Default::default(),
        on: 0,
        log: Vec::new(),
        turns: 0,
        sent: 0,
        dma_sent: 0,
        began: Instant::now(),
        last: 0,
        asked: Instant::now(),
        leave: false,
        speed: None,
    };
    h92::chip::cache::drain();
    let texts = StringDescriptors::default().product("H92 sound probe");
    let builder = UsbDeviceBuilder::new(&bus, TEST_ID).strings(&[texts]).unwrap();
    let mut device = builder.max_packet_size_0(64).unwrap().build();
    while !probe.leave && probe.speed.is_none() && probe.asked.elapsed() < QUIET {
        device.poll(&mut [&mut probe]);
        probe.watch();
    }
    // The computer has its answer by then
    let end = Instant::now();
    while end.elapsed() < Micros::from_millis(100) {
        device.poll(&mut [&mut probe]);
    }
    probe.speed
}

fn main(_: H92) {
    let mut speed = Some(Speed::Full);
    while let Some(s) = speed {
        speed = device(s);
    }
    restart_to_loader()
}
