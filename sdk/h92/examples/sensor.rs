//! I2C: wakes the image sensor and asks its number. Any button ends it.
#![no_std]
#![no_main]
use embedded_graphics::mono_font::{ascii::FONT_10X20, MonoTextStyle};
use embedded_graphics::text::Text;
use embedded_hal::i2c::I2c;
use h92::chip::i2c::I2cError;
use h92::prelude::*;
use h92::sensor;

h92::entry!(main);

fn identify(h: &mut H92) -> Result<[u8; 3], I2cError> {
    sensor::awaken(&mut h.i2c)?;
    let mut id = [0; 3];
    for (value, register) in id.iter_mut().zip(0x09..) {
        h.i2c
            .write_read(sensor::ADDRESS, &[register], core::slice::from_mut(value))?;
    }
    Ok(id)
}

fn main(mut h: H92) {
    let text = match identify(&mut h) {
        Ok(id) => format!("image sensor: {id:02x?}"),
        Err(e) => format!("image sensor: {e:?}"),
    };
    println!("{text}");
    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    h.screen.clear(Rgb565::BLACK).ok();
    Text::new(&text, Point::new(10, 120), style).draw(&mut h.screen).ok();
    h.screen.swap().unwrap();
    h.buttons.wait();
}
