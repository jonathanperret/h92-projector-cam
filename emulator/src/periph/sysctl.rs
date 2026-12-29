//! 0xD0000000 clocks and power, 0xD0200000 SDRAM controller, 0xC0000000 pins.
use crate::log::Model;

pub struct SysCtl {
    pll: u32,
    /// Bits 0-2 of +0x68, the power inputs: 0 the power key, 2 the charger or USB (inferred)
    pub power: u32,
}

impl Default for SysCtl {
    fn default() -> Self {
        // Bit 0, the power key, is held at power-on. When it is not, the firmware goes to standby (seen in a run).
        SysCtl { pll: 0, power: 1 }
    }
}

type R = Option<(u32, Model)>;

impl SysCtl {
    /// Read in the BootROM (0x24D4) and the firmware (0x987DC): (18 MHz * n + 54 MHz) / 4, n = +0x5C bits 5-0.
    pub fn cpu_hz(&self) -> u64 {
        ((self.pll & 0x3f) as u64 * 18_000_000 + 54_000_000) / 4
    }
    pub fn read(&self, o: u32, _old: u32) -> R {
        match o {
            // The code waits for "not 0" around clock changes (BootROM 0x3B70, firmware 0x15DF4). 2 on the camera, with
            // the firmware running (seen). There, +0x5C also has bit 15 set, which nothing here explains.
            0x3c => Some((2, Model::Modelled)),
            0x5c => Some((self.pll, Model::Modelled)),
            0x68 => Some((self.power, Model::Guess)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x5c => {
                self.pll = v;
                Model::Modelled
            }
            _ => Model::Unmodelled,
        }
    }
}

/// +0x304 and +0x380: bit 0 starts something and falls when it is over (read, BootROM 0x3C30 and 0x3C46).
pub fn sdram_read(o: u32, old: u32) -> R {
    matches!(o, 0x304 | 0x380).then_some((old & !1, Model::Modelled))
}
pub fn sdram_write(o: u32) -> Model {
    if matches!(o, 0x304 | 0x380) {
        Model::Modelled
    } else {
        Model::Unmodelled
    }
}

/// +0x140 holds the startup pins (read, BootROM 0x39FC); all 0 in the camera's own SRAM dump, at 0xF80001EC (seen).
pub fn gpio_read(o: u32, _old: u32) -> R {
    (o == 0x140).then_some((0, Model::Modelled))
}
