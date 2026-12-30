//! Looks for the endpoint of the pipe that receives sound, +0x580 of the USB controller, from the computer
//! (`tools/usb_speaker_probe.py`). First as a device of no class, whose interface 4 has a setting for each number that the
//! endpoint may have; then, when asked, as a USB speaker with the one that works. It plays nothing. It leaves when asked,
//! when Power is pressed, or after `QUIET` without a request.
#![no_std]
#![no_main]
use h92::chip::cache;
use h92::chip::mem::bus_address;
use h92::chip::regs::usb::{
    RNEWEP_IE, RNEWEP_IF, RUDC_EP12DA, RUDC_EP12DMA, RUDC_IRQ_ENABLE, RUDC_IRQ_FLAG, USB_580, USB_584, USB_588, USB_590,
};
use h92::prelude::*;
use h92::usb::usb_device::class_prelude::*;
use h92::usb::usb_device::control::{Recipient, RequestType};
use h92::usb::usb_device::prelude::*;
use h92::usb::{disconnect, leave_for_home, Bus, Speed, TEST_ID};

h92::entry!(main);
h92::about!("USB speaker probe");

const GET_DESCRIPTOR: u8 = 6;
const QUIET: Micros = Micros::from_secs(20);
/// Numbers for the endpoint; setting n of interface 4 has the n-th, from 1. Not 2, which is known.
const CANDIDATES: [u8; 14] = [12, 8, 9, 10, 11, 13, 14, 15, 3, 4, 5, 6, 7, 1];
/// Sound: 48000 samples a second of 16 bits, one channel, a packet each millisecond
const RATE: u32 = 48_000;
const PACKET: usize = 96;
/// `bInterval` at high speed: 2^3 microframes
const EACH_MS: u8 = 4;

// RNEWEP_IF
const RECEIVED: u32 = 1 << 12;
// USB_580
const ON: u32 = 1;
// USB_584
const FOR_DMA: u32 = 1;
const FLUSH: u32 = 1 << 3;
const LENGTH: u32 = 0x1FF;
// RUDC_EP12DMA and RUDC_IRQ_FLAG
const START: u32 = 1 << 31;
const TO_MEMORY: u32 = 1 << 28;
const DMA_DONE: u32 = 1 << 25;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Off,
    Processor,
    Dma,
}
/// Where the DMA writes: whole cache lines
#[repr(C, align(32))]
struct Buffer([u32; PACKET / 4]);

struct Probe {
    way: Way,
    buffer: Box<Buffer>,
    /// Packets; bytes; packets that are as the tool makes them; numbers left out between them; all flags seen in RNEWEP_IF and
    /// in RUDC_IRQ_FLAG; the greatest length seen; the loudest sample
    counts: [u32; 8],
    /// +0x580, +0x584, +0x588 at the first packet, before anything is read
    then: [u32; 3],
    first: [u8; 64],
    number: Option<u16>,
    /// The endpoint of the speaker; without it the device of no class
    speaker: Option<u8>,
    asked: Instant,
    /// What the main loop does once the computer has its answer
    next: Option<Next>,
    descriptors: &'static [u8],
}
#[derive(Clone, Copy)]
enum Next {
    Leave,
    Connect(Option<u8>),
}

impl Probe {
    /// Lets a packet in, in the order of the stock firmware's code, which nothing calls there
    fn listen(&mut self) {
        USB_584.set(FLUSH);
        USB_584.clear(FLUSH);
        if self.way == Way::Dma {
            cache::drain();
            cache::invalidate(self.buffer.0.as_ptr(), PACKET);
            RUDC_EP12DMA.write(1 << 27);
            RUDC_EP12DMA.set(PACKET as u32);
            RUDC_EP12DA.write(bus_address(self.buffer.0.as_ptr()));
            RUDC_EP12DMA.set(TO_MEMORY);
            RUDC_IRQ_FLAG.write(DMA_DONE);
            RUDC_IRQ_ENABLE.set(DMA_DONE);
            RUDC_EP12DMA.set(START);
            USB_584.set(FOR_DMA);
        } else {
            RNEWEP_IF.write(RECEIVED);
            RNEWEP_IE.set(RECEIVED);
        }
        USB_580.set(ON);
    }
    fn stop(&mut self) {
        USB_580.clear(ON);
        USB_584.clear(FOR_DMA);
        RNEWEP_IE.write(0);
        RUDC_IRQ_ENABLE.clear(DMA_DONE);
        RUDC_EP12DMA.write(0);
        self.way = Way::Off;
    }
    fn start(&mut self, way: Way) {
        self.stop();
        (self.counts, self.then, self.first, self.number) = ([0; 8], [0; 3], [0; 64], None);
        self.way = way;
        if way != Way::Off {
            self.listen();
        }
    }
    fn watch(&mut self) {
        if self.way == Way::Off {
            return;
        }
        let (flags, dma) = (RNEWEP_IF.read(), RUDC_IRQ_FLAG.read());
        let length = USB_588.read() & LENGTH;
        self.counts[4] |= flags;
        self.counts[5] |= dma;
        self.counts[6] = self.counts[6].max(length);
        let mut d = [0; LENGTH as usize + 1];
        let n = match self.way {
            Way::Processor if flags & RECEIVED != 0 => {
                self.keep_registers();
                for word in d[..length as usize].chunks_mut(4) {
                    word.copy_from_slice(&USB_590.read().to_le_bytes()[..word.len()]);
                }
                length as usize
            }
            Way::Dma if dma & DMA_DONE != 0 => {
                self.keep_registers();
                cache::invalidate(self.buffer.0.as_ptr(), PACKET);
                for (word, from) in d.chunks_mut(4).zip(&self.buffer.0) {
                    // SAFETY: the DMA, which is done, has written it behind the compiler's back
                    word.copy_from_slice(&unsafe { (from as *const u32).read_volatile() }.to_le_bytes());
                }
                PACKET
            }
            _ => return,
        };
        self.look_at(&d[..n]);
        self.listen();
    }
    fn keep_registers(&mut self) {
        if self.counts[0] == 0 {
            self.then = [USB_580, USB_584, USB_588].map(|r| r.read());
        }
    }
    fn look_at(&mut self, d: &[u8]) {
        if self.counts[0] == 0 {
            let n = d.len().min(self.first.len());
            self.first[..n].copy_from_slice(&d[..n]);
        }
        self.counts[0] += 1;
        self.counts[1] += d.len() as u32;
        for s in d.as_chunks::<2>().0 {
            let loud = i16::from_le_bytes([s[0], s[1]]).unsigned_abs() as u32;
            self.counts[7] = self.counts[7].max(loud);
        }
        // A mark, the length, the number, then bytes that count up
        let counted = d.iter().enumerate().skip(4).all(|(i, b)| *b == i as u8);
        if d.len() >= 4 && d[0] == 0xA5 && d[1] as usize == d.len() && counted {
            let number = u16::from_le_bytes([d[2], d[3]]);
            self.counts[2] += 1;
            if let Some(before) = self.number.replace(number) {
                self.counts[3] += number.wrapping_sub(before).wrapping_sub(1) as u32;
            }
        }
    }
}

impl UsbClass<Bus> for Probe {
    /// 1: a register of the controller, by its offset. 2: the counters, the registers at the first packet, and its bytes
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        // `usb_device` has one setting for each endpoint, and room for 128 bytes
        if (r.request_type, r.request, r.value >> 8) == (RequestType::Standard, GET_DESCRIPTOR, 2) {
            let _ = x.accept_with_static(self.descriptors);
            return;
        }
        if r.request_type != RequestType::Vendor || r.recipient != Recipient::Device {
            return;
        }
        self.asked = Instant::now();
        let _ = match r.request {
            // To read the data would take them out of the queue
            1 if r.index % 4 == 0 && r.index < 0x600 && r.index != 0x590 => {
                x.accept_with(&RUDC_EP12DMA.step(r.index as usize / 4, 4).read().to_le_bytes())
            }
            2 => {
                let words = self.counts.iter().chain(&self.then).flat_map(|w| w.to_le_bytes());
                let d: Vec<u8> = words.chain(self.first).collect();
                x.accept_with(&d)
            }
            _ => x.reject(),
        };
    }
    /// 4: leave. 5: receive: 0 not, 1 by the processor, 2 by DMA. 6: connect again: 0 without a class, else as a speaker with
    /// this endpoint
    fn control_out(&mut self, x: ControlOut<Bus>) {
        let r = *x.request();
        if r.request_type != RequestType::Vendor || r.recipient != Recipient::Device {
            return;
        }
        self.asked = Instant::now();
        match (r.request, r.value) {
            (4, _) => self.next = Some(Next::Leave),
            (5, 0) => self.stop(),
            (5, 1) => self.start(Way::Processor),
            (5, 2) => self.start(Way::Dma),
            (6, 0) => self.next = Some(Next::Connect(None)),
            (6, n @ (1 | 3..=15)) => self.next = Some(Next::Connect(Some(n as u8))),
            _ => {
                let _ = x.reject();
                return;
            }
        }
        let _ = x.accept();
    }
}

/// The whole configuration. The interface that receives has number 4 in both: 0 to 3 are, in the stock firmware's webcam,
/// picture and microphone, whose settings the controller may look at.
fn descriptors(speaker: Option<u8>) -> &'static [u8] {
    let mut d = vec![9, 2, 0, 0, 5, 1, 0, 0xC0, 50];
    let interface = |d: &mut Vec<u8>, n: u8, setting: u8, ends: u8, class: u8, subclass: u8| {
        d.extend([9, 4, n, setting, ends, class, subclass, 0, 0]);
    };
    let [size, high] = (PACKET as u16).to_le_bytes();
    for n in 0..4 {
        match speaker {
            Some(_) if n == 2 => {
                interface(&mut d, 2, 0, 0, 1, 1);
                // Header, for interface 4; input from USB, 1 channel; output, a speaker
                d.extend([9, 0x24, 1, 0, 1, 30, 0, 1, 4]);
                d.extend([12, 0x24, 2, 1, 1, 1, 0, 1, 0, 0, 0, 0]);
                d.extend([9, 0x24, 3, 2, 1, 3, 0, 1, 0]);
            }
            _ => interface(&mut d, n, 0, 0, 0xFF, 0),
        }
    }
    if let Some(e) = speaker {
        interface(&mut d, 4, 0, 0, 1, 2);
        interface(&mut d, 4, 1, 1, 1, 2);
        // From terminal 1, PCM; one channel, 2 bytes, 16 bits, one rate
        d.extend([7, 0x24, 1, 1, 1, 1, 0]);
        let rate = RATE.to_le_bytes();
        d.extend([11, 0x24, 2, 1, 1, 2, 16, 1, rate[0], rate[1], rate[2]]);
        // Isochronous, adaptive
        d.extend([9, 5, e, 9, size, high, EACH_MS, 0, 0]);
        d.extend([7, 0x25, 1, 0, 0, 0, 0]);
    } else {
        interface(&mut d, 4, 0, 0, 0xFF, 0);
        for (e, setting) in CANDIDATES.into_iter().zip(1..) {
            interface(&mut d, 4, setting, 1, 0xFF, 0);
            d.extend([7, 5, e, 9, size, high, EACH_MS]);
        }
    }
    let length = (d.len() as u16).to_le_bytes();
    d[2..4].copy_from_slice(&length);
    d.leak()
}

/// One connection, until the computer asks for something else
fn serve(h: &mut H92, bus: UsbBusAllocator<Bus>, probe: &mut Probe) -> Next {
    probe.descriptors = descriptors(probe.speaker);
    let texts = StringDescriptors::default().product("H92 speaker probe");
    let builder = UsbDeviceBuilder::new(&bus, TEST_ID).strings(&[texts]).unwrap();
    let mut device = builder.max_packet_size_0(64).unwrap().self_powered(true).build();
    let mut end = None;
    if probe.speaker.is_some() {
        probe.start(Way::Processor);
    }
    loop {
        device.poll(&mut [probe]);
        probe.watch();
        if probe.asked.elapsed() > QUIET || h.keys.poll() == Some(Event::Pressed(Key::Power)) {
            return Next::Leave;
        }
        // The computer has its answer by then
        match (probe.next, end) {
            (Some(next), Some(end)) if Instant::now() > end => return next,
            (Some(_), None) => end = Some(Instant::now() + Micros::from_millis(100)),
            _ => {}
        }
    }
}

fn main(mut h: H92) {
    println!("USB speaker probe");
    // The DMA writes to the memory by itself
    h92::exec::before_leaving(disconnect);
    let mut probe = Probe {
        way: Way::Off,
        buffer: Box::new(Buffer([0; PACKET / 4])),
        counts: [0; 8],
        then: [0; 3],
        first: [0; 64],
        number: None,
        speaker: None,
        asked: Instant::now(),
        next: None,
        descriptors: &[],
    };
    let mut bus = h.usb.bus(Speed::High).unwrap();
    loop {
        let next = serve(&mut h, bus, &mut probe);
        probe.stop();
        let Next::Connect(speaker) = next else { leave_for_home() };
        disconnect();
        (probe.speaker, probe.next, probe.asked) = (speaker, None, Instant::now());
        // SAFETY: the bus of before is gone, with the only other user of the controller
        let token = unsafe { h92::chip::Peripherals::steal() }.usb;
        bus = UsbBusAllocator::new(Bus::new(token, Speed::High));
    }
}
