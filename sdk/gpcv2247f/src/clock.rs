//! The processor's clock, from which most peripherals take theirs (`soc/clocks-power.md`).
use crate::regs::system::*;

const CPU_144_MHZ: u32 = 0x1D;

/// Processor clock in Hz for a value of `R_SYSTEM_PLLEN`.
pub const fn hz_of(pllen: u32) -> u32 {
    ((pllen & 0x3F) * 18_000_000 + 54_000_000) / 4
}

/// Processor clock in Hz.
pub fn cpu_hz() -> u32 {
    hz_of(R_SYSTEM_PLLEN.read())
}

/// 144 MHz, the most that the data sheet allows. The BootROM has set it already when it starts an image.
pub fn set_144_mhz() {
    let settled = || {
        for _ in 0..1_000_000 {
            if R_SYSTEM_POWER_STATE.read() != 0 {
                break;
            }
        }
    };
    if R_SYSTEM_PLLEN.read() & 0x3F == CPU_144_MHZ {
        return;
    }
    settled();
    R_SYSTEM_PLLEN.modify(|v| v & !0x3F | CPU_144_MHZ);
    SYSTEM_1C.write(0x8008);
    settled();
}

/// Lets the clock into the peripherals, as the stock firmware does at start.
pub fn enable_peripherals() {
    R_SYSTEM_CLK_CTRL0.write(0x7FFF);
    R_SYSTEM_CLK_CTRL1.write(0xEFFF);
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_settings() {
        assert_eq!(super::hz_of(0x971D), 144_000_000);
        assert_eq!(super::hz_of(2), 22_500_000);
    }
}
