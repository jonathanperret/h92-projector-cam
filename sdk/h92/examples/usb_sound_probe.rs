//! Looks at endpoint 7, isochronous and meant for sound, from the computer (`tools/usb_sound_probe.py`): does it exist,
//! and how does it cut packets? It sends numbered bytes and never uses the microphone. It goes back to the stock
//! firmware's disk by itself when asked, or after `H92_QUIET` without a request.
#![no_std]
#![no_main]
use h92::chip::mem::bus_address;
use h92::chip::reg::Reg;
use h92::chip::regs::usb::{RDLCIF_UDLC, REP7CTL, RUDC_EP7DMA};
use h92::prelude::*;
use h92::usb::usb_device::class_prelude::*;
use h92::usb::usb_device::control::{Recipient, RequestType};
use h92::usb::usb_device::descriptor::descriptor_type::{ENDPOINT, INTERFACE};
use h92::usb::usb_device::prelude::*;
use h92::usb::{restart_to_loader, Bus, Speed, TEST_ID};

h92::entry!(main);
h92::about!("USB sound probe");

/// In ms. A test writes a shorter one here, by this name in the ELF file's table of symbols.
#[no_mangle]
static H92_QUIET: u32 = 20_000;
fn quiet() -> Micros {
    // SAFETY: a static. Volatile, as the compiler does not know that it is changed
    Micros::from_millis(unsafe { core::ptr::addr_of!(H92_QUIET).read_volatile() }.into())
}
/// Those that carry the endpoint, of interface 3: the maker's software kit has it in setting 5
const SETTINGS: [u8; 2] = [1, 5];
const SIZE: usize = 256;
/// Lengths of the packets of a stream, in turn
const LENGTHS: [usize; 4] = [44, 46, 44, 128];
// Flags of rDLCIF_UDLC: a packet sent, DMA done
const SENT: u32 = 1 << 23;
const DMA_SENT: u32 = 1 << 25;
// rUDC_EP7DMA
const START: u32 = 1 << 31;
const EMPTY: u32 = 1 << 30;
const DMA_BYTES: usize = 2048;

#[repr(C, align(16))]
struct Numbers([u32; DMA_BYTES / 4]);

struct Probe<'a> {
    interfaces: [InterfaceNumber; 4],
    sound: EndpointIn<'a, Bus>,
    numbers: Box<Numbers>,
    /// A stream of packets goes on
    streaming: bool,
    /// Packets given to the controller; its two flags; what the DMA has left
    given: u32,
    sent: u32,
    dma_sent: u32,
    began: Instant,
    /// Milliseconds from the start to the last flag
    last: u32,
    asked: Instant,
    leave: bool,
}

impl Probe<'_> {
    /// The next packet of the stream: a mark, its length, its number, then bytes that count up
    fn feed(&mut self) {
        if !self.streaming {
            return;
        }
        let n = LENGTHS[self.given as usize % LENGTHS.len()];
        let mut d: [u8; SIZE] = core::array::from_fn(|i| i as u8);
        (d[0], d[1]) = (0xA5, n as u8);
        d[2..4].copy_from_slice(&(self.given as u16).to_le_bytes());
        self.given += self.sound.write(&d[..n]).is_ok() as u32;
    }
    fn start(&mut self) {
        (self.given, self.sent, self.dma_sent, self.last) = (0, 0, 0, 0);
        self.began = Instant::now();
    }
    /// In the order of the stock firmware's code
    fn send_by_dma(&mut self, bytes: usize) {
        self.start();
        for on in [true, false] {
            REP7CTL.modify(|v| if on { v | 1 << 7 } else { v & !(1 << 7) });
        }
        RUDC_EP7DMA.write(0);
        RUDC_EP7DMA.set(EMPTY);
        // If it never ends, the registers tell
        let _ = RUDC_EP7DMA.wait_clear(EMPTY, Micros(1000));
        REP7CTL.set(9);
        h92::chip::cache::drain();
        address_register().write(bus_address(self.numbers.0.as_ptr()));
        RUDC_EP7DMA.set(bytes as u32);
        RUDC_EP7DMA.set(START);
        RDLCIF_UDLC.write(SENT | DMA_SENT);
    }
    /// The flags of the DMA test, which the driver does not know of
    fn watch(&mut self) {
        let up = RDLCIF_UDLC.read() & (SENT | DMA_SENT);
        if !self.streaming && up != 0 {
            RDLCIF_UDLC.write(up);
            self.sent += (up & SENT != 0) as u32;
            self.dma_sent += (up & DMA_SENT != 0) as u32;
            self.last = self.began.elapsed().as_millis() as u32;
        }
    }
}
fn address_register() -> Reg {
    RUDC_EP7DMA.step(1, 4)
}

impl UsbClass<Bus> for Probe<'_> {
    fn get_configuration_descriptors(&self, w: &mut DescriptorWriter) -> h92::usb::usb_device::Result<()> {
        for i in self.interfaces {
            w.interface(i, 0xFF, 0, 0)?;
        }
        // By hand: `usb_device` has one setting for each endpoint
        for setting in SETTINGS {
            w.write(INTERFACE, &[self.interfaces[3].into(), setting, 1, 0xFF, 0, 0, 0])?;
            let size = SIZE.to_le_bytes();
            w.write(ENDPOINT, &[self.sound.address().into(), 5, size[0], size[1], 1])?;
        }
        Ok(())
    }
    /// 1: a word at the address in value (high half) and index. 2: the counters
    fn control_in(&mut self, x: ControlIn<Bus>) {
        let r = *x.request();
        if r.request_type != RequestType::Vendor || r.recipient != Recipient::Device {
            return;
        }
        self.asked = Instant::now();
        let at = (r.value as u32) << 16 | r.index as u32;
        let _ = match r.request {
            // The computer names registers and memory of the chip only
            1 if at % 4 == 0 => x.accept_with(&unsafe { (at as *const u32).read_volatile() }.to_le_bytes()),
            2 => {
                let mut b = [0; 16];
                let n = [self.given, self.sent, self.dma_sent, self.last];
                b.chunks_mut(4)
                    .zip(n)
                    .for_each(|(b, n)| b.copy_from_slice(&n.to_le_bytes()));
                x.accept_with(&b)
            }
            _ => x.reject(),
        };
    }
    /// 1: writes a word. 4: back to the disk. 5: a stream of packets, on or off. 6: so many bytes by DMA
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
                self.streaming = r.value != 0;
                if self.streaming {
                    self.start();
                    self.feed();
                }
                x.accept()
            }
            (6, _) if (4..=DMA_BYTES as u16).contains(&r.value) && !self.streaming => {
                self.send_by_dma(r.value as usize);
                x.accept()
            }
            _ => x.reject(),
        };
    }
    fn endpoint_in_complete(&mut self, e: EndpointAddress) {
        if e == self.sound.address() {
            self.sent += 1;
            self.last = self.began.elapsed().as_millis() as u32;
            self.feed();
        }
    }
}

fn main(mut h: H92) {
    let bus = h.usb.bus(Speed::Full).unwrap();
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
        streaming: false,
        given: 0,
        sent: 0,
        dma_sent: 0,
        began: Instant::now(),
        last: 0,
        asked: Instant::now(),
        leave: false,
    };
    let texts = StringDescriptors::default().product("H92 sound probe");
    let builder = UsbDeviceBuilder::new(&bus, TEST_ID).strings(&[texts]).unwrap();
    let mut device = builder.max_packet_size_0(64).unwrap().build();
    while !probe.leave && probe.asked.elapsed() < quiet() {
        device.poll(&mut [&mut probe]);
        probe.watch();
    }
    // The computer has its answer by then
    let end = Instant::now();
    while end.elapsed() < Micros::from_millis(100) {
        device.poll(&mut [&mut probe]);
    }
    restart_to_loader()
}
