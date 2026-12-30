//! JPEG files: one read by the chip's codec and shown, small and whole, then a picture drawn, made into a file and read
//! again. The serial output tells how long each step takes.
#![no_std]
#![no_main]
use embedded_graphics::primitives::{Circle, PrimitiveStyle, Rectangle};
use h92::image::{jpeg_size, Error};
use h92::prelude::*;

h92::entry!(main);

/// 250 x 187, 4:2:2, with restart markers
static FILE: &[u8] = include_bytes!("picture.jpg");

fn main(mut h: H92) {
    if let Err(e) = show(&mut h) {
        println!("error: {e:?}");
    }
    while h.keys.wait() != Key::Power {}
}

fn show(h: &mut H92) -> Result<(), Error> {
    let start = Instant::now();
    let picture = h.images.decode_jpeg(FILE)?;
    println!("{:?} read in {} us", jpeg_size(FILE)?, start.elapsed().0);
    let left = Rectangle::new(Point::zero(), Size::new(160, 240));
    h.screen.draw_image(&picture, picture.fit(left));

    // The file again, larger than it is, for the other half
    let mut large = h.images.decode_jpeg_to(FILE, 640, 480)?;
    Circle::with_center(Point::new(320, 240), 200)
        .into_styled(PrimitiveStyle::with_fill(Rgb565::YELLOW))
        .draw(&mut large)
        .ok();
    let start = Instant::now();
    let file = h.images.encode_jpeg(&large, 85)?;
    println!(
        "640 x 480 made in {} us: {} bytes at {:p}",
        start.elapsed().0,
        file.len(),
        file.as_ptr()
    );
    let again = h.images.decode_jpeg_to(&file, 160, 120)?;
    h.screen
        .draw_image(&again, Rectangle::new(Point::new(160, 60), Size::new(160, 120)));
    // The chip's scaler from RGB565, which the stock firmware never uses
    let small = h.images.scale(&picture, 60, 45)?;
    h.screen
        .draw_image(&small, Rectangle::new(Point::new(210, 190), small.size()));
    h.screen.show()?;

    // A file cut off in the middle of its picture, and one that is damaged: each gives a picture or an error
    let cut = h.images.decode_jpeg(&FILE[..FILE.len() / 2]).map(|i| i.width());
    let mut damaged = FILE.to_vec();
    for i in (1000..damaged.len()).step_by(97) {
        damaged[i] ^= 0x55;
    }
    let damaged = h.images.decode_jpeg(&damaged).map(|i| i.width());
    println!("cut: {cut:?}, damaged: {damaged:?}");
    // The heap has room for all of it again
    println!("done, {} bytes free", h92::heap_free());
    Ok(())
}
