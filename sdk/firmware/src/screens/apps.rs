//! The apps on the memory card. One that ends brings our firmware back, to this list.
use super::rows::{draw_list, round_trip, Mark, Row};
use super::*;
use crate::art;
use crate::board::{AppFile, FileError};
use crate::draw::{Area, PictureSize, W};
use crate::input::step_of;
use alloc::vec::Vec;
use h92::buttons::Button;

enum List {
    /// Not read yet; true once the screen has said so
    Reading(bool),
    Read(Result<Vec<AppFile>, FileError>),
}

pub struct Apps {
    look: Look,
    list: List,
    chosen: usize,
    /// Which card was read: [`Context::card`]
    card: u32,
    /// A chosen app is about to start, once the screen has said so
    starts: u8,
}
impl Apps {
    pub const LOOK: Look = Look {
        picture: Picture::Apps,
        colour: TEAL,
    };
    /// `chosen`: the app that has just ended.
    pub fn new(look: Look, chosen: usize) -> Apps {
        Apps {
            look,
            list: List::Reading(false),
            chosen,
            card: 0,
            starts: 0,
        }
    }
    fn apps(&self) -> &[AppFile] {
        match &self.list {
            List::Read(Ok(apps)) => apps,
            _ => &[],
        }
    }
}

impl Screen for Apps {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        let words = match &self.list {
            _ if self.starts > 0 => t.one_moment,
            List::Reading(_) => t.one_moment,
            List::Read(Ok(apps)) if !apps.is_empty() => {
                return draw_list(c, t.apps, self.look, apps.len(), self.chosen, |i| Row {
                    mark: match &apps[i].icon {
                        Some(icon) => Mark::Icon(icon),
                        None => Mark::Picture(self.look.picture),
                    },
                    colour: if apps[i].works { self.look.colour } else { GREY },
                    text: &apps[i].title,
                    value: String::new(),
                });
            }
            List::Read(Ok(_)) => t.no_apps,
            List::Read(Err(FileError::NoCard)) => t.no_card,
            // No folder for them
            List::Read(Err(FileError::NotFound)) => t.no_apps,
            List::Read(Err(_)) => t.card_fails,
        };
        let title = match self.apps().get(self.chosen) {
            Some(app) if self.starts > 0 => &app.title,
            _ => t.apps,
        };
        c.round(Area::new(W / 2 - 42, 42, 84, 84), 22, self.look.colour);
        c.picture(self.look.picture, PictureSize::Large, W / 2, 84, BLACK);
        c.centred(&art::BIG, W / 2, 156, &art::BIG.fitted(title, W - 16), self.look.colour);
        c.centred(&art::TEXT, W / 2, 196, words, WHITE);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        let count = self.apps().len();
        if count == 0 || self.starts > 0 {
            return Action::None;
        }
        if let Some(step) = step_of(input) {
            self.chosen = round_trip(self.chosen, step, count);
            return Action::Draw;
        }
        match input {
            Input::Press(Button::Ok) if self.apps()[self.chosen].works => {
                self.starts = 1;
                Action::Draw
            }
            Input::Press(Button::Ok) => Action::Say(|t| t.app_fails),
            _ => Action::None,
        }
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        // One turn draws the screen that says so, the next does it
        match self.starts {
            0 => {}
            1 => {
                self.starts = 2;
                return Action::None;
            }
            _ => {
                let path = self.apps()[self.chosen].path.clone();
                cx.board.start_app(&path, self.chosen as u32);
                self.starts = 0;
                return Action::Say(|t| t.app_fails);
            }
        }
        match &mut self.list {
            List::Reading(shown @ false) => {
                *shown = true;
                Action::Draw
            }
            List::Reading(_) => {
                self.card = cx.card;
                let list = cx.board.files().apps();
                self.chosen = self.chosen.min(list.as_ref().map_or(0, |a| a.len().saturating_sub(1)));
                self.list = List::Read(list);
                Action::Draw
            }
            // Another card, or none
            List::Read(_) if self.card != cx.card => {
                self.list = List::Reading(false);
                Action::Draw
            }
            _ => Action::None,
        }
    }
}
