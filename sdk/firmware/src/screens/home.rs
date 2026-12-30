//! The home menu.
use super::album;
use super::apps::Apps;
use super::camera::Camera;
use super::computer::Computer;
use super::grid::{entry, Entry, Grid};
use super::notice::Notice;
use super::settings::List;
use super::tools;
use super::video::Video;
use super::*;
use h92::keys::Key;

/// The place of the camera
const CAMERA: usize = 0;
/// Those that only say so wait for their drivers.
static ENTRIES: [Entry; 8] = [
    entry(Picture::Camera, RED, |t| t.camera, Camera::open),
    entry(Picture::Video, ORANGE, |t| t.video, Video::open),
    entry(Picture::Album, YELLOW, |t| t.album, |_, _| Box::new(album::menu())),
    entry(Picture::Music, GREEN, |t| t.music, Notice::being_made),
    entry(
        Apps::LOOK.picture,
        Apps::LOOK.colour,
        |t| t.apps,
        |look, _| Box::new(Apps::new(look, 0)),
    ),
    entry(Picture::Tools, BLUE, |t| t.tools, |_, _| Box::new(tools::menu())),
    entry(
        Picture::Settings,
        VIOLET,
        |t| t.settings,
        |look, _| Box::new(List::new(look)),
    ),
    entry(
        Picture::Computer,
        PINK,
        |t| t.computer,
        |look, _| Box::new(Computer::new(look)),
    ),
];

pub struct Home(Grid);
impl Default for Home {
    fn default() -> Home {
        Home(Grid::new(&ENTRIES, 4))
    }
}

impl Screen for Home {
    fn draw(&self, c: &mut Canvas, v: &View) {
        self.0.draw(c, v)
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        match input {
            Input::Press(Key::Shutter) => ENTRIES[CAMERA].action(),
            Input::Repeat(Key::Shutter) | Input::Click(Key::Projector) => Action::None,
            _ => self.0.input(input, cx),
        }
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        self.0.tick(cx)
    }
}
