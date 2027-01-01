//! Sounds from the buttons: a tone, a chord, samples, an engine whose pitch goes up while the button is held, and music
//! made on the way. The power button ends it.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use h92::prelude::*;
use h92::sound::Samples;

h92::entry!(main);

const RATE: u32 = 16_000;
/// Half-seconds of a tune, in Hz
const TUNE: [u32; 8] = [262, 330, 392, 523, 392, 330, 262, 196];

/// A blow: noise that dies away in a quarter of a second.
fn blow() -> Samples {
    let mut seed = 1u32;
    let noise = (0..RATE as i32 / 4).rev().map(|left| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((seed >> 16) as i16 as i32 / 3 * left / (RATE as i32 / 4)) as i16
    });
    noise.collect::<Vec<i16>>().into()
}

/// A square wave that plays the tune, block by block, in the interrupt.
fn tune() -> impl FnMut(&mut [i16]) -> bool + Send {
    let (mut at, mut phase) = (0u32, 0u32);
    move |block| {
        for s in block {
            let hz = TUNE[(at / (RATE / 2)) as usize % TUNE.len()];
            phase = phase.wrapping_add(hz * (u32::MAX / RATE));
            *s = if phase >> 31 == 0 { 3000 } else { -3000 };
            at += 1;
        }
        at < TUNE.len() as u32 * RATE / 2
    }
}

fn main(mut h: H92) {
    let blow = blow();
    static MOTOR: [i16; 8] = [-6000, -2000, 3000, 6000, 1000, 4000, -1000, -5000];
    let mut engine: Option<Voice> = None;
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    // One of each, so that something is heard at once
    h.sound.tone(440, 500);
    loop {
        while let Some(event) = h.buttons.poll() {
            match event {
                Event::Pressed(Button::Left) => _ = h.sound.tone(440, 200),
                Event::Pressed(Button::Right) => {
                    for hz in [523, 659, 784] {
                        h.sound.tone(hz, 600);
                    }
                }
                Event::Pressed(Button::Shutter) => _ = h.sound.play(&blow, RATE),
                Event::Pressed(Button::Ok) => _ = h.sound.stream(tune()),
                Event::Pressed(Button::Projector) => {
                    let how = Play {
                        looping: true,
                        ..Play::at(400)
                    };
                    engine = Some(h.sound.play_with(&MOTOR, how));
                }
                Event::Released(Button::Projector, _) => {
                    if let Some(engine) = engine.take() {
                        engine.stop()
                    }
                }
                Event::Released(Button::Power, _) => return,
                _ => {}
            }
        }
        if let Some(engine) = engine {
            engine.set_rate(400 + h.buttons.held_for().as_millis() as u32 / 2);
        }
        h.screen.clear(Rgb565::BLACK).ok();
        let text = format!(
            "Left: tone\nRight: chord\nCamera: blow\nProjector: engine\nCheck mark: tune\n\nmixer {} / 1000",
            h.sound.load()
        );
        Text::new(&text, Point::new(20, 50), style).draw(&mut h.screen).ok();
        h.screen.swap().unwrap();
    }
}
