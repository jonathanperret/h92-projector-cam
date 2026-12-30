//! The first lines of our firmware: the camera as the [`Board`] of [`App`], how it starts and how it goes off.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
mod camera {
    use firmware::app::{App, State};
    use firmware::board::{AppFile, Board, Cable, FileError, Files};
    use h92::card;
    use h92::chip::system;
    use h92::exec;
    use h92::keys::Event;
    use h92::prelude::*;
    use h92::screen::Frame;
    use h92::usb::DiskEnd;

    // The apps come back to it
    h92::entry!(main, home);
    h92::about!("H92");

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
        /// The clock's last answer, and when: it takes a while to ask
        date: Option<DateTime>,
        asked: Option<Instant>,
    }
    const ASK_CLOCK: Micros = Micros::from_millis(250);
    /// How long the card is lent without a cable in the socket
    const LEND_ALONE: Micros = Micros::from_secs(120);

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
            self
        }
        fn start_app(&mut self, path: &str, state: u32) {
            self.h.projector.off();
            // The app must not find the key held
            self.h.keys.wait_released();
            let why = match self.h.card.mount() {
                Ok(fs) => h92_launcher::start(&fs, path, state),
                Err(e) => e.into(),
            };
            println!("{path} does not start: {why}");
        }
        fn returned(&self) -> Option<u32> {
            exec::returned()
        }
        fn date(&mut self) -> Option<DateTime> {
            if self.asked.is_none_or(|t| t.elapsed() >= ASK_CLOCK) {
                self.asked = Some(Instant::now());
                self.date = self.h.clock.now().ok();
            }
            self.date
        }
        fn set_date(&mut self, date: DateTime) -> bool {
            self.asked = None;
            self.h.clock.set(date).is_ok()
        }
        fn lend_card(&mut self) -> bool {
            let H92 { usb, card, keys, .. } = &mut self.h;
            let mut with_cable = Instant::now();
            let why = usb.disk(card, || {
                if h92::external_power() {
                    with_cable = Instant::now();
                }
                let key = matches!(keys.poll(), Some(Event::Pressed(_)));
                key || with_cable.elapsed() > LEND_ALONE || keys.battery_level().is_none() && !h92::external_power()
            });
            println!("card lent: {why:?}");
            why != DiskEnd::InUse
        }
    }

    impl Files for Camera {
        fn read(&mut self, path: &str) -> Result<Vec<u8>, FileError> {
            self.h.card.mount().and_then(|fs| fs.read(path)).map_err(told)
        }
        fn write(&mut self, path: &str, content: &[u8]) -> Result<(), FileError> {
            let write = |fs: card::Fs| {
                if let Some((folder, _)) = path.rsplit_once('/') {
                    if !fs.exists(folder) {
                        fs.create_folder(folder)?;
                    }
                }
                fs.write(path, content)
            };
            self.h.card.mount().and_then(write).map_err(told)
        }
        fn present(&mut self) -> bool {
            self.h.card.is_present() || self.h.card.start().is_ok()
        }
        fn apps(&mut self) -> Result<Vec<AppFile>, FileError> {
            let fs = self.h.card.mount().map_err(told)?;
            let apps = h92_launcher::list(&fs, h92_launcher::FOLDER).map_err(told)?;
            let app = |a: h92_launcher::App| AppFile {
                path: a.path,
                title: a.title,
                icon: a.icon,
                works: a.problem.is_none(),
            };
            Ok(apps.into_iter().map(app).collect())
        }
    }
    fn told(e: card::Error) -> FileError {
        println!("card: {e}");
        match e {
            card::Error::NoCard => FileError::NoCard,
            card::Error::NotFound => FileError::NotFound,
            card::Error::Full => FileError::Full,
            _ => FileError::Failed,
        }
    }

    fn main(mut h: H92) {
        println!("firmware {}", env!("CARGO_PKG_VERSION"));
        // Not on the way back from an app
        if from_flash() && exec::returned().is_none() {
            while Instant::now().as_micros() < HELD_AT_START.0 {}
            if !system::power_key() {
                go_dark(&mut h);
                system::stand_by()
            }
        }
        let mut camera = Camera {
            h,
            date: None,
            asked: None,
        };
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
