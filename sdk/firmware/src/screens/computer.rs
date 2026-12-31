//! The card as a disk of the computer.
use super::*;
use crate::alarm::Watch;
use crate::art;
use crate::draw::{Area, PictureSize, W};
use h92::keys::Key;

enum State {
    /// Drawn first, since nothing else happens while the card is lent
    About(u8),
    NoCard,
    /// USB has been used since the start
    Refused,
}
pub struct Computer {
    look: Look,
    state: State,
}
impl Computer {
    pub fn new(look: Look) -> Computer {
        Computer {
            look,
            state: State::About(0),
        }
    }
}

impl Screen for Computer {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        let (first, second) = match self.state {
            State::About(_) => (t.plug_in, t.eject),
            State::NoCard => (t.no_card, ""),
            State::Refused => (t.off_and_on, ""),
        };
        c.round(Area::new(W / 2 - 42, 36, 84, 84), 22, self.look.colour);
        c.picture(self.look.picture, PictureSize::Large, W / 2, 78, BLACK);
        c.centred(&art::BIG, W / 2, 146, t.computer, self.look.colour);
        c.centred(&art::TEXT, W / 2, 182, first, WHITE);
        c.centred(&art::TEXT, W / 2, 210, second, GREY);
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        match input {
            Input::Press(Key::Ok | Key::Left) => Action::Back,
            _ => Action::None,
        }
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        match self.state {
            State::About(0) => {
                self.state = match cx.board.files().present() {
                    true => State::About(1),
                    false => State::NoCard,
                };
                Action::Draw
            }
            State::About(_) => {
                let alarm = Watch::new(cx.settings.alarm, cx.date, cx.board.armed());
                if cx.board.lend_card(alarm, tools::alarm::volume(cx.settings)) {
                    return Action::Back;
                }
                self.state = State::Refused;
                Action::Draw
            }
            _ => Action::None,
        }
    }
    /// The lamp and the computer's own light are one too many, and the battery would not last
    fn allows_projector(&self) -> bool {
        false
    }
}
