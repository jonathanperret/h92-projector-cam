//! The microphone: a bar shows how loud it is; the check mark records a second and plays it. The power button ends it.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::Text;
use h92::prelude::*;

h92::entry!(main);

const RATE: u32 = 16_000;

/// The highest and the lowest sample, one from the other.
fn swing(samples: &[i16]) -> u32 {
    let (low, high) = samples
        .iter()
        .fold((i16::MAX, i16::MIN), |(l, h), s| (l.min(*s), h.max(*s)));
    (high as i32 - low as i32).max(0) as u32
}

fn show(screen: &mut Screen, text: &str, swing: u32) {
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    screen.clear(Rgb565::BLACK).ok();
    Text::new(text, Point::new(20, 50), style).draw(screen).ok();
    Rectangle::new(Point::new(20, 180), Size::new(swing * 280 / 65_535, 30))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::GREEN))
        .draw(screen)
        .ok();
    screen.swap().unwrap();
}

fn main(mut h: H92) {
    let mut block = [0; 1600];
    loop {
        // The meter, until a button is pressed
        let mut listening = h.microphone.listen(RATE).expect("the microphone starts");
        let mut n = 0;
        let button = loop {
            match h.buttons.poll() {
                Some(Event::Pressed(button)) => break button,
                _ if n < block.len() => n += listening.read(&mut block[n..]),
                _ => {
                    n = 0;
                    let loud = swing(&block);
                    show(&mut h.screen, &format!("Check mark: record\n\nswing {loud}"), loud);
                }
            }
        };
        drop(listening);
        match button {
            Button::Power => return,
            Button::Ok => record(&mut h),
            _ => {}
        }
    }
}

/// Records a second and plays it.
fn record(h: &mut H92) {
    show(&mut h.screen, "Recording...", 0);
    let mut second = vec![0; RATE as usize];
    let start = Instant::now();
    if let Err(e) = h.microphone.record(&mut second, RATE) {
        return println!("no sound comes in: {e:?}");
    }
    let ms = start.elapsed().as_millis();
    // Upward passages through the middle: the pitch of a pure tone
    let ups = second.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
    println!("recorded in {ms} ms, swing {}, {ups} Hz", swing(&second));
    let voice = h.sound.play(second, RATE);
    show(&mut h.screen, "Playing...", 0);
    while voice.is_playing() {}
}
