//! The first thing that runs from the flash, after the BootROM. It chooses between the programs that the flash holds, checks the
//! whole of the one chosen, puts it at address 0 and starts it. It is written once and never changes, writes nothing to the
//! flash, and depends on as little as it can: no interrupts, no variables, every wait ends.
//!
//! The program with the highest number starts. With the projector's key (left, top) held, the next one does. A program that is
//! not whole is passed over; with none left, the BootROM's USB mode comes, from which the flash can be repaired.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
mod stage {
    use core::arch::{asm, global_asm};
    use core::ptr::addr_of;
    use gpcv2247f::regs::adc::*;
    use gpcv2247f::regs::system::{KEY0, KEY1, R_SYSTEM_WATCHDOG_CTRL};
    use gpcv2247f::{cache, clock, regs, system};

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
        /// `H92F`
        mark: u32,
        number: u32,
        /// Offset in the flash, and bytes: multiples of 4
        source: u32,
        length: u32,
        crc: u32,
        /// CRC-32 of the words above
        own_crc: u32,
    }
    const WORDS: usize = core::mem::size_of::<Record>() / 4;
    const MARK: u32 = u32::from_le_bytes(*b"H92F");

    /// Filled by `image.py`, by their names in the ELF file: a record that needs no place of its own, and the offsets of those that
    /// have one, 0 for none.
    #[no_mangle]
    #[link_section = ".config"]
    static FIXED: [u32; WORDS] = [0; WORDS];
    #[no_mangle]
    #[link_section = ".config"]
    static SLOTS: [u32; 2] = [0; 2];

    const FLASH: u32 = 0xB000_0000;
    const FLASH_SIZE: u32 = 0x80_0000;
    /// The SDRAM under its own address; programs run in the copy at 0
    const RAM: u32 = 0x2000_0000;
    /// Room for a program: up to this one
    const PLACE: u32 = 0x30_0000;

    fn word(at: u32) -> u32 {
        // SAFETY: the callers give addresses in the flash's window, in the RAM below this program, or in it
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

    /// The record at this address, if it is one.
    fn record(crc: &Crc, at: u32) -> Option<Record> {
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
        let sound = r.mark == MARK && crc.of(at, 4 * (WORDS as u32 - 1)) == r.own_crc;
        let fits = (4..=PLACE).contains(&length) && source < FLASH_SIZE && length <= FLASH_SIZE - source;
        (sound && fits && (source | length) % 4 == 0).then_some(r)
    }

    /// Copies the program to its place, and tells whether it is whole there.
    fn load(crc: &Crc, r: &Record) -> bool {
        for i in (0..r.length).step_by(4) {
            if i % 0x1000 == 0 {
                system::feed_watchdog();
            }
            // SAFETY: below this program, where nothing is yet
            unsafe { ((RAM + i) as *mut u32).write_volatile(word(FLASH + r.source + i)) }
        }
        cache::drain();
        crc.of(RAM, r.length) == r.crc
    }

    /// For the rehearsal only: makes the copy of the stock firmware silent, whatever is opened in it. False if it is another program
    /// than the one known.
    #[cfg(feature = "rehearse")]
    fn silence() -> bool {
        /// Its place in the program, the word there, the new one (`soc/audio.md`, "To silence the stock firmware")
        const CHANGES: [(u32, u32, u32); 6] = [
            // The player of the keys' sounds, the music and the voices returns 0 without playing
            (0x6_5B0C, 0xE59F_0328, 0xE3A0_0000),
            (0x6_5B10, 0xEB00_0745, 0xEA00_0021),
            // The volume: 0 at the set-up, and 0 whatever is asked for
            (0x1_9320, 0xE3A0_1010, 0xE3A0_1000),
            (0x1_97DC, 0xE182_0000, 0xE1A0_0002),
            // The last stage is switched on neither at the set-up nor for a sound
            (0x1_9494, 0xE52D_E004, 0xE1A0_F00E),
            (0x1_9474, 0x1381_100F, 0xE1A0_0000),
        ];
        if CHANGES.iter().any(|c| word(RAM + c.0) != c.1) {
            return false;
        }
        for (at, _, new) in CHANGES {
            // SAFETY: in the copy that `load` has just made
            unsafe { ((RAM + at) as *mut u32).write_volatile(new) }
        }
        true
    }
    #[cfg(feature = "rehearse")]
    #[used]
    #[link_section = ".h92.sound"]
    static SOUND: [u8; 4] = *b"mute";

    /// Whether the projector's key is held: eight equal answers in a row, since the input rises through the values of other keys.
    /// Without an answer from the converter, no.
    fn key_held() -> bool {
        const DONE: u32 = 1 << 15;
        const ERRORS: u32 = 3 << 4;
        const START: u32 = 1 << 6;
        const LOOKS: u32 = 64;
        let look = || {
            R_ADC_MADC_CTRL.write(DONE | ERRORS);
            R_ADC_MADC_CTRL.write(START);
            let done = (0..100_000).any(|_| R_ADC_MADC_CTRL.any(DONE));
            let value = R_ADC_MADC_DATA.read() >> 4 & 0xFFF;
            R_ADC_MADC_CTRL.write(DONE);
            done && (1401..=1900).contains(&value)
        };
        // As the drivers do (`clock.rs`, `adc.rs`)
        clock::enable_peripherals();
        R_ADC_ASADC_CTRL.write(0);
        R_ADC_SETUP.write(1 << 15 | 1 << 10);
        R_ADC_SH_WAIT.write(0x807);
        R_ADC_USELINEIN.set(1);
        let mut row = 0;
        for _ in 0..LOOKS {
            row = if look() { row + 1 } else { 0 };
            if row == 8 {
                return true;
            }
            for _ in 0..10_000 {
                core::hint::spin_loop();
            }
        }
        false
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

    /// The BootROM's USB mode, as its own start comes to it when the flash holds no header (`0x3A76`). Its memory is untouched. The
    /// watchdog, which the header has started, must be off: nothing feeds it there.
    fn usb() -> ! {
        KEY0.write(0xA12B);
        KEY1.write(0x2495);
        R_SYSTEM_WATCHDOG_CTRL.write(5);
        cache_off();
        // SAFETY: the BootROM's own calls: its timer, then the mode; its stack is empty again
        unsafe {
            asm!(
                "ldr sp, =0xf8000f84",
                "ldr r0, =0xf00024c1",
                "mov lr, pc",
                "bx r0",
                "mov r0, #0x11",
                "mov r1, #0",
                "ldr r2, =0xf00037e7",
                "mov lr, pc",
                "bx r2",
                "2: b 2b",
                options(noreturn)
            )
        }
    }

    extern "C" fn main() -> ! {
        system::feed_watchdog();
        cache::enable();
        let crc = Crc::new();
        let slot = |n: usize| {
            // SAFETY: a static that `image.py` has changed behind the compiler's back
            let at = unsafe { addr_of!(SLOTS[n]).read_volatile() };
            (at != 0).then(|| FLASH + (at & (FLASH_SIZE - 4)))
        };
        let places = [Some(addr_of!(FIXED) as u32), slot(0), slot(1)];
        let mut all = places.map(|at| at.and_then(|at| record(&crc, at)));
        // Highest number first
        all.sort_unstable_by_key(|r| core::cmp::Reverse(r.map_or(0, |r| r.number + 1)));
        if key_held() && all[1].is_some() {
            all.swap(0, 1);
        }
        for r in all.iter().flatten() {
            let whole = load(&crc, r);
            #[cfg(feature = "rehearse")]
            let whole = whole && silence();
            if whole {
                start()
            }
        }
        usb()
    }

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo) -> ! {
        usb()
    }
}

/// On the computer there is nothing to run.
#[cfg(not(target_os = "none"))]
fn main() {}
