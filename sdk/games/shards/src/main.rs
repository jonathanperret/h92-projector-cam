//! Shards on the camera: the microphone, the buttons and the screen around the game in `core/`.
//!
//! A remote control plays it by sound ([`shards_core::receiver`]), or the camera's own buttons do. It is silent: its own
//! sound would disturb the microphone. It prints each change of a button with the time, and once a second the processor's
//! load, the samples lost, the pilot's level and the buttons held.
#![no_std]
#![no_main]

use games_kit::Held;
use games_shell::{Palette, Steps, held, turn};
use h92::chip::display::random;
use h92::prelude::*;
use h92::{microphone::Listening, usb};
use shards_core::receiver::{Change, Receiver};
use shards_core::{A, DOWN, Game, Input, LEFT, RIGHT, START, UP, colour};

h92::entry!(main);
h92::about!("Shards");

const RATE: u32 = 48_000;
const NAMES: [&str; 8] = ["left", "right", "up", "down", "A", "B", "C", "START"];

struct Remote<'a> {
    listening: Listening<'a>,
    receiver: Box<Receiver>,
    block: [i16; 480],
    /// Pressed since the last frame, even if let go since
    tapped: u8,
    /// Spent on it
    work: u64,
}
impl Remote<'_> {
    /// Takes what the microphone has heard.
    fn listen(&mut self) {
        loop {
            let start = Instant::now();
            let n = self.listening.read(&mut self.block);
            if n == 0 {
                return;
            }
            let there = self.receiver.is_there();
            self.receiver.add(&self.block[..n], |Change { button, pressed }| {
                self.tapped |= (pressed as u8) << button;
                let what = if pressed { "press" } else { "release" };
                println!(
                    "{what} {} at {} ms",
                    NAMES[button as usize],
                    Instant::now().as_micros() / 1000
                );
            });
            if there != self.receiver.is_there() {
                let what = if there { "gone" } else { "there" };
                println!("remote {what} at {} ms", Instant::now().as_micros() / 1000);
            }
            self.work += start.elapsed().0;
        }
    }
}

/// The camera's buttons as those of the remote.
fn camera(held: Held) -> u8 {
    let pairs = [
        (Held::LEFT, LEFT),
        (Held::RIGHT, RIGHT),
        (Held::UP, UP),
        (Held::DOWN, DOWN),
        (Held::OK, A),
        (Held::POWER, START),
    ];
    pairs.iter().filter(|(key, _)| held.has(*key)).map(|(_, b)| b).sum()
}

fn main(mut h: H92) {
    usb::leave_for_home_when_asked();
    let listening = match h.microphone.listen(RATE) {
        Ok(listening) => listening,
        Err(e) => {
            println!("failed: the microphone does not start: {e:?}");
            usb::leave_for_home()
        }
    };
    let mut remote = Remote {
        receiver: Box::new(Receiver::new(listening.millihertz())),
        listening,
        block: [0; 480],
        tapped: 0,
        work: 0,
    };
    // SAFETY: zeros are a frame. In place on the heap: it is too large for the stack
    let mut picture = unsafe { Box::<games_kit::Picture>::new_zeroed().assume_init() };
    let colours = Palette::new(colour);
    let mut game = Box::new(Game::new(random() << 15 | random()));
    let (mut steps, mut second) = (Steps::new(), Instant::now());
    let (mut frames, mut work) = (0, 0);
    println!("listens");
    while !game.quit {
        remote.listen();
        let start = Instant::now();
        let mut input = Input {
            remote: remote.receiver.held() | core::mem::take(&mut remote.tapped),
            pilot: remote.receiver.is_there().then(|| remote.receiver.pilot_db()),
            camera: camera(held(&mut h.keys)),
        };
        if input.pilot.is_none() {
            input.remote = 0;
        }
        let due = steps.due();
        for _ in 0..due {
            game.step(input);
        }
        if due == 0 {
            // For the next one
            remote.tapped = input.remote & !remote.receiver.held();
        }
        game.draw(&mut picture.0);
        turn(&picture, &colours, h.screen.frame());
        work += start.elapsed().0;
        // Not idle until the screen has sent the frame before
        while h.screen.is_busy() {
            remote.listen();
        }
        if let Err(e) = h.screen.swap() {
            println!("frame lost: {e:?}");
        }
        frames += 1;
        let passed = second.elapsed().0;
        if passed >= 1_000_000 {
            let names = NAMES.iter().enumerate();
            let held = remote.receiver.held();
            let names: Vec<&str> = names.filter(|(i, _)| held >> i & 1 != 0).map(|(_, n)| *n).collect();
            println!(
                "load {} % receiver, {} % game, {} frames, {} samples lost, pilot {} dB, held: {}",
                100 * remote.work / passed,
                100 * work / passed,
                frames,
                remote.listening.lost(),
                remote.receiver.pilot_db(),
                names.join(" ")
            );
            (remote.work, work, frames, second) = (0, 0, 0, Instant::now());
        }
    }
    drop(remote);
    usb::leave_for_home()
}
