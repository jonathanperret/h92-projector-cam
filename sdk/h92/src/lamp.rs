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
