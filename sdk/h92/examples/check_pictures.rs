//! Checks the image sensor, the scalers and the JPEG codecs on the camera itself: each line says what came out and what
//! it should be. It makes no sound and writes nothing to the flash. Any button ends it.
//!
//! **Aim at something lit, with colours, that does not move, and hold the camera still**: half a minute.
//!
//! In the emulator five lines say NO: its sensor gives 30 pictures a second, does not follow its settings, and shows the
//! same scene in 960 x 720 and in 1280 x 720.
#![no_std]
#![no_main]
use h92::image::{Error, Image};
use h92::prelude::*;
use h92::screen::{HEIGHT, WIDTH};
use h92::sensor::{Balance, Exposure, Size};
use report::Report;

mod report;

h92::entry!(main);

/// 250 x 187, made by another program
static FILE: &[u8] = include_bytes!("picture.jpg");

type Colour = [i32; 3];
const CELLS: (usize, usize) = (16, 12);

fn colour(p: u16) -> Colour {
    let p = p as i32;
    [p >> 8 & 0xF8, p >> 3 & 0xFC, p << 3 & 0xF8]
}

/// The mean colours of 16 x 12 cells of an area: x, y, width, height. Noise and small shifts do not count much.
fn cells(pixels: &[u16], line: usize, (x0, y0, w, h): (usize, usize, usize, usize)) -> Vec<Colour> {
    let mut out = vec![];
    let (cw, ch) = (w / CELLS.0, h / CELLS.1);
    for cell in 0..CELLS.0 * CELLS.1 {
        let (x, y) = (x0 + cell % CELLS.0 * cw, y0 + cell / CELLS.0 * ch);
        let mut sum = [0; 3];
        for row in pixels.chunks_exact(line).skip(y).take(ch) {
            for p in &row[x..x + cw] {
                sum.iter_mut().zip(colour(*p)).for_each(|(s, c)| *s += c);
            }
        }
        out.push(sum.map(|s| s / (cw * ch) as i32));
    }
    out
}
fn whole(image: &Image) -> Vec<Colour> {
    let (w, h) = (image.width(), image.height());
    cells(image.pixels(), w, (0, 0, w, h))
}
/// Mean difference of the cells; `swap`: with red and blue exchanged in one.
fn difference(a: &[Colour], b: &[Colour], swap: bool) -> i32 {
    let order = if swap { [2, 1, 0] } else { [0, 1, 2] };
    let sum: i32 = a
        .iter()
        .zip(b)
        .map(|(a, b)| (0..3).map(|i| (a[i] - b[order[i]]).abs()).sum::<i32>())
        .sum();
    sum / (3 * a.len() as i32)
}
fn mean(cells: &[Colour]) -> Colour {
    [0, 1, 2].map(|i| cells.iter().map(|c| c[i]).sum::<i32>() / cells.len() as i32)
}

/// A mark that a picture is most unlikely to have at this place.
fn mark(i: usize) -> u16 {
    ((i as u32).wrapping_mul(2_654_435_761) >> 16) as u16
}

/// Lets `n` pictures go by and gives the cells of the next.
fn after(h: &mut H92, n: usize) -> Result<Vec<Colour>, Error> {
    for _ in 0..n {
        h.sensor.next_frame(&mut h.i2c)?;
    }
    let rows = h.sensor.next_frame(&mut h.i2c)?;
    Ok(cells(&rows.0, WIDTH, (0, 0, WIDTH, HEIGHT)))
}

fn watch(h: &mut H92, seconds: u64) -> Result<(), Error> {
    let start = Instant::now();
    while start.elapsed() < Micros::from_secs(seconds) {
        h.screen.show_rows(h.sensor.next_frame(&mut h.i2c)?)?;
    }
    Ok(())
}

/// Files and sizes, without the sensor: a drawing of four colours, whose every pixel is known.
fn files(h: &mut H92, report: &mut Report) -> Result<(), Error> {
    let mut drawing = Image::new(320, 240)?;
    for (i, p) in drawing.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (i % 320, i / 320);
        *p = match (x < 160, y < 120) {
            (true, true) => 0xF800,
            (false, true) => 0x07E0,
            (true, false) => 0x001F,
            _ => ((x / 10) << 11 | (y / 4) << 5) as u16,
        };
    }
    let want = whole(&drawing);

    let read = h.images.decode_jpeg_to(FILE, 320, 240)?;
    // Its corners are red, green, blue and white
    let corner = |x: usize, y: usize| colour(read.pixels()[y * 320 + x]);
    let corners = [corner(10, 10), corner(310, 10), corner(10, 230), corner(310, 230)];
    let right = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3]];
    let off = difference(&corners, &right, false);
    report.result(h, off < 16, format!("JPEG read: off by {off}: under 16"));

    let small = h.images.scale(&drawing, 160, 120)?;
    let off = difference(&whole(&small), &want, false);
    report.result(h, off < 8, format!("RGB565 scaled: off by {off}: under 8"));

    let start = Instant::now();
    let file = h.images.encode_jpeg(&drawing, 90)?;
    let ms = start.elapsed().as_millis();
    let again = whole(&h.images.decode_jpeg(&file)?);
    let (off, swapped) = (difference(&again, &want, false), difference(&again, &want, true));
    report.result(h, off < 10, format!("JPEG made: off by {off}: under 10"));
    report.line(
        h,
        Rgb565::WHITE,
        format!("   red as blue {swapped}; {} B, {ms} ms", file.len()),
    );
    Ok(())
}

/// Live pictures: their pace, and whether each is complete in its own memory.
fn live(h: &mut H92, report: &mut Report) -> Result<(), Error> {
    h.sensor.next_frame(&mut h.i2c)?;
    let start = Instant::now();
    for _ in 0..75 {
        h.sensor.next_frame(&mut h.i2c)?;
    }
    let tenths = 750_000_000 / start.elapsed().0.max(1);
    let text = format!("{}.{} pictures/s: 25", tenths / 10, tenths % 10);
    report.result(h, tenths.abs_diff(250) <= 10, text);

    // Each picture is covered with marks after use: those still there when its memory comes again were not written
    let (mut most, mut from, mut to) = (0, HEIGHT, 0);
    for n in 0..30 {
        let rows = h.sensor.next_frame(&mut h.i2c)?;
        let mut left = 0;
        for (i, p) in rows.0.iter_mut().enumerate() {
            // The first ones have not been marked yet
            if n >= 3 && *p == mark(i) {
                left += 1;
                (from, to) = (from.min(i / WIDTH), to.max(i / WIDTH));
            }
            *p = mark(i);
        }
        most = most.max(left);
    }
    report.result(h, most < 100, format!("live: {most} pixels old: under 100"));
    if most >= 100 {
        report.line(h, Rgb565::WHITE, format!("   in lines {from} to {to}"));
    }
    Ok(())
}

/// The photo, and the whole width of the sensor, against a live picture. Exposure and balance stay the same.
fn sizes(h: &mut H92, report: &mut Report) -> Result<(), Error> {
    let middle = after(h, 8)?;
    let start = Instant::now();
    let file = h.sensor.take_photo(90)?;
    let ms = start.elapsed().as_millis();
    let photo = whole(&h.images.decode_jpeg_to(&file, 320, 240)?);
    let off = difference(&photo, &middle, false);
    report.result(h, off < 12, format!("photo: off by {off}: under 12, {ms} ms"));

    match h.sensor.start(&mut h.i2c, Size::Whole) {
        Ok(()) => {
            for _ in 0..8 {
                h.sensor.next_frame(&mut h.i2c)?;
            }
            let rows = h.sensor.next_frame(&mut h.i2c)?;
            // 320 x 180 from line 30 on, and of them the middle that the other size shows
            let off = difference(&cells(&rows.0, WIDTH, (40, 30, 240, 180)), &middle, false);
            report.result(h, off < 16, format!("1280 x 720: off by {off}: under 16"));
        }
        Err(e) => report.result(h, false, format!("1280 x 720: {e:?}")),
    }
    if let Err(e) = h.sensor.start(&mut h.i2c, Size::Middle) {
        report.result(h, false, format!("960 x 720 again: {e:?}"));
        return Err(Error::TimedOut);
    }
    Ok(())
}

/// Whether the picture follows the settings: twice the light, twice the gain, more red, more blue.
fn settings(h: &mut H92, report: &mut Report, (e, b): (Exposure, Balance)) -> Result<(), Error> {
    let with = |h: &mut H92, e: Exposure, b: Balance| {
        h.sensor
            .set_exposure(&mut h.i2c, Some(e))
            .map_err(|_| Error::TimedOut)?;
        h.sensor.set_balance(Some(b));
        after(h, 6).map(|c| mean(&c))
    };
    let less = Exposure {
        lines: (e.lines / 2).max(1),
        ..e
    };
    let (dark, light) = (with(h, less, b)?[1], with(h, e, b)?[1]);
    let good = light * 10 > dark * 11;
    report.result(h, good, format!("2 x lines: green {dark} to {light}: more"));

    // The same light with the gain at 1, then twice as much of it
    let lines = (e.lines as u32 * e.gain as u32 / 32).clamp(1, 752) as u16;
    let (dark, light) = (
        with(h, Exposure { lines, gain: 16 }, b)?[1],
        with(h, Exposure { lines, gain: 32 }, b)?[1],
    );
    let good = light * 10 > dark * 11;
    report.result(h, good, format!("2 x gain: green {dark} to {light}: more"));

    let [red, _, blue] = with(h, e, Balance { red: 0x90, blue: 0x90 })?;
    let more_red = with(h, e, Balance { red: 0x120, blue: 0x90 })?;
    let more_blue = with(h, e, Balance { red: 0x90, blue: 0x120 })?;
    let (r, b) = (more_red[0] - red, more_blue[2] - blue);
    let good = r > 8 && b > 8 && r > more_red[2] - blue && b > more_blue[0] - red;
    report.result(h, good, format!("2 x red, 2 x blue: +{r}, +{b}: over 8"));
    Ok(())
}

fn sensor(h: &mut H92, report: &mut Report) -> Result<(), Error> {
    let start = Instant::now();
    if let Err(e) = h.sensor.start(&mut h.i2c, Size::Middle) {
        report.result(h, false, format!("sensor: {e:?}"));
        return Ok(());
    }
    let ms = start.elapsed().as_millis();
    // Time to aim, and for exposure and balance to settle
    watch(h, 5)?;
    let now = mean(&after(h, 0)?);
    let green = now[1];
    let text = format!("mean {now:?}: green 80 to 140");
    report.result(h, (80..=140).contains(&green), text);
    live(h, report)?;
    // Where they are now, held from here on
    let (e, b) = h.sensor.settings().ok_or(Error::TimedOut)?;
    h.sensor
        .set_exposure(&mut h.i2c, Some(e))
        .map_err(|_| Error::TimedOut)?;
    h.sensor.set_balance(Some(b));
    report.line(
        h,
        Rgb565::WHITE,
        format!("   {} lines x {}, {:#x} {:#x}, {ms} ms", e.lines, e.gain, b.red, b.blue),
    );
    sizes(h, report)?;
    settings(h, report, (e, b))
}

fn main(mut h: H92) {
    let mut report = Report::new();
    if let Err(e) = files(&mut h, &mut report) {
        report.result(&mut h, false, format!("files: {e:?}"));
    }
    report.line(
        &mut h,
        Rgb565::YELLOW,
        String::from(">> aim at something lit, hold still"),
    );
    sleep(Micros::from_secs(2));
    if let Err(e) = sensor(&mut h, &mut report) {
        report.result(&mut h, false, format!("sensor: {e:?}"));
    }
    h.sensor.stop(&mut h.i2c);
    report.line(&mut h, Rgb565::YELLOW, String::from("done: any button"));
    h.buttons.wait();
}
