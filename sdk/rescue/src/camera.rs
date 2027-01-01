//! From the first instruction on; the flash, USB, the buttons and the cable.
use crate::picture;
use core::arch::global_asm;
use core::ptr::addr_of_mut;
use gpcv2247f::mem::{FLASH_SIZE, SDRAM_SIZE, TAIL};
use gpcv2247f::spifc::Spifc;
use gpcv2247f::time::{Instant, Micros};
use gpcv2247f::usb::{disconnect, large_data, Speed, Usb};
use gpcv2247f::{bootrom, display, dma, interrupt, regs, start, stock, system, time, Peripherals};
use rescue::{Board, Rescue};
use usb_device::class_prelude::*;
use usb_device::prelude::*;
use usb_link::load::{crc_of, Store};
use usb_link::wire::{is_for, Leave, CLASS};
use versions::{is_laid_out, Broken, Flash, Part};

/// For `tools/run_app.py`: the computer can end this program
#[used]
#[link_section = ".h92.link"]
static LINK: [u8; 4] = *b"link";

// Every fault leads to the BootROM's USB mode, the last resort. No interrupt is ever let in.
global_asm!(
    r#"
    .section .vectors, "ax"
    .arm
    .global _vectors
_vectors:
    b   _start
    b   _fault
    b   _fault
    b   _fault
    b   _fault
    b   _fault
    b   _fault
    b   _fault
_start:
    msr cpsr_c, #0xd3
    mov r0, #0xff000000     @ cache off while the memory is prepared
    mov r1, #0
    str r1, [r0]
    ldr sp, =__stack
    ldr r0, =__bss_start
    ldr r1, =__bss_end
    mov r2, #0
1:  cmp r0, r1
    strlo r2, [r0], #4
    blo 1b
    ldr r0, ={main}
    bx  r0
_fault:
    msr cpsr_c, #0xd3
    ldr sp, =__stack
    ldr r0, ={fault}
    bx  r0
    .ltorg
    "#,
    main = sym main,
    fault = sym fault,
);

/// The board's flash chip: no other is written
const CHIP: [u8; 3] = [0x85, 0x60, 0x17];
/// Without a cable, the time until it switches off
const ALONE: Micros = Micros::from_secs(60);

struct OwnFlash(Spifc);
impl OwnFlash {
    /// Each change asks anew what the flash is.
    fn change<T>(
        &mut self,
        part: Part,
        f: impl FnOnce(&mut gpcv2247f::spifc::Writer) -> Result<T, gpcv2247f::spifc::Error>,
    ) -> Result<T, Broken> {
        if !is_laid_out(self.contents()) {
            return Err(Broken);
        }
        let mut writer = self.0.writer(part.range(), CHIP, FLASH_SIZE).map_err(|_| Broken)?;
        f(&mut writer).map_err(|_| Broken)
    }
}
impl Flash for OwnFlash {
    fn contents(&self) -> &[u8] {
        // SAFETY: the size of the board's chip; what changes it borrows `self` for itself alone
        unsafe { self.0.window(FLASH_SIZE) }
    }
    fn reading(&self) {
        system::feed_watchdog();
    }
    fn erase(&mut self, part: Part, at: usize) -> Result<(), Broken> {
        self.change(part, |w| w.erase(part.range().start + at))
    }
    fn program(&mut self, part: Part, at: usize, data: &[u8]) -> Result<(), Broken> {
        self.change(part, |w| w.program(part.range().start + at, data))
    }
}

impl Board for OwnFlash {
    fn has_stock_disk(&self) -> bool {
        stock::is_there(crc_of)
    }
}

/// The room for what the computer sends: above this program (`link.x`)
const IMAGE: u32 = 0x20_0000;
const ROOM: usize = 0x50_0000;
const _: () = assert!(IMAGE as usize + ROOM + 4 * TAIL <= SDRAM_SIZE as usize);

struct Memory {
    size: usize,
}
impl Store for Memory {
    fn room(&self) -> usize {
        ROOM
    }
    fn begin(&mut self, size: usize) -> bool {
        self.size = size;
        // SAFETY: this memory is `Memory`'s alone, of which there is one
        unsafe { core::ptr::write_bytes(IMAGE as *mut u32, 0, size.next_multiple_of(16) / 4 + TAIL) };
        true
    }
    fn image(&mut self) -> &mut [u8] {
        // SAFETY: as in `begin`, which was called unless the size is 0
        unsafe { core::slice::from_raw_parts_mut(IMAGE as *mut u8, self.size) }
    }
}

/// An answer, until the next one: `usb_device` keeps short ones only
static mut ANSWER: [u8; 4096] = [0; 4096];

struct Class {
    interface: InterfaceNumber,
    rescue: Rescue<OwnFlash, Memory>,
    asked: Instant,
}
impl UsbClass<Usb> for Class {
    fn get_configuration_descriptors(&self, w: &mut DescriptorWriter) -> usb_device::Result<()> {
        let [class, subclass, protocol] = CLASS;
        w.interface(self.interface, class, subclass, protocol)
    }
    fn control_in(&mut self, x: ControlIn<Usb>) {
        let r = *x.request();
        if !is_for(&r, self.interface.into()) {
            return;
        }
        self.asked = Instant::now();
        let most = r.length as usize;
        // SAFETY: the answer before has gone, or was given up: the computer asks again. The borrow ends with this function
        let answer = unsafe { &mut *addr_of_mut!(ANSWER) };
        let n = answer
            .get_mut(..most)
            .and_then(|a| self.rescue.give(r.request, r.value, a));
        let _ = match n {
            // `usb_device` copies those
            Some(n @ ..=128) => x.accept_with(&answer[..n]),
            // SAFETY: nobody writes it before the next request
            Some(n) => x.accept_with_static(unsafe { core::slice::from_raw_parts(addr_of_mut!(ANSWER).cast(), n) }),
            None => x.reject(),
        };
    }
    fn control_out(&mut self, x: ControlOut<Usb>) {
        let r = *x.request();
        if !is_for(&r, self.interface.into()) {
            return;
        }
        self.asked = Instant::now();
        let taken = match r.length {
            0 => large_data(|d| self.rescue.take(r.request, r.value, d)),
            _ => self.rescue.take(r.request, r.value, x.data()),
        };
        let _ = if taken { x.accept() } else { x.reject() };
        // It may have taken long
        self.asked = Instant::now();
    }
}

extern "C" fn main() -> ! {
    system::feed_watchdog();
    start::prepare();
    time::start();
    // The computer must see that what ran before has gone
    disconnect();
    // SAFETY: once, at the start; `steal` later for USB alone, whose driver of before is gone by then
    let p = unsafe { Peripherals::steal() };
    let mut spifc = Spifc::new(p.spifc);
    let chip = spifc.id().unwrap_or_default();
    let mut rescue = Some(Rescue::new(OwnFlash(spifc), chip, Memory { size: 0 }));
    let mut screen = Some((p.display, p.pins));
    let mut buttons = Buttons::new();
    // Once for each time that the cable goes in
    loop {
        // SAFETY: see above
        let bus = UsbBusAllocator::new(Usb::new(unsafe { Peripherals::steal() }.usb, Speed::Full));
        let Some(rescue_now) = rescue.take() else { fault() };
        let mut class = Class {
            interface: bus.interface(),
            rescue: rescue_now,
            asked: Instant::now(),
        };
        // The values are within what `usb_device` allows
        let texts = StringDescriptors::default()
            .manufacturer("H92 SDK")
            .product("H92 rescue")
            .serial_number("H92");
        let Ok(builder) = UsbDeviceBuilder::new(&bus, UsbVidPid(0x1209, 0x0001)).strings(&[texts]) else {
            fault()
        };
        let Ok(builder) = builder.max_packet_size_0(64) else {
            fault()
        };
        let mut device = builder.self_powered(true).build();
        let begun = Instant::now();
        let mut cable = Cable::new();
        loop {
            system::feed_watchdog();
            device.poll(&mut [&mut class]);
            class.rescue.step();
            let quiet = class.asked.elapsed().as_millis();
            if let Some(entry) = class.rescue.load.due(quiet) {
                run(entry, class.rescue.load.store.size)
            }
            if class.rescue.to_disk(quiet) {
                stop_all();
                // SAFETY: all is still; the flash was looked at when the computer asked
                unsafe { stock::start() }
            }
            match class.rescue.leave(quiet) {
                Some(Leave::DownloadMode) => download_mode(),
                Some(Leave::Off) => leave_bus_and(system::power_off),
                Some(_) => leave_bus_and(system::restart),
                None => {}
            }
            // USB first: what goes wrong with the screen comes after
            let ready = device.state() == UsbDeviceState::Configured || begun.elapsed() > Micros::from_secs(1);
            if let Some((display, pins)) = screen.take_if(|_| ready) {
                picture::show(display, &pins);
            }
            let pressed = buttons.pressed();
            let alone = cable.out_for() > ALONE;
            if !class.rescue.is_writing() {
                if pressed == Some(Pressed::Long) {
                    download_mode()
                }
                if pressed.is_some() || alone {
                    // With a computer on the cable this is a restart
                    leave_bus_and(system::power_off)
                }
            }
            if cable.is_back() {
                break;
            }
        }
        disconnect();
        rescue = Some(class.rescue);
    }
}

struct Cable {
    /// Since when there is none
    out: Option<Instant>,
}
impl Cable {
    fn new() -> Cable {
        Cable { out: None }
    }
    fn out_for(&mut self) -> Micros {
        if system::external_power() {
            return Micros(0);
        }
        self.out.get_or_insert_with(Instant::now).elapsed()
    }
    /// It was out, longer than a bad contact, and is in again.
    fn is_back(&mut self) -> bool {
        let back = system::external_power() && self.out.is_some_and(|o| o.elapsed() > Micros::from_millis(100));
        if system::external_power() {
            self.out = None;
        }
        back
    }
}

/// The power button
struct Buttons {
    /// It was up: it may be held from the start
    armed: bool,
    down: Option<Instant>,
}
#[derive(PartialEq)]
enum Pressed {
    /// And let go
    Short,
    Long,
}
impl Buttons {
    fn new() -> Buttons {
        Buttons {
            armed: false,
            down: None,
        }
    }
    fn pressed(&mut self) -> Option<Pressed> {
        if !system::power_button() {
            self.armed = true;
            let down = self.down.take()?.elapsed();
            return (down > Micros::from_millis(50)).then_some(Pressed::Short);
        }
        let down = self.armed.then(|| *self.down.get_or_insert_with(Instant::now))?;
        (down.elapsed() > Micros::from_secs(3)).then_some(Pressed::Long)
    }
}

/// Nothing works beside the processor any more, and the computer sees no camera.
fn stop_all() {
    disconnect();
    display::finish();
    dma::reset_all();
    time::stop_all();
    interrupt::mask_all();
    system::feed_watchdog();
}
fn run(entry: u32, size: usize) -> ! {
    stop_all();
    // SAFETY: all is still; the image is above address 0, with room behind it
    unsafe { start::jump(IMAGE as *mut u32, size.next_multiple_of(16) as u32, entry) }
}
fn download_mode() -> ! {
    stop_all();
    // The light of the screen
    regs::gpio::R_IOA_O_DATA.step(2, regs::gpio::PORT_STRIDE).clear(1 << 5);
    bootrom::usb_mode()
}
fn leave_bus_and(then: fn() -> !) -> ! {
    disconnect();
    then()
}
/// Not a restart: what has gone wrong here would hide the BootROM's mode from the first stage.
extern "C" fn fault() -> ! {
    bootrom::usb_mode()
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    fault()
}
