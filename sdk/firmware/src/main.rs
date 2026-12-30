//! The first lines of our firmware: the camera as the [`Board`] of [`App`], how it starts and how it goes off.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
mod camera {
    use firmware::app::{App, State};
    use firmware::board::{Board, Cable, Date, Files, NoCard};
    use h92::chip::system;
    use h92::keys::Event;
    use h92::prelude::*;
    use h92::screen::Frame;

    h92::entry!(main);

    /// 0 in an app; `image.py` writes 1 into the image for the flash, by this name in the ELF file's table of symbols.
    /// It is then the camera's own start, not that of a program which takes over a camera that runs.
    #[no_mangle]
    static FROM_FLASH: u32 = 0;
    fn from_flash() -> bool {
        // SAFETY: a static. Volatile, as the compiler does not know that the image is changed.
        unsafe { core::ptr::addr_of!(FROM_FLASH).read_volatile() != 0 }
    }

    /// The power key must still be held at this time, as in the stock firmware.
    const HELD_AT_START: Micros = Micros::from_millis(300);
    /// How long the last picture stays
    const FAREWELL: Micros = Micros::from_millis(700);
    const FAREWELL_EMPTY: Micros = Micros::from_millis(2500);

    struct Camera {
        h: H92,
        files: NoCard,
    }

    impl Board for Camera {
        fn now(&self) -> Micros {
            Micros(Instant::now().as_micros())
        }
        fn key(&mut self) -> Option<Event> {
            self.h.keys.poll()
        }
        fn battery(&self) -> u16 {
            self.h.keys.battery_raw()
        }
        fn cable(&self) -> Cable {
            // To tell them apart needs the USB driver. A program in RAM came from a computer, most likely.
            match (h92::external_power(), from_flash()) {
                (false, _) => Cable::None,
                (true, true) => Cable::Charger,
                (true, false) => Cable::Computer,
            }
        }
        fn frame(&mut self) -> &mut Frame {
            self.h.screen.frame()
        }
        fn show(&mut self) {
            if self.h.screen.show().is_err() {
                println!("screen: a picture was not sent in time");
            }
        }
        fn set_light(&mut self, on: bool) {
            self.h.screen.set_light(on)
        }
        fn set_projector(&mut self, on: bool) {
            if on {
                self.h.projector.on()
            } else {
                self.h.projector.off()
            }
        }
        fn projector(&self) -> bool {
            self.h.projector.is_on()
        }
        fn tone(&mut self, hz: u32, ms: u32) {
            self.h.sound.tone(hz, ms);
        }
        fn set_volume(&mut self, volume: u8) {
            self.h.sound.set_volume(volume)
        }
        fn files(&mut self) -> &mut dyn Files {
            &mut self.files
        }
        fn date(&self) -> Option<Date> {
            None
        }
    }

    fn main(mut h: H92) {
        println!("firmware {}", env!("CARGO_PKG_VERSION"));
        if from_flash() {
            while Instant::now().as_micros() < HELD_AT_START.0 {}
            if !system::power_key() {
                go_dark(&mut h);
                system::stand_by()
            }
        }
        let mut camera = Camera { h, files: NoCard };
        let mut app = App::new(&mut camera);
        while app.step(&mut camera) == State::Running {}
        println!("switching off");
        let empty = camera.h.keys.battery_level().is_none();
        sleep(if empty { FAREWELL_EMPTY } else { FAREWELL });
        go_dark(&mut camera.h);
        system::stand_by()
    }

    fn go_dark(h: &mut H92) {
        h.projector.off();
        h.screen.set_light(false);
        h.led.set(false);
    }
}

#[cfg(not(target_os = "none"))]
fn main() {}
