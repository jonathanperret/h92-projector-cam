//! The first thing that runs from the flash, after the BootROM. The flash holds two versions of our firmware; it chooses one, checks
//! the whole of it, puts it at address 0 and starts it. It is written once and never changes, writes nothing to the
//! flash, and depends on as little as it can: no interrupts, no variables, every wait ends.
//!
//! The program with the highest number starts. With the projector's button (left, top) held, the next one does. A program that is
//! not whole is passed over.
//!
//! **To repair the flash** there is the rescue program (`../../rescue`), in a place of its own that no update writes. It starts when the
//! check mark (right, bottom) is held with a cable in, before anything else is looked at, and when no version is whole. If it is
//! damaged itself, the BootROM's USB mode comes.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
mod stage {
    use core::arch::{asm, global_asm};
    use core::ptr::addr_of;
    use gpcv2247f::regs::adc::*;
    use gpcv2247f::regs::timer::*;
    use gpcv2247f::{bootrom, cache, clock, regs, system};

    global_asm!(
        r#"
    .section .start, "ax"
    .arm
    .global _start
_start:
    msr cpsr_c, #0xd3
    ldr sp, =__stack
    b   {main}
    .ltorg
        "#,
        main = sym main,
    );

    /// Where a program is in the flash. `image.py` makes it.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Record {
        /// `H92F`, or `H92R` for the rescue program
        mark: u32,
        number: u32,
        /// Where the program is ([`place`]), and bytes: multiples of 4
        source: u32,
        length: u32,
        crc: u32,
        /// CRC-32 of the words above
        own_crc: u32,
    }
    const WORDS: usize = core::mem::size_of::<Record>() / 4;
    const VERSION: u32 = u32::from_le_bytes(*b"H92F");
    const RESCUE: u32 = u32::from_le_bytes(*b"H92R");

    /// By this our firmware knows a flash that is laid out for it (`../../firmware/src/flash.rs`)
    #[used]
    #[link_section = ".config"]
    static NAME: [u8; 16] = *b"H92 first stage\0";

    /// Where the records of the two versions and of the rescue program are ([`place`]), 0 for none. Filled by `image.py`, by this name
    /// in the ELF file.
    #[no_mangle]
    #[link_section = ".config"]
    static RECORDS: [u32; 3] = [0; 3];

    const FLASH: u32 = 0xB000_0000;
    const FLASH_SIZE: u32 = 0x80_0000;
    /// The SDRAM under its own address; programs run in the copy at 0
    const RAM: u32 = 0x2000_0000;
    /// Room for a program: up to this one
    const PLACE: u32 = 0x30_0000;

    /// The address of a record or a program: `image.py` gives its offset in the flash.
    #[cfg(not(feature = "rehearse"))]
    fn place(at: u32) -> Option<u32> {
        (at < FLASH_SIZE).then_some(FLASH + at)
    }
    /// In a rehearsal it is the address itself, in the flash or in the RAM above this program.
    #[cfg(feature = "rehearse")]
    fn place(at: u32) -> Option<u32> {
        const RAM_SIZE: u32 = 0x80_0000;
        let ours = RAM + PLACE + 0x1000..RAM + RAM_SIZE;
        (ours.contains(&at) || (FLASH..FLASH + FLASH_SIZE).contains(&at)).then_some(at)
    }

    fn word(at: u32) -> u32 {
        // SAFETY: the callers give addresses in the flash's window or in the RAM
        unsafe { (at as *const u32).read_volatile() }
    }

    struct Crc([u32; 256]);
    impl Crc {
        fn new() -> Crc {
            Crc(core::array::from_fn(|i| {
                (0..8).fold(i as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 })
            }))
        }
        /// CRC-32 as of zlib, of the words from `at` on.
        fn of(&self, at: u32, length: u32) -> u32 {
            let mut crc = !0;
            for i in (0..length).step_by(4) {
                if i % 0x1000 == 0 {
                    system::feed_watchdog();
                }
                crc ^= word(at + i);
                for _ in 0..4 {
                    crc = crc >> 8 ^ self.0[crc as usize & 0xFF];
                }
            }
            !crc
        }
    }

    /// The record of this number in [`RECORDS`], if it is one with this mark.
    fn record(crc: &Crc, n: usize, wanted: u32) -> Option<Record> {
        // SAFETY: a static that `image.py` has changed behind the compiler's back
        let at = unsafe { addr_of!(RECORDS[n]).read_volatile() };
        if at == 0 || at % 4 != 0 {
            return None;
        }
        let at = place(at)?;
        let w: [u32; WORDS] = core::array::from_fn(|i| word(at + 4 * i as u32));
        let [mark, number, source, length, program, own_crc] = w;
        let r = Record {
            mark,
            number,
            source,
            length,
            crc: program,
            own_crc,
        };
        let sound = r.mark == wanted && crc.of(at, 4 * (WORDS as u32 - 1)) == r.own_crc;
        let fits =
            || (4..=PLACE).contains(&length) && place(source).is_some() && place(source + (length - 1)).is_some();
        (sound && (source | length) % 4 == 0 && source < u32::MAX - PLACE && fits()).then_some(r)
    }

    /// Copies the program to its place, and tells whether it is whole there.
    fn load(crc: &Crc, r: &Record) -> bool {
        let Some(from) = place(r.source) else { return false };
        for i in (0..r.length).step_by(4) {
            if i % 0x1000 == 0 {
                system::feed_watchdog();
            }
            // SAFETY: below this program, where nothing is yet
            unsafe { ((RAM + i) as *mut u32).write_volatile(word(from + i)) }
        }
        cache::drain();
        crc.of(RAM, r.length) == r.crc
    }

    /// What the converter gives for the buttons, one input for all (`docs/hardware/camera/buttons.md`)
    const PROJECTOR: core::ops::RangeInclusive<u32> = 1401..=1900;
    const CHECK_MARK: core::ops::RangeInclusive<u32> = 2901..=3400;

    /// What the input of the buttons and the battery reads, once it is at rest: it rises to a button's value through those of
    /// others, and from 0 after a reset, for some 10 to 30 ms. So 16 answers in a row, 1 ms apart, must be near the first of
    /// them. 0 if it does not settle, or if the converter does not answer: then no button counts.
    fn button() -> u32 {
        const DONE: u32 = 1 << 15;
        const ERRORS: u32 = 3 << 4;
        const START: u32 = 1 << 6;
        const LOOKS: u32 = 100;
        const EQUAL: u32 = 24;
        let look = || {
            R_ADC_MADC_CTRL.write(DONE | ERRORS);
            R_ADC_MADC_CTRL.write(START);
            let done = (0..100_000).any(|_| R_ADC_MADC_CTRL.any(DONE));
            let value = R_ADC_MADC_DATA.read() >> 4 & 0xFFF;
            R_ADC_MADC_CTRL.write(DONE);
            done.then_some(value)
        };
        // As the drivers do (`clock.rs`, `adc.rs`)
        clock::enable_peripherals();
        R_ADC_ASADC_CTRL.write(0);
        R_ADC_SETUP.write(1 << 15 | 1 << 10);
        R_ADC_SH_WAIT.write(0x807);
        R_ADC_USELINEIN.set(1);
        let (mut first, mut row) = (0, 0);
        for _ in 0..LOOKS {
            let Some(value) = look() else { return 0 };
            if row > 0 && value.abs_diff(first) <= EQUAL {
                row += 1;
            } else {
                (first, row) = (value, 1);
            }
            // Nothing connected to the converter yet reads as nearly 0
            if row >= 16 && value > 100 {
                return value;
            }
            wait_1_ms();
        }
        0
    }

    /// By timer 0. An empty loop would not do: the compiler leaves it out.
    fn wait_1_ms() {
        /// The CPU's clock / 256, always gated on, run; no interrupt
        const RUN: u32 = 0x2061;
        const COUNTS: u32 = 144_000_000 / 256 / 1000;
        R_TIMERA_CTRL.write(1 << 15);
        R_TIMERA_PRELOAD.write(0);
        R_TIMERA_CTRL.write(RUN);
        // It ends without the timer too
        let _ = (0..100_000).any(|_| R_TIMERA_UPCOUNT.read() & 0xFFFF >= COUNTS);
        R_TIMERA_CTRL.write(1 << 15);
    }

    /// The cache as after the power-on: off.
    fn cache_off() {
        cache::drain();
        regs::cache::R_CACHE_CTRL.write(0);
    }

    /// Starts what is at address 0, as the BootROM does.
    fn start() -> ! {
        system::feed_watchdog();
        cache_off();
        // SAFETY: a whole program is there
        unsafe { asm!("bx {}", in(reg) 0, options(noreturn)) }
    }

    extern "C" fn main() -> ! {
        system::feed_watchdog();
        cache::enable();
        let button = button();
        let crc = Crc::new();
        // Before anything of the versions is looked at: this must work whatever they are
        if CHECK_MARK.contains(&button) && system::external_power() {
            repair(&crc)
        }
        let mut all = [0, 1].map(|n| record(&crc, n, VERSION));
        // Highest number first
        all.sort_unstable_by_key(|r| core::cmp::Reverse(r.map_or(0, |r| r.number.saturating_add(1))));
        if PROJECTOR.contains(&button) && all[1].is_some() {
            all.swap(0, 1);
        }
        for r in all.iter().flatten() {
            if load(&crc, r) {
                start()
            }
        }
        repair(&crc)
    }

    /// The rescue program, or the BootROM's USB mode if that is not whole.
    fn repair(crc: &Crc) -> ! {
        if record(crc, 2, RESCUE).is_some_and(|r| load(crc, &r)) {
            start()
        }
        bootrom::usb_mode()
    }

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo) -> ! {
        bootrom::usb_mode()
    }
}

/// On the computer there is nothing to run.
#[cfg(not(target_os = "none"))]
fn main() {}
