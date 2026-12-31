//! The firmware itself: which screen is open, and what holds on all of them: the bar at the top, the projector's and the
//! power key, the battery, the charger, the time-outs, the alarm clock.
use crate::alarm::{self, Alarm, Watch};
use crate::art::{self, Picture};
use crate::battery::{Battery, Level};
use crate::board::{Board, Cable};
use crate::draw::{Area, Canvas, PictureSize, H, W};
use crate::idle::{self, Idle};
use crate::input::{Input, Inputs};
use crate::screens::apps::Apps;
use crate::screens::home::Home;
use crate::screens::notice::draw_farewell;
use crate::screens::tools::alarm::Ring;
use crate::screens::{Action, Context, Screen, View, BAR, BLACK, GREEN, GREY, NIGHT, RED, WHITE, YELLOW};
use crate::settings::{Item, Settings};
use crate::store;
use alloc::{boxed::Box, format, vec, vec::Vec};
use h92::clock::DateTime;
use h92::keys::Key;
use h92::Micros;

/// How often the slot of the card is looked at
const LOOK: Micros = Micros::from_secs(1);
const SAY_FOR: Micros = Micros::from_secs(2);
/// If the alarm has switched the camera on, it rings before this has passed
const RINGS_WITHIN: Micros = Micros::from_secs(alarm::EARLY + 5);
/// The sound of a key: hertz, milliseconds
const CLICK: (u32, u32) = (1200, 15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    /// The last picture is shown, the projector is off: switch the camera off
    Off,
}

pub struct App {
    settings: Settings,
    /// As the flash has them
    saved: Settings,
    /// What the slot was like at the last look, and how often that has changed
    no_card: bool,
    card: u32,
    looked: Micros,
    /// The last one is shown. Never empty.
    screens: Vec<Box<dyn Screen>>,
    inputs: Inputs,
    battery: Battery,
    level: Level,
    cable: Cable,
    /// Of the last key
    active: Micros,
    /// Of the last moment at which something played: [`Screen::keeps_on`]
    played: Micros,
    dark: bool,
    /// The key that is down has only lit the screen
    woke: bool,
    words: Option<(&'static str, Micros)>,
    minute: Option<u8>,
    draw: bool,
    alarm: Watch,
    /// The clock and the choice when the alarm was last looked at
    alarm_seen: Option<(Option<DateTime>, Alarm)>,
    /// Switched on by the alarm, with no key since: goes off again if it does not ring after this
    woken: Option<Micros>,
}

impl App {
    pub fn new(board: &mut dyn Board) -> App {
        let settings = store::load(board.flash());
        let mut app = App::with(settings, board);
        if let Some(last) = board.returned() {
            app.screens.push(Box::new(Apps::new(Apps::LOOK, last as usize)));
        }
        app
    }
    /// For a camera that was off: [`Watch::wakes`] says that the alarm is to ring, now or in a few seconds. Dark until then.
    pub fn woken(settings: Settings, board: &mut dyn Board) -> App {
        board.set_light(false);
        App {
            dark: true,
            woken: Some(board.now() + RINGS_WITHIN),
            ..App::with(settings, board)
        }
    }
    fn with(settings: Settings, board: &mut dyn Board) -> App {
        board.set_projector(false);
        board.set_volume(settings.get(Item::Volume));
        let cable = board.cable();
        let screens: Vec<Box<dyn Screen>> = vec![Box::new(Home::default())];
        App {
            settings,
            saved: store::load(board.flash()),
            no_card: !board.files().present(),
            card: 0,
            looked: board.now(),
            screens,
            inputs: Inputs::default(),
            battery: Battery::default(),
            level: Level::Step(5),
            cable,
            active: board.now(),
            played: board.now(),
            dark: false,
            woke: false,
            words: None,
            minute: None,
            draw: true,
            alarm: Watch::new(settings.alarm, board.date(), board.armed()),
            alarm_seen: None,
            woken: None,
        }
    }
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// One turn: at most one key, and a picture if something has changed. Call it again and again.
    pub fn step(&mut self, board: &mut dyn Board) -> State {
        let now = board.now();
        let event = board.key();
        if let Some(input) = self.inputs.step(event, now) {
            if self.key(input, board) == State::Off {
                return self.switch_off(board, false);
            }
        }
        self.watch_power(board, now);
        if now - self.looked >= LOOK {
            self.looked = now;
            self.watch_card(board);
        }
        if self.level == Level::Empty && self.cable == Cable::None {
            return self.switch_off(board, true);
        }
        self.watch_alarm(board, now);
        if self.woken.is_some_and(|until| now >= until) && self.screens.len() == 1 {
            return self.switch_off(board, false);
        }
        let quiet = now - self.active;
        let state = idle::Now {
            quiet,
            unused: quiet.min(now - self.played),
            projector: board.projector(),
            cable: self.cable != Cable::None,
        };
        match idle::state(&self.settings, state) {
            Idle::Awake => {}
            Idle::Dark if self.dark => {}
            Idle::Dark => {
                self.dark = true;
                board.set_light(false);
            }
            Idle::Off => return self.switch_off(board, false),
        }
        self.tick(board, now);
        if core::mem::take(&mut self.draw) {
            self.draw(board);
        }
        State::Running
    }

    fn key(&mut self, input: Input, board: &mut dyn Board) -> State {
        let now = board.now();
        self.active = now;
        self.woken = None;
        if self.dark {
            self.dark = false;
            self.woke = true;
            board.set_light(true);
            return State::Running;
        }
        match input {
            Input::Hold(Key::Power) => return State::Off,
            Input::Hold(Key::Projector) => self.switch_projector(board),
            Input::Press(_) => {
                self.woke = false;
                board.tone(CLICK.0, CLICK.1);
            }
            _ => {}
        }
        // The key that lit the screen does nothing else, but for the two long presses above
        if self.woke || matches!(input, Input::Press(Key::Power) | Input::Hold(Key::Projector)) {
            return State::Running;
        }
        let action = match input {
            Input::Click(Key::Power) => Action::Back,
            _ => self.with_top(board, |screen, cx| screen.input(input, cx)),
        };
        board.set_volume(self.settings.get(Item::Volume));
        self.act(action, board);
        State::Running
    }

    fn with_top(
        &mut self,
        board: &mut dyn Board,
        f: impl FnOnce(&mut Box<dyn Screen>, &mut Context) -> Action,
    ) -> Action {
        let mut cx = Context {
            date: board.date(),
            now: board.now(),
            card: self.card,
            settings: &mut self.settings,
            board,
        };
        match self.screens.last_mut() {
            Some(screen) => f(screen, &mut cx),
            None => Action::None,
        }
    }

    fn act(&mut self, action: Action, board: &mut dyn Board) {
        match action {
            Action::None => return,
            Action::Draw => {}
            Action::Open(screen) => {
                if !screen.allows_projector() {
                    board.set_projector(false);
                }
                self.screens.push(screen);
            }
            Action::Back => self.back(board),
            Action::Say(words) => self.say(words(self.settings.texts()), board.now()),
            Action::BackSaying(words) => {
                self.say(words(self.settings.texts()), board.now());
                self.back(board);
            }
        }
        self.draw = true;
    }

    fn back(&mut self, board: &mut dyn Board) {
        if self.screens.len() > 1 {
            if let Some(mut screen) = self.screens.pop() {
                screen.leave(board);
            }
        }
        // Not for each choice, to spare the flash
        if self.screens.len() == 1 && !self.save(board) {
            self.say(self.settings.texts().not_saved, board.now());
        }
    }
    /// Keeps the settings, if they have changed. False if that fails: they then hold until the camera goes off.
    fn save(&mut self, board: &mut dyn Board) -> bool {
        if self.settings == self.saved {
            return true;
        }
        self.saved = self.settings;
        store::save(board.flash(), &self.settings).is_ok()
    }

    fn say(&mut self, words: &'static str, now: Micros) {
        self.words = Some((words, now + SAY_FOR));
        self.draw = true;
    }

    fn switch_projector(&mut self, board: &mut dyn Board) {
        let t = self.settings.texts();
        let allowed = self.screens.last().is_some_and(|s| s.allows_projector());
        let words = if board.projector() {
            board.set_projector(false);
            self.draw = true;
            return;
        } else if !allowed {
            t.no_projector_here
        } else {
            board.set_projector(true);
            t.eyes
        };
        self.say(words, board.now());
    }

    fn watch_power(&mut self, board: &mut dyn Board, now: Micros) {
        let cable = board.cable();
        if cable != self.cable {
            // As the first stage does at the start (`../../boot`)
            if self.cable == Cable::None && self.inputs.holds(Key::Ok) {
                self.repair(board);
            }
            self.cable = cable;
            self.active = now;
            self.draw = true;
        }
        let level = self.battery.step(board.battery(), now);
        if level != self.level {
            self.level = level;
            self.draw = true;
        }
    }

    /// Rings when it is time, and keeps the next time armed, so that the camera also rings if it goes off by any way.
    fn watch_alarm(&mut self, board: &mut dyn Board, now: Micros) {
        let (date, alarm) = (board.date(), self.settings.alarm);
        if self.alarm_seen == Some((date, alarm)) {
            return;
        }
        let first = self.alarm_seen.replace((date, alarm)).is_none();
        let before = self.alarm.next();
        if let Some(date) = date {
            let held = self.screens.last().is_some_and(|s| s.holds_alarm());
            if self.alarm.is_due(alarm, date) && !held {
                self.alarm.pass(date);
                self.ring(board, now);
            }
        }
        if first || self.alarm.next() != before {
            self.arm(board, date);
        }
    }
    /// Without a date what is armed stays.
    fn arm(&self, board: &mut dyn Board, date: Option<DateTime>) {
        if date.is_some() || !self.settings.alarm.is_on() {
            board.arm(self.alarm.next());
        }
    }
    fn ring(&mut self, board: &mut dyn Board, now: Micros) {
        if let Some(screen) = self.screens.last_mut() {
            screen.covered(board);
        }
        self.screens.push(Box::new(Ring::new(&self.settings, now)));
        self.active = now;
        self.draw = true;
    }

    fn watch_card(&mut self, board: &mut dyn Board) {
        let no_card = !board.files().present();
        if no_card == self.no_card {
            return;
        }
        self.no_card = no_card;
        self.card += 1;
        self.draw = true;
    }

    fn tick(&mut self, board: &mut dyn Board, now: Micros) {
        if self.screens.last().is_some_and(|s| s.keeps_awake()) {
            self.active = now;
        }
        if self.screens.last().is_some_and(|s| s.keeps_on()) {
            self.played = now;
        }
        if self.dark && self.screens.last().is_some_and(|s| s.wakes()) {
            self.dark = false;
            board.set_light(true);
        }
        if self.words.is_some_and(|(_, until)| now >= until) {
            self.words = None;
            self.draw = true;
        }
        let minute = board.date().map(|d| d.minute);
        if minute != self.minute {
            self.minute = minute;
            self.draw = true;
        }
        let action = self.with_top(board, |screen, cx| screen.tick(cx));
        self.act(action, board);
    }

    fn draw(&mut self, board: &mut dyn Board) {
        let (projector, date, now) = (board.projector(), board.date(), board.now());
        let own = self.screens.last_mut().is_some_and(|s| s.backdrop(board));
        let mut c = Canvas(board.frame());
        if !own {
            c.clear(BLACK);
        }
        let view = View {
            settings: &self.settings,
            date,
            now,
        };
        if let Some(screen) = self.screens.last() {
            screen.draw(&mut c, &view);
        }
        if !self.screens.last().is_some_and(|s| s.hides_bar()) {
            self.draw_bar(&mut c, projector, date);
        }
        if let Some((words, _)) = self.words {
            let w = (art::TEXT.width(words) + 32).min(W);
            c.round(Area::new((W - w) / 2, H - 42, w, 36), 18, WHITE);
            c.centred(&art::TEXT, W / 2, H - 24, words, BLACK);
        }
        board.show();
    }

    fn draw_bar(&self, c: &mut Canvas, projector: bool, date: Option<DateTime>) {
        let middle = BAR / 2 + 1;
        if let Some(d) = date {
            let time = format!("{}:{:02}", d.hour, d.minute);
            c.text(&art::TEXT, 10, middle - art::TEXT.height / 2, &time, WHITE);
        }
        self.draw_battery(c, Area::new(W - 40, 7, 28, 14));
        let mut x = W - 54;
        if projector {
            c.picture(Picture::Beam, PictureSize::Small, x, middle, YELLOW);
            x -= 24;
        }
        if self.no_card {
            c.picture(Picture::NoCard, PictureSize::Small, x, middle, GREY);
            x -= 24;
        }
        // Elsewhere there is a title in the middle
        if self.settings.alarm.is_on() && self.screens.len() == 1 {
            c.picture(Picture::Clock, PictureSize::Small, x, middle, YELLOW);
        }
    }
    fn draw_battery(&self, c: &mut Canvas, a: Area) {
        c.round(Area::new(a.x + a.w - 1, a.y + 4, 4, a.h - 8), 1, WHITE);
        c.round(a, 5, WHITE);
        c.round(a.grown(-2), 3, NIGHT);
        let steps = match self.level {
            Level::Empty => 0,
            Level::Step(n) => n as i32,
        };
        let colour = if steps <= 1 { RED } else { GREEN };
        let inside = a.grown(-3);
        c.round(
            Area::new(inside.x, inside.y, inside.w * steps.max(1) / 5, inside.h),
            2,
            colour,
        );
        if self.cable != Cable::None {
            c.picture(Picture::Bolt, PictureSize::Small, a.x + a.w / 2, a.y + a.h / 2, WHITE);
        }
    }

    /// The camera with the check mark held when a cable comes: a computer is to repair it.
    fn repair(&mut self, board: &mut dyn Board) {
        board.set_projector(false);
        if let Some(screen) = self.screens.last_mut() {
            screen.leave(board);
        }
        self.save(board);
        let t = self.settings.texts();
        let mut c = Canvas(board.frame());
        c.clear(BLACK);
        c.picture(Picture::Computer, PictureSize::Large, W / 2, 84, WHITE);
        c.centred(&art::TEXT, W / 2, 144, t.repair, WHITE);
        c.centred(&art::TEXT, W / 2, 176, t.reset_hole, GREY);
        board.show();
        board.set_light(true);
        board.repair();
    }

    /// The projector first of all.
    fn switch_off(&mut self, board: &mut dyn Board, empty: bool) -> State {
        board.set_projector(false);
        if let Some(screen) = self.screens.last_mut() {
            screen.leave(board);
        }
        let mut c = Canvas(board.frame());
        c.clear(BLACK);
        draw_farewell(&mut c, self.settings.texts(), empty);
        board.show();
        self.save(board);
        // Again, as the power unit may have its flag of a former time. One that was held back is over
        let date = board.date();
        if let Some(date) = date {
            self.alarm.is_due(self.settings.alarm, date);
            self.alarm.pass(date);
        }
        self.arm(board, date);
        // Lit again if it was dark: the picture says why the camera goes
        board.set_light(true);
        State::Off
    }
}

#[cfg(test)]
mod tests;
