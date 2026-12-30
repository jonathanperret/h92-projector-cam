//! Looks at the USB controller from the computer (`tools/usb_probe.py`): reads and writes registers by control requests,
//! and echoes on two pairs of bulk endpoints, one packet at a time. It goes back to the stock firmware's disk by itself
//! when asked, or after `QUIET` without a request, so that nobody needs to be at the camera.
#![no_std]
#![no_main]
use h92::prelude::*;
use h92::usb::usb_device::class_prelude::*;
use h92::usb::usb_device::control::{Recipient, RequestType};
use h92::usb::usb_device::prelude::*;
use h92::usb::{restart_to_loader, Bus, Speed, TEST_ID};

h92::entry!(main);
h92::about!("USB probe");

const QUIET: Micros = Micros::from_secs(20);

struct Probe<'a> {
    interface: InterfaceNumber,
    ins: [EndpointIn<'a, Bus>; 2],
    outs: [EndpointOut<'a, Bus>; 1],
    /// Packets sent, taken; bytes of the last one
    sent: [u32; 2],
    taken: [u32; 2],
    asked: Instant,
    leave: bool,
}
impl UsbClass<Bus> for Probe<'_> {
    fn get_configuration_descriptors(&self, w: &mut DescriptorWriter) -> h92::usb::usb_device::Result<()> {
        w.interface(self.interface, 0xFF, 0, 0)?;
        self.ins.iter().try_for_each(|e| w.endpoint(e))?;
        self.outs.iter().try_for_each(|e| w.endpoint(e))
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
                let n = self.sent.iter().chain(&self.taken);
                b.chunks_mut(4)
                    .zip(n)
                    .for_each(|(b, n)| b.copy_from_slice(&n.to_le_bytes()));
                x.accept_with(&b)
            }
            _ => x.reject(),
        };
    }
    /// 1: writes a word. 3: sends the bytes on endpoint `value` of `ins`. 4: back to the disk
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
            (3, _) if r.value < 2 && self.ins[r.value as usize].write(x.data()).is_ok() => x.accept(),
            (4, _) => {
                self.leave = true;
                x.accept()
            }
            _ => x.reject(),
        };
    }
    fn endpoint_in_complete(&mut self, e: EndpointAddress) {
        for (end, n) in self.ins.iter().zip(&mut self.sent) {
            *n += (end.address() == e) as u32;
        }
    }
    fn endpoint_out(&mut self, _: EndpointAddress) {
        let mut b = [0; 64];
        if let Ok(n) = self.outs[0].read(&mut b) {
            self.taken = [self.taken[0] + 1, n as u32];
        }
    }
}

fn main(mut h: H92) {
    let bus = h.usb.bus(Speed::Full).unwrap();
    let mut probe = Probe {
        interface: bus.interface(),
        ins: [bus.bulk(64), bus.interrupt(8, 10)],
        outs: [bus.bulk(64)],
        sent: [0; 2],
        taken: [0; 2],
        asked: Instant::now(),
        leave: false,
    };
    let texts = StringDescriptors::default().product("H92 probe");
    let builder = UsbDeviceBuilder::new(&bus, TEST_ID).strings(&[texts]).unwrap();
    let mut device = builder.max_packet_size_0(64).unwrap().build();
    while !probe.leave && probe.asked.elapsed() < QUIET {
        device.poll(&mut [&mut probe]);
    }
    // The computer has its answer by then
    let end = Instant::now();
    while end.elapsed() < Micros::from_millis(100) {
        device.poll(&mut [&mut probe]);
    }
    restart_to_loader()
}
