//! The first lines of our firmware: the camera as the [`Board`] of [`App`], how it starts and how it goes off.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
mod camera {
    use core::cell::Cell;
    use critical_section::Mutex;
    use firmware::alarm::{Bell, Watch};
    use firmware::app::{App, State};
    use firmware::avi::{self, Avi, Sink};
    use firmware::board::{AppFile, Board, Cable, FileError, Files, Lens, Reading, Recorder, Speaker};
    use firmware::photo::{self, Effect, Size};
    use firmware::settings::Settings;
    use firmware::store;
    use h92::card;
    use h92::chip::system;
    use h92::exec;
    use h92::flash::{self, Writer};
    use h92::image::{self, fit, jpeg_size};
    use h92::keys::Event;
    use h92::microphone::Listening;
    use h92::prelude::*;
    use h92::program::Program;
    use h92::screen::{Frame, Rows, HEIGHT, WIDTH};
    use h92::sensor::Size as SensorSize;
    use h92::sound::Queue;
    use h92::usb::DiskEnd;
    use versions::{is_ours, Broken, Flash, Part};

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

    type Table = Option<(Effect, Vec<u16>)>;
    /// Changes the colours, by a table that is made once for each effect.
    fn change(table: &mut Table, effect: Effect, pixels: &mut [u16]) {
        if effect == Effect::None {
            return;
        }
        if table.as_ref().is_none_or(|(e, _)| *e != effect) {
            *table = Some((effect, (0..=u16::MAX).map(|p| effect.pixel(p)).collect()));
        }
        if let Some((_, new)) = table {
            for p in pixels {
                *p = new[*p as usize];
            }
        }
    }

    /// A video under way
    struct Film {
        avi: Avi<Video>,
        quality: u8,
        /// Before `Camera::h`, whose microphone it uses
        listening: Listening<'static>,
        /// Sound for the next block
        sound: Vec<i16>,
        path: String,
    }
    struct Video(card::File);
    impl Sink for Video {
        fn write(&mut self, data: &[u8]) -> Result<(), FileError> {
            self.0.write(data).map_err(told)
        }
        fn rewrite_start(&mut self, data: &[u8]) -> Result<(), FileError> {
            self.0.seek(0).and_then(|()| self.0.write(data)).map_err(told)
        }
    }

    struct Open(card::File);
    impl Reading for Open {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn read_at(&mut self, at: u64, to: &mut [u8]) -> Result<(), FileError> {
            self.0.seek(at).map_err(told)?;
            match self.0.read(to).map_err(told)? {
                n if n == to.len() => Ok(()),
                _ => Err(FileError::Failed),
            }
        }
    }

    struct Camera {
        speaker: Option<Queue>,
        film: Option<Film>,
        /// Of the sensor's pictures
        size: Size,
        h: H92,
        /// The clock's last answer, and when: it takes a while to ask
        date: Option<DateTime>,
        asked: Option<Instant>,
        /// An effect, and the new pixel for each old one
        effect: Table,
    }
    /// The date for new files
    static FILE_TIME: Mutex<Cell<card::Time>> = Mutex::new(Cell::new(card::Time::DEFAULT));

    impl Camera {
        fn card(&mut self) -> Result<card::Fs, FileError> {
            let fs = self.h.card.mount().map_err(told)?;
            if let Some(d) = self.date() {
                let time = card::Time {
                    year: d.year,
                    month: d.month,
                    day: d.day,
                    hour: d.hour,
                    minute: d.minute,
                    second: d.second,
                };
                critical_section::with(|cs| FILE_TIME.borrow(cs).set(time));
            }
            fs.set_clock(|| critical_section::with(|cs| FILE_TIME.borrow(cs).get()));
            Ok(fs)
        }
        fn next_live(&mut self, zoom: usize, effect: Effect) -> Result<(), image::Error> {
            let H92 {
                sensor,
                i2c,
                images,
                screen,
                ..
            } = &mut self.h;
            let rows = sensor.next_frame(i2c)?;
            if zoom > 0 {
                let zooms = self.size.zooms();
                let part = photo::middle(&rows.0, WIDTH, zooms[zoom].live)?;
                // Between the bars, if there are some
                let (width, height) = zooms[0].live;
                let above = (HEIGHT - height) / 2 * WIDTH;
                rows.0[above..above + width * height].copy_from_slice(images.scale(&part, width, height)?.pixels());
            }
            change(&mut self.effect, effect, &mut rows.0);
            Ok(screen.draw_rows(rows)?)
        }
        fn photo(&mut self, zoom: usize, effect: Effect) -> Result<Vec<u8>, image::Error> {
            const QUALITY: u8 = 90;
            let file = self.h.sensor.take_photo(QUALITY)?;
            if zoom == 0 && effect == Effect::None {
                return Ok(file);
            }
            let mut picture = self.h.images.decode_jpeg(&file)?;
            drop(file);
            if zoom > 0 {
                picture = photo::middle(picture.pixels(), picture.width(), self.size.zooms()[zoom].photo)?;
            }
            change(&mut self.effect, effect, picture.pixels_mut());
            self.h.images.encode_jpeg(&picture, QUALITY)
        }
        fn show_photo(&mut self, file: &[u8]) -> Result<(), image::Error> {
            let (w, h) = jpeg_size(file)?;
            let (w, h) = fit(w, h, WIDTH, HEIGHT);
            let picture = self.h.images.decode_jpeg_to(file, w, h)?;
            let mut rows = Rows::new();
            let left = (HEIGHT - h) / 2 * WIDTH + (WIDTH - w) / 2;
            for (to, from) in rows.0[left..].chunks_mut(WIDTH).zip(picture.pixels().chunks(w)) {
                to[..w].copy_from_slice(from);
            }
            Ok(self.h.screen.draw_rows(&rows)?)
        }
    }
    fn worked<E: core::fmt::Debug>(what: &str, r: Result<(), E>) -> bool {
        if let Err(e) = &r {
            println!("{what}: {e:?}");
        }
        r.is_ok()
    }

    impl Lens for Camera {
        fn open(&mut self, size: Size) -> bool {
            self.size = size;
            let size = match size {
                Size::Middle => SensorSize::Middle,
                Size::Whole => SensorSize::Whole,
            };
            let on = self.h.sensor.start(&mut self.h.i2c, size);
            worked("sensor", on)
        }
        fn close(&mut self) {
            self.h.sensor.stop(&mut self.h.i2c);
            self.effect = None;
        }
        fn live(&mut self, zoom: usize, effect: Effect) -> bool {
            let done = self.next_live(zoom, effect);
            // A photo that failed has switched it off
            worked("live picture", done)
                || Lens::open(self, self.size) && worked("live picture", self.next_live(zoom, effect))
        }
        fn shoot(&mut self, zoom: usize, effect: Effect) -> Option<Vec<u8>> {
            let photo = self.photo(zoom, effect);
            photo.inspect_err(|e| println!("photo: {e:?}")).ok()
        }
        fn view(&mut self, file: &[u8]) -> bool {
            worked("photo on the screen", self.show_photo(file))
        }
    }
    impl Camera {
        /// The right to write in this part, and nowhere else. Every change of the flash comes through here.
        fn write(
            &mut self,
            part: Part,
            work: impl FnOnce(&mut Writer) -> Result<(), flash::Error>,
        ) -> Result<(), Broken> {
            if !is_ours(self.h.flash.contents()) {
                println!("flash: not ours, nothing written");
                return Err(Broken);
            }
            let done = self.h.flash.writer(part.range()).and_then(|mut w| work(&mut w));
            done.map_err(|e| {
                println!("flash: {e}");
                Broken
            })
        }
    }
    impl Flash for Camera {
        fn contents(&self) -> &[u8] {
            self.h.flash.contents()
        }
        fn running(&self) -> Option<&[u8]> {
            extern "C" {
                static __constant_end: u8;
            }
            // The memory's other address: a slice cannot begin at 0
            const RAM: *const u8 = 0x2000_0000 as *const u8;
            // SAFETY: the linker's symbol, and the part of the program before it, which nothing writes
            let constant = unsafe { core::slice::from_raw_parts(RAM, core::ptr::addr_of!(__constant_end) as usize) };
            from_flash().then_some(constant)
        }
        fn erase(&mut self, part: Part, at: usize) -> Result<(), Broken> {
            self.write(part, |w| w.erase(part.range().start + at))
        }
        fn program(&mut self, part: Part, at: usize, data: &[u8]) -> Result<(), Broken> {
            self.write(part, |w| w.program(part.range().start + at, data))
        }
    }
    const ASK_CLOCK: Micros = Micros::from_millis(250);
    /// How long the card is lent without a cable in the socket
    const LEND_ALONE: Micros = Micros::from_secs(120);

    impl Board for Camera {
        fn now(&self) -> Micros {
            Micros(Instant::now().as_micros())
        }
        fn key(&mut self) -> Option<Event> {
            // A computer can look and press keys, as long as there is a cable
            if h92::external_power() {
                self.h.usb.connect();
            } else {
                self.h.usb.stop();
            }
            // The camera's live picture leaves few turns in a second
            self.h.keys.poll_settled()
        }
        fn battery(&self) -> u16 {
            self.h.keys.battery_raw()
        }
        fn cable(&self) -> Cable {
            match h92::external_power() {
                true => Cable::In,
                false => Cable::None,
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
        fn lens(&mut self) -> &mut dyn Lens {
            self
        }
        fn recorder(&mut self) -> &mut dyn Recorder {
            self
        }
        fn speaker(&mut self) -> &mut dyn Speaker {
            self
        }
        fn flash(&mut self) -> &mut dyn Flash {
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
        fn arm(&mut self, at: Option<DateTime>) {
            let clock = &mut self.h.clock;
            let done = match at {
                Some(at) => clock.set_power_on_alarm(at),
                None => clock.clear_alarm(),
            };
            worked("alarm", done);
        }
        fn armed(&mut self) -> Option<DateTime> {
            self.h.clock.power_on_alarm().ok().flatten()
        }
        fn repair(&mut self) {
            // Before the flash is read, which takes a while: the computer shall not see this program first
            h92::chip::usb::disconnect();
            // As in the first stage: the rescue program, if it is whole
            let rescue = versions::rescue(self.h.flash.contents());
            if let Some(Ok(p)) = rescue.map(Program::from_image) {
                exec::replace(p)
            }
            h92::usb::restart_to_download_mode()
        }
        fn lend_card(&mut self, mut alarm: Watch, volume: u8) -> bool {
            let H92 {
                usb,
                card,
                keys,
                clock,
                sound,
                ..
            } = &mut self.h;
            let before = sound.volume();
            let mut with_cable = Instant::now();
            let mut asked = Instant::now();
            let mut bell: Option<Bell> = None;
            let why = usb.disk(card, || {
                let now = Micros(Instant::now().as_micros());
                if asked.elapsed() >= ASK_CLOCK {
                    asked = Instant::now();
                    let due = clock.now().is_ok_and(|date| alarm.is_still_due(date));
                    if due && bell.is_none() {
                        sound.set_volume(volume);
                    }
                    bell = due.then(|| bell.unwrap_or(Bell::new(now)));
                }
                if let Some(bell) = &mut bell {
                    bell.step(now, |hz, ms| {
                        sound.tone(hz, ms);
                    });
                }
                if h92::external_power() {
                    with_cable = Instant::now();
                }
                let key = matches!(keys.poll(), Some(Event::Pressed(_)));
                key || with_cable.elapsed() > LEND_ALONE || keys.battery_level().is_none() && !h92::external_power()
            });
            sound.set_volume(before);
            println!("card lent: {why:?}");
            why != DiskEnd::InUse
        }
    }

    /// A second, as in the stock firmware's files
    const SOUND_BLOCK: usize = avi::RATE as usize;
    impl Film {
        fn take_sound(&mut self) {
            let had = self.sound.len();
            self.sound.resize(had + self.listening.len(), 0);
            let n = self.listening.read(&mut self.sound[had..]);
            self.sound.truncate(had + n);
        }
    }
    impl Recorder for Camera {
        fn start(&mut self, path: &str) -> Result<(), FileError> {
            let fs = self.card()?;
            if fs.exists(path) {
                return Err(FileError::Exists);
            }
            make_folder(&fs, path).map_err(told)?;
            let file = Video(fs.create(path).map_err(told)?);
            let avi = Avi::new(file, self.size.pixels())?;
            let filming = worked("film", self.h.sensor.start_film());
            // SAFETY: `h` lives as long as `film`, which is dropped before it, and nothing else uses the microphone
            let listening = self
                .h
                .microphone
                .listen(avi::RATE)
                .map(|l| unsafe { core::mem::transmute::<Listening<'_>, Listening<'static>>(l) });
            let (true, Ok(listening)) = (filming, listening) else {
                self.h.sensor.stop_film();
                drop(avi);
                let _ = fs.delete(path);
                return Err(FileError::Failed);
            };
            self.film = Some(Film {
                avi,
                quality: avi::FIRST_QUALITY,
                listening,
                sound: Vec::with_capacity(2 * SOUND_BLOCK),
                path: path.into(),
            });
            Ok(())
        }
        fn roll(&mut self) -> Result<u32, FileError> {
            let film = self.film.as_mut().ok_or(FileError::Failed)?;
            let picture = self.h.sensor.film_picture(film.quality).map_err(|e| {
                println!("film: {e:?}");
                FileError::Failed
            })?;
            film.quality = avi::next_quality(film.quality, picture.len());
            film.avi.picture(&picture)?;
            film.take_sound();
            if film.sound.len() >= SOUND_BLOCK {
                film.avi.sound(&film.sound)?;
                film.sound.clear();
            }
            Ok(film.avi.millis() + film.sound.len() as u32 / (avi::RATE / 1000))
        }
        fn stop(&mut self) -> Result<(), FileError> {
            let mut film = self.film.take().ok_or(FileError::Failed)?;
            film.take_sound();
            self.h.sensor.stop_film();
            let Film {
                mut avi,
                listening,
                sound,
                path,
                ..
            } = film;
            let lost = listening.lost();
            drop(listening);
            // The date of the end
            let fs = self.card()?;
            avi.sound(&sound)?;
            println!("{path}: {} ms, {lost} sound samples lost", avi.millis());
            avi.finish()?.0.close().map_err(told)?;
            fs.flush().map_err(told)
        }
    }

    impl Speaker for Camera {
        fn open(&mut self, rate: u32) {
            Speaker::close(self);
            // As it is in the file, but for what the keys' sounds need
            let output = rate.max(avi::RATE);
            if self.h.sound.output_rate() != output {
                self.h.sound.set_output_rate(output);
            }
            self.speaker = Some(self.h.sound.queue(rate as usize / 2, rate));
        }
        fn room(&self) -> usize {
            self.speaker.as_ref().map_or(0, |q| q.room())
        }
        fn write(&mut self, samples: &[i16]) {
            if let Some(queue) = &mut self.speaker {
                queue.write(samples);
            }
        }
        fn waiting(&self) -> usize {
            self.speaker.as_ref().map_or(0, |q| q.len())
        }
        fn close(&mut self) {
            if let Some(queue) = self.speaker.take() {
                queue.voice().stop();
            }
        }
    }

    fn make_folder(fs: &card::Fs, path: &str) -> Result<(), card::Error> {
        match path.rsplit_once('/') {
            Some((folder, _)) if !fs.exists(folder) => fs.create_folder(folder),
            _ => Ok(()),
        }
    }

    impl Files for Camera {
        fn read(&mut self, path: &str) -> Result<Vec<u8>, FileError> {
            self.card()?.read(path).map_err(told)
        }
        fn open(&mut self, path: &str) -> Result<Box<dyn Reading>, FileError> {
            let file = self.card()?.open(path).map_err(told)?;
            Ok(Box::new(Open(file)))
        }
        fn write(&mut self, path: &str, content: &[u8]) -> Result<(), FileError> {
            let write = |fs: card::Fs| {
                make_folder(&fs, path)?;
                fs.write(path, content)
            };
            write(self.card()?).map_err(told)
        }
        fn add(&mut self, path: &str, content: &[u8]) -> Result<(), FileError> {
            let fs = self.card()?;
            if fs.exists(path) {
                return Err(FileError::Exists);
            }
            let done = Files::write(self, path, content);
            if done.is_err() {
                // What there is of it
                let _ = fs.delete(path);
            }
            done
        }
        fn delete(&mut self, path: &str) -> Result<(), FileError> {
            self.card()?.delete(path).map_err(told)
        }
        fn free(&mut self) -> Result<u64, FileError> {
            self.card()?.free().map_err(told)
        }
        fn list(&mut self, folder: &str) -> Result<Vec<String>, FileError> {
            let all = self.card()?.list(folder).map_err(told)?;
            let files = all.into_iter().filter(|e| !e.is_folder && !e.is_hidden);
            Ok(files.map(|e| e.name).collect())
        }
        fn format(&mut self) -> Result<(), FileError> {
            self.h.card.format().map(|_| ()).map_err(told)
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
        // The projector's key does it alone here, held for 0.9 s
        h.keys.set_projector_keys(false);
        let mut camera = Camera {
            speaker: None,
            film: None,
            size: Size::default(),
            h,
            date: None,
            asked: None,
            effect: None,
        };
        let mut stays_on = true;
        // Not on the way back from an app
        if from_flash() && exec::returned().is_none() {
            while Instant::now().as_micros() < HELD_AT_START.0 {}
            stays_on = system::power_key();
        }
        let mut app = if stays_on {
            App::new(&mut camera)
        } else {
            let settings = store::load(camera.flash());
            wait_for_alarm(&settings, &mut camera);
            App::woken(settings, &mut camera)
        };
        loop {
            while app.step(&mut camera) == State::Running {}
            println!("switching off");
            let empty = camera.h.keys.battery_level().is_none();
            sleep(if empty { FAREWELL_EMPTY } else { FAREWELL });
            let settings = *app.settings();
            wait_for_alarm(&settings, &mut camera);
            app = App::woken(settings, &mut camera);
        }
    }

    /// Off, with the next alarm armed. Returns if it is time to ring: at once, or later if a cable keeps the chip on. Else
    /// the camera starts anew, by the power key or the alarm.
    fn wait_for_alarm(settings: &Settings, camera: &mut Camera) {
        go_dark(&mut camera.h);
        camera.asked = None;
        let date = camera.date();
        let mut alarm = Watch::new(settings.alarm, date, camera.armed());
        if !date.is_some_and(|d| alarm.wakes(d)) {
            // Without a date what is armed stays
            if date.is_some() || !settings.alarm.is_on() {
                camera.arm(alarm.next());
            }
            // Nobody serves it from here on
            camera.h.usb.stop();
            system::stand_by(|| camera.date().is_some_and(|d| alarm.wakes(d)));
        }
        camera.h.led.set(true);
    }

    fn go_dark(h: &mut H92) {
        h.projector.off();
        h.screen.set_light(false);
        h.led.set(false);
    }
}

#[cfg(not(target_os = "none"))]
fn main() {}
