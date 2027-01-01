//! Puts a new version from the card into the flash: checks the file, asks, writes.
use super::settings::draw_title;
use super::*;
use crate::battery::{level, Level};
use crate::board::{Cable, FileError, Reading};
use crate::update::{install, place, Header, Refusal, FILE, HEADER};
use alloc::vec;
use h92::buttons::Button;
use versions::Crc;

/// Of the battery's five
const STEPS_NEEDED: u8 = 3;
/// Read at once for the check: some 0.1 s
const PART: usize = 0x8000;
/// Between two pictures of the bar while the flash is written
const SHOW_EVERY: usize = 0x8000;

type File = Box<dyn Reading>;
enum Step {
    Look,
    Check {
        file: File,
        header: Header,
        done: usize,
        crc: Crc,
    },
    Ask {
        file: File,
        header: Header,
        yes: bool,
    },
    /// The answer was yes; `said` once the screen has shown so
    Write {
        file: File,
        header: Header,
        said: bool,
    },
    Done,
}

pub struct Update {
    look: Look,
    /// The card with the file: [`Context::card`]
    card: u32,
    step: Step,
}
impl Update {
    pub fn new(look: Look, card: u32) -> Update {
        Update {
            look,
            card,
            step: Step::Look,
        }
    }
}

fn open(board: &mut dyn Board) -> Result<(File, Header), Action> {
    let said = |words| Err(Action::BackSaying(words));
    if place(board.flash()).is_none() {
        return said(|t| t.not_here);
    }
    let mut file = match board.files().open(FILE) {
        Ok(file) => file,
        Err(FileError::NoCard) => return said(|t| t.no_card),
        Err(FileError::NotFound) => return said(|t| t.no_update),
        Err(_) => return said(|t| t.card_fails),
    };
    let mut start = [0; HEADER];
    if file.size() < HEADER as u64 {
        return said(|t| t.update_damaged);
    }
    if file.read_at(0, &mut start).is_err() {
        return said(|t| t.card_fails);
    }
    match Header::read(&start, file.size()) {
        Ok(header) => Ok((file, header)),
        Err(Refusal::Foreign) => said(|t| t.update_foreign),
        Err(Refusal::Damaged) => said(|t| t.update_damaged),
    }
}

/// Enough for the half minute that it takes, with much to spare
fn enough_power(board: &dyn Board) -> bool {
    board.cable() != Cable::None || level(board.battery()) >= Level::Step(STEPS_NEEDED)
}

fn draw_bar(c: &mut Canvas, colour: Colour, done: usize, all: usize) {
    let line = Area::new(40, 156, W - 80, 14);
    c.round(line, 7, NIGHT);
    let w = (line.w as usize * done / all.max(1)) as i32;
    c.round(Area::new(line.x, line.y, w.clamp(14, line.w), line.h), 7, colour);
}
fn draw_work(c: &mut Canvas, t: &Texts, look: Look, writes: bool, done: usize, all: usize) {
    draw_title(c, look, t.update);
    c.centred(&art::BIG, W / 2, 112, t.one_moment, WHITE);
    draw_bar(c, look.colour, done, all);
    if writes {
        c.centred(&art::TEXT, W / 2, 204, t.stay_on, RED);
    }
}

impl Screen for Update {
    fn draw(&self, c: &mut Canvas, v: &View) {
        let t = v.texts();
        match &self.step {
            Step::Look => draw_work(c, t, self.look, false, 0, 1),
            Step::Check { header, done, .. } => draw_work(c, t, self.look, false, *done, header.length()),
            Step::Ask { header, yes, .. } => {
                draw_title(c, self.look, t.update);
                draw_question(
                    c,
                    t,
                    &format!("{} {}{}", t.ask_update, header.version(), t.question_mark),
                    *yes,
                );
                c.centred(&art::TEXT, W / 2, 220, t.old_stays, GREY);
            }
            Step::Write { header, .. } => draw_work(c, t, self.look, true, 0, header.length()),
            Step::Done => {
                draw_title(c, self.look, t.update);
                c.picture(Picture::Check, PictureSize::Large, W / 2, 116, GREEN);
                c.centred(&art::TEXT, W / 2, 180, t.update_done, WHITE);
            }
        }
    }
    fn input(&mut self, input: Input, cx: &mut Context) -> Action {
        if matches!(self.step, Step::Done) && input == Input::Press(Button::Ok) {
            return Action::Back;
        }
        let Step::Ask { yes, .. } = &mut self.step else {
            return Action::None;
        };
        match input {
            Input::Press(Button::Left | Button::Right) => *yes = !*yes,
            Input::Press(Button::Ok) if !*yes => return Action::Back,
            Input::Press(Button::Ok) if !enough_power(cx.board) => return Action::BackSaying(|t| t.too_empty),
            Input::Press(Button::Ok) => {
                if let Step::Ask { file, header, .. } = core::mem::replace(&mut self.step, Step::Look) {
                    self.step = Step::Write {
                        file,
                        header,
                        said: false,
                    };
                }
            }
            _ => return Action::None,
        }
        Action::Draw
    }
    fn tick(&mut self, cx: &mut Context) -> Action {
        if self.card != cx.card {
            return Action::Back;
        }
        match &mut self.step {
            Step::Look => match open(cx.board) {
                Ok((file, header)) => {
                    self.step = Step::Check {
                        file,
                        header,
                        done: 0,
                        crc: Crc::new(),
                    }
                }
                Err(action) => return action,
            },
            Step::Check {
                file,
                header,
                done,
                crc,
            } => {
                let mut part = vec![0; PART.min(header.length() - *done)];
                if file.read_at((HEADER + *done) as u64, &mut part).is_err() {
                    return Action::BackSaying(|t| t.card_fails);
                }
                crc.add(&part);
                *done += part.len();
                if *done == header.length() {
                    if crc.value() != header.crc() {
                        return Action::BackSaying(|t| t.update_damaged);
                    }
                    if let Step::Check { file, header, .. } = core::mem::replace(&mut self.step, Step::Look) {
                        self.step = Step::Ask {
                            file,
                            header,
                            yes: false,
                        };
                    }
                }
            }
            Step::Ask { .. } | Step::Done => return Action::None,
            Step::Write { said, .. } if !*said => *said = true,
            // In one go: no button and no time-out can come between
            Step::Write { file, header, .. } => {
                let (t, look, all) = (cx.settings.texts(), self.look, header.length());
                let mut shown = 0;
                let done = install(file.as_mut(), header, cx.board, &mut |board, done| {
                    if done - shown < SHOW_EVERY && done < all {
                        return;
                    }
                    shown = done;
                    let mut c = Canvas(board.frame());
                    c.clear(BLACK);
                    draw_work(&mut c, t, look, true, done, all);
                    board.show();
                });
                if done.is_err() {
                    return Action::BackSaying(|t| t.update_fails);
                }
                self.step = Step::Done;
            }
        }
        Action::Draw
    }
    fn allows_projector(&self) -> bool {
        false
    }
    fn keeps_awake(&self) -> bool {
        !matches!(self.step, Step::Ask { .. } | Step::Done)
    }
}
