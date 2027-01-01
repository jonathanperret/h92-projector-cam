//! Takes a photo with OK or the camera's button, and shows it for a while. It makes no sound.
#![no_std]
#![no_main]
use embedded_graphics::primitives::Rectangle;
use h92::image::Error;
use h92::prelude::*;
use h92::sensor::Size;

h92::entry!(main);

fn main(mut h: H92) {
    if let Err(e) = h.sensor.start(&mut h.i2c, Size::Middle) {
        println!("the sensor does not start: {e:?}");
        return;
    }
    println!("ready");
    loop {
        if let Err(e) = step(&mut h) {
            println!("error: {e:?}");
            let _ = h.sensor.start(&mut h.i2c, Size::Middle);
        }
    }
}

fn step(h: &mut H92) -> Result<(), Error> {
    h.screen.show_rows(h.sensor.next_frame(&mut h.i2c)?)?;
    if !matches!(h.buttons.poll(), Some(Event::Pressed(Button::Ok | Button::Shutter))) {
        return Ok(());
    }
    let start = Instant::now();
    let file = h.sensor.take_photo(90)?;
    println!(
        "photo: {} bytes at {:p}, {} ms",
        file.len(),
        file.as_ptr(),
        start.elapsed().as_millis()
    );
    // Smaller than the live picture, so that they can be told apart
    let photo = h.images.decode_jpeg_to(&file, 240, 180)?;
    h.screen.clear(Rgb565::BLACK).ok();
    let middle = Rectangle::with_center(h.screen.bounding_box().center(), photo.size());
    h.screen.draw_image(&photo, middle);
    h.screen.show()?;
    sleep(Micros::from_secs(2));
    Ok(())
}
