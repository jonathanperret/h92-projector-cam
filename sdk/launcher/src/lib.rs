//! Shows the apps in a folder of the memory card, and starts them.
//!
//! ```ignore
//! h92::entry!(main, home);                       // so that the apps come back here
//!
//! let mut apps = Launcher::new("APPS");
//! if returned("APPS").is_some() { /* an app has just ended: show the list again at once */ }
//! apps.run(&mut h);                              // until the power button is pressed
//! ```
//!
//! A program with a menu of its own can use the parts instead: [`list`], [`draw_row`], [`start`].
// Empty on the computer, where the H92 SDK's unit tests are built: there is no `exec` there
#![cfg(target_os = "none")]
#![no_std]
extern crate alloc;

mod draw;

pub use draw::{battery, draw_row, message, ROW};
use h92::card::{self, Fs};
use h92::prelude::*;
use h92::program::{self, Icon, Program};

/// Where the launcher looks. Never in the root folder: the stock firmware looks there for an update of its own.
pub const FOLDER: &str = "APPS";

/// An app on the card.
#[derive(Clone, Debug)]
pub struct App {
    pub path: String,
    /// What the app calls itself, or the file's name
    pub title: String,
    pub icon: Option<Icon>,
    /// Of the file, in bytes
    pub size: u64,
    /// Why it cannot be started
    pub problem: Option<program::Error>,
}

/// The apps in a folder: its files with a name in `.ELF`, by title.
pub fn list(fs: &Fs, folder: &str) -> Result<Vec<App>, card::Error> {
    let mut apps = Vec::new();
    for entry in fs.list(folder)? {
        let Some(name) = app_name(&entry.name).filter(|_| !entry.is_folder && !entry.is_hidden) else {
            continue;
        };
        let path = format!("{folder}/{}", entry.name);
        let (about, problem) = match fs.open(&path).map_err(program::Error::Card).and_then(program::inspect) {
            Ok(about) => (about, None),
            Err(program::Error::Card(card::Error::NoCard)) => return Err(card::Error::NoCard),
            Err(e) => (Default::default(), Some(e)),
        };
        apps.push(App {
            title: about.title.unwrap_or_else(|| name.into()),
            icon: about.icon,
            size: entry.size,
            path,
            problem,
        });
    }
    apps.sort_by_cached_key(|a| (a.title.to_lowercase(), a.path.clone()));
    Ok(apps)
}
/// The name without `.ELF`; macOS puts files on cards whose names begin with a point.
fn app_name(file: &str) -> Option<&str> {
    let (name, kind) = file.rsplit_once('.')?;
    (kind.eq_ignore_ascii_case("elf") && !name.is_empty() && !name.starts_with('.')).then_some(name)
}

/// Starts an app in the place of this program. Returns only if it cannot. `state` is for
/// [`h92::exec::returned`].
pub fn start(fs: &Fs, path: &str, state: u32) -> program::Error {
    match fs.open(path).map_err(program::Error::Card).and_then(Program::read) {
        Ok(program) => h92::exec::start(program, state),
        Err(e) => e,
    }
}

/// The launcher's `state`: which folder, and which app of its list.
const INDEX: u32 = 0xFFF;
fn state(folder: &str, index: usize) -> u32 {
    let hash = folder
        .bytes()
        .fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    hash & !INDEX | index as u32 & INDEX
}
/// If this program runs again because an app has ended that a [`Launcher`] for `folder` had started: its number in the
/// list.
pub fn returned(folder: &str) -> Option<usize> {
    let s = h92::exec::returned()?;
    (s & !INDEX == state(folder, 0)).then_some((s & INDEX) as usize)
}

/// What there is to show.
enum View {
    Reading,
    Apps(Fs, Vec<App>),
    NoFolder,
    Fails(card::Error),
}

/// How often the slot is looked at
const LOOK: Micros = Micros::from_millis(500);
/// A held button goes on through the list
const FIRST_REPEAT: Micros = Micros::from_millis(450);
const REPEAT: Micros = Micros::from_millis(130);

/// The whole launcher: list, buttons, messages.
pub struct Launcher {
    folder: String,
    view: View,
    selected: usize,
    /// The first app on the screen
    first: usize,
}

impl Launcher {
    /// For the apps in this folder of the card. Shows the last app again when it has just ended.
    pub fn new(folder: &str) -> Launcher {
        Launcher {
            folder: folder.into(),
            view: View::Reading,
            selected: returned(folder).unwrap_or(0),
            first: 0,
        }
    }

    /// Shows the list and starts apps, until the power button is pressed for a moment. Drawing is whole pictures; no
    /// sound.
    pub fn run(&mut self, h: &mut H92) {
        self.view = View::Reading;
        self.show(h);
        // The button that has brought us here must not start anything
        h.buttons.wait_released();
        self.look(h);
        self.show(h);
        let mut looked = Instant::now();
        let mut repeat = FIRST_REPEAT;
        let mut battery = h.buttons.battery_level();
        loop {
            let mut change = false;
            match h.buttons.poll() {
                Some(Event::Released(Button::Power, _)) => return,
                Some(Event::Pressed(Button::Ok)) => {
                    self.start_selected(h);
                    change = true;
                }
                Some(Event::Pressed(button)) => {
                    repeat = FIRST_REPEAT;
                    change = self.step(button);
                }
                _ => {}
            }
            if let Some(button) = h.buttons.held().filter(|_| h.buttons.held_for() > repeat) {
                repeat = Micros(repeat.0 + REPEAT.0);
                change |= self.step(button);
            }
            if looked.elapsed() > LOOK {
                looked = Instant::now();
                if !matches!(self.view, View::Apps(..) | View::NoFolder) || !h.card.is_present() {
                    change |= self.look(h);
                }
                let now = h.buttons.battery_level();
                change |= now != battery;
                battery = now;
            }
            if change {
                self.show(h);
            }
        }
    }

    /// Reads the card. Whether something has changed.
    fn look(&mut self, h: &mut H92) -> bool {
        let new = match h.card.mount() {
            Ok(fs) => {
                if !matches!(self.view, View::Reading) {
                    self.view = View::Reading;
                    self.show(h);
                }
                match list(&fs, &self.folder) {
                    Ok(apps) => View::Apps(fs, apps),
                    Err(card::Error::NotFound) => View::NoFolder,
                    Err(e) => View::Fails(e),
                }
            }
            Err(e) => View::Fails(e),
        };
        let same = matches!((&self.view, &new), (View::Fails(a), View::Fails(b)) if a == b);
        match &new {
            View::Apps(_, apps) => {
                self.selected = self.selected.min(apps.len().saturating_sub(1));
                println!(
                    "launcher: {} apps in {}, {} is selected",
                    apps.len(),
                    self.folder,
                    self.selected
                );
            }
            View::NoFolder => println!("launcher: no folder {}", self.folder),
            View::Fails(e) if !same => println!("launcher: {e}"),
            _ => {}
        }
        self.view = new;
        !same
    }

    /// The app that is selected.
    pub fn selected(&self) -> Option<&App> {
        match &self.view {
            View::Apps(_, apps) => apps.get(self.selected),
            _ => None,
        }
    }

    fn step(&mut self, button: Button) -> bool {
        let View::Apps(_, apps) = &self.view else {
            return false;
        };
        let last = apps.len().saturating_sub(1);
        let to = match button {
            Button::Projector | Button::Left => self.selected.saturating_sub(1),
            Button::Shutter | Button::Right => (self.selected + 1).min(last),
            Button::Power | Button::Ok => self.selected,
        };
        core::mem::replace(&mut self.selected, to) != to
    }

    fn start_selected(&mut self, h: &mut H92) {
        let (View::Apps(fs, _), Some(app)) = (&self.view, self.selected()) else {
            return;
        };
        let why = app.problem.unwrap_or_else(|| {
            message(&mut h.screen, &app.title, "Starting...", "");
            h.screen.show().ok();
            // The app must not find the button held
            h.buttons.wait_released();
            start(fs, &app.path, state(&self.folder, self.selected))
        });
        println!("launcher: {} does not start: {why}", app.path);
        message(
            &mut h.screen,
            &app.title,
            &format!("Cannot start: {why}."),
            "Any button: back to the list",
        );
        h.screen.show().ok();
        h.buttons.wait_released();
        h.buttons.wait();
        h.buttons.wait_released();
    }

    fn show(&mut self, h: &mut H92) {
        let folder = &self.folder;
        let hint = "Power: leave";
        let to = &mut h.screen;
        match &self.view {
            View::Apps(_, apps) if !apps.is_empty() => {
                self.first = draw::list(to, folder, apps, self.selected, self.first)
            }
            View::Reading => message(to, folder, "Reading the card...", ""),
            View::Apps(..) => message(
                to,
                &format!("No apps in {folder}"),
                &format!("Copy apps, files with a name in .ELF, into the folder {folder} of the card."),
                hint,
            ),
            View::NoFolder => message(
                to,
                &format!("No folder {folder}"),
                &format!("Make a folder {folder} on the card, and copy apps into it: files with a name in .ELF."),
                hint,
            ),
            View::Fails(card::Error::NoCard) => message(
                to,
                "No memory card",
                &format!("Put in a microSD card with apps in the folder {folder}."),
                hint,
            ),
            View::Fails(e) => message(to, "The card cannot be read", &format!("The reason: {e}."), hint),
        }
        battery(to, h.buttons.battery_level());
        h.screen.show().ok();
    }
}
