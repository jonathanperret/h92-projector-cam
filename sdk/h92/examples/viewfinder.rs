//! What the image sensor sees, live on the screen. Right: the sensor's whole picture, or its middle. Left: the exposure
//! by hand, longer each time, and then automatic again. The serial output tells the pace and the settings.
#![no_std]
#![no_main]
use h92::image::Error;
use h92::prelude::*;
use h92::sensor::{Exposure, Size};

h92::entry!(main);

fn main(mut h: H92) {
    let mut size = Size::Middle;
    let mut lines = 0;
    loop {
        if let Err(e) = h.sensor.start(&mut h.i2c, size) {
            println!("the sensor does not start: {e:?}");
            sleep(Micros::from_secs(1));
            continue;
        }
        println!("started: {size:?}");
        match watch(&mut h, &mut lines) {
            Ok(Button::Right) => {
                size = match size {
                    Size::Middle => Size::Whole,
                    Size::Whole => Size::Middle,
                }
            }
            Ok(_) => return,
            Err(e) => println!("no picture: {e:?}"),
        }
    }
}

/// Shows pictures until a button other than Left is pressed.
fn watch(h: &mut H92, lines: &mut u16) -> Result<Button, Error> {
    let (mut since, mut pictures) = (Instant::now(), 0);
    loop {
        h.screen.show_rows(h.sensor.next_frame(&mut h.i2c)?)?;
        pictures += 1;
        if since.elapsed() >= Micros::from_secs(1) {
            println!(
                "{pictures} pictures in {} ms; {:?}",
                since.elapsed().as_millis(),
                h.sensor.settings()
            );
            (since, pictures) = (Instant::now(), 0);
        }
        match h.buttons.poll_settled() {
            Some(Event::Pressed(Button::Left)) => {
                *lines = (*lines + 188) % 940;
                let by_hand = (*lines > 0).then_some(Exposure {
                    lines: *lines,
                    gain: 16,
                });
                h.sensor.set_exposure(&mut h.i2c, by_hand).ok();
            }
            Some(Event::Pressed(button)) => return Ok(button),
            _ => {}
        }
    }
}
