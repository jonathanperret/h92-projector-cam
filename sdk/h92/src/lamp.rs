//! The projector's lamp and the LED (`camera/board.md`, `camera/screen.md`).
use gpcv2247f::gpio::Output;

/// The projector: one pin runs its lamp and its fan. It shows the screen's picture. **Do not look into the lens.**
pub struct Projector(Output);
impl Projector {
    pub(crate) fn new(pin: Output) -> Projector {
        Projector(pin)
    }
    pub fn on(&mut self) {
        self.0.set(true)
    }
    pub fn off(&mut self) {
        self.0.set(false)
    }
    pub fn is_on(&self) -> bool {
        self.0.is_set()
    }
    pub fn toggle(&mut self) {
        self.0.set(!self.is_on())
    }
}

#[cfg(target_os = "none")]
mod pin {
    use gpcv2247f::reg::Reg;
    use gpcv2247f::regs::gpio::{PORT_STRIDE, R_IOA_O_DATA};
    const PORT_C: Reg = R_IOA_O_DATA.step(2, PORT_STRIDE);
    const LAMP: u32 = 1 << 6;
    pub fn is_on() -> bool {
        PORT_C.any(LAMP)
    }
    pub fn set(on: bool) {
        critical_section::with(|_| PORT_C.modify(|v| if on { v | LAMP } else { v & !LAMP }))
    }
}
/// On the computer, for the tests.
#[cfg(not(target_os = "none"))]
mod pin {
    pub fn is_on() -> bool {
        false
    }
    pub fn set(_: bool) {}
}
/// For what works beside the app, which has the [`Projector`]: the buttons, the computer, the end of an app.
pub(crate) use pin::{is_on, set};

/// The blue LED. The red one belongs to the charger.
pub struct Led(Output);
impl Led {
    pub(crate) fn new(pin: Output) -> Led {
        Led(pin)
    }
    pub fn set(&mut self, on: bool) {
        self.0.set(on)
    }
}
