//! An app that leaves its place to another program while the image sensor sends pictures.
#![no_std]
#![no_main]
use h92::prelude::*;
use h92::program::Program;
use h92::sensor::Size;

h92::entry!(main);
h92::about!("Sensor on");

fn main(mut h: H92) {
    let _serial = h.usb.serial();
    h.sensor.start(&mut h.i2c, Size::Middle).unwrap();
    println!("sensor: on");
    loop {
        // From here on the driver is not dropped: only `exec` can stop it
        let picture = h.sensor.next_frame(&mut h.i2c).unwrap();
        h.screen.show_rows(picture).unwrap();
        if h.buttons.poll() == Some(Event::Pressed(Button::Ok)) {
            let next = h.card.mount().unwrap().open("APPS/HELLO.ELF").unwrap();
            h92::exec::start(Program::read(next).unwrap(), 0);
        }
    }
}
