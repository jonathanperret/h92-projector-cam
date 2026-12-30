//! Pins (`soc/gpio.md`). A pin is known by its number, 16 x port + bit, and used as `embedded-hal`'s output or input.
use crate::peripherals::Pins;
use crate::reg::Reg;
use crate::regs::gpio::*;
use core::convert::Infallible;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin, StatefulOutputPin};

fn port(first: Reg, pin: u8) -> (Reg, u32) {
    (first.step(pin as usize >> 4, PORT_STRIDE), 1 << (pin & 15))
}
fn put(first: Reg, pin: u8, on: bool) {
    let (reg, bit) = port(first, pin);
    critical_section::with(|_| reg.modify(|v| if on { v | bit } else { v & !bit }))
}

/// The number of a pin of ports A to D: `number('C', 5)` is IOC5.
pub const fn number(port: char, bit: u8) -> u8 {
    assert!(port as u32 >= 'A' as u32 && port as u32 <= 'D' as u32 && bit < 16);
    (port as u8 - b'A') * 16 + bit
}

impl Pins {
    /// Takes pin `number` as an output at `level`.
    ///
    /// # Safety
    /// Nothing else may use the pin, and driving it must do no harm to what the board has there.
    pub unsafe fn output(&self, number: u8, level: bool) -> Output {
        put(R_IOA_O_DATA, number, level);
        put(R_IOA_ATT, number, true);
        put(R_IOA_DIR, number, true);
        Output { number }
    }
    /// Takes pin `number` as an input, as the stock firmware does for buttons: most likely with a pull-up.
    ///
    /// # Safety
    /// Nothing else may use the pin.
    pub unsafe fn input(&self, number: u8) -> Input {
        put(R_IOA_ATT, number, false);
        put(R_IOA_DIR, number, false);
        put(R_IOA_O_DATA, number, true);
        Input { number }
    }
    /// Leaves pin `number` to the peripheral that `R_FUNPOS0` or `1` gives it to: `floating` for one that the peripheral
    /// alone drives, otherwise as an input with, most likely, a pull-up.
    ///
    /// # Safety
    /// Nothing else may use the pin.
    pub unsafe fn peripheral(&self, number: u8, floating: bool) {
        put(R_IOA_DIR, number, false);
        put(R_IOA_ATT, number, floating);
        if !floating {
            put(R_IOA_O_DATA, number, true);
        }
    }
}

/// A pin that the program drives.
#[derive(Debug)]
pub struct Output {
    number: u8,
}
impl Output {
    pub fn set(&mut self, high: bool) {
        put(R_IOA_O_DATA, self.number, high)
    }
    /// What the program last asked for.
    pub fn is_set(&self) -> bool {
        let (reg, bit) = port(R_IOA_O_DATA, self.number);
        reg.any(bit)
    }
}
impl ErrorType for Output {
    type Error = Infallible;
}
impl OutputPin for Output {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.set(false);
        Ok(())
    }
    fn set_high(&mut self) -> Result<(), Infallible> {
        self.set(true);
        Ok(())
    }
}
impl StatefulOutputPin for Output {
    fn is_set_high(&mut self) -> Result<bool, Infallible> {
        Ok(self.is_set())
    }
    fn is_set_low(&mut self) -> Result<bool, Infallible> {
        Ok(!self.is_set())
    }
}

/// A pin that the program reads.
#[derive(Debug)]
pub struct Input {
    number: u8,
}
impl Input {
    pub fn is_high_now(&self) -> bool {
        let (reg, bit) = port(R_IOA_I_DATA, self.number);
        reg.any(bit)
    }
}
impl ErrorType for Input {
    type Error = Infallible;
}
impl InputPin for Input {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(self.is_high_now())
    }
    fn is_low(&mut self) -> Result<bool, Infallible> {
        Ok(!self.is_high_now())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers() {
        assert_eq!(super::number('C', 5), 0x25);
        assert_eq!(super::number('A', 0), 0);
    }
}
