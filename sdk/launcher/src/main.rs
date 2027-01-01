//! The launcher as an app of its own. When it ends, by the power button, the camera restarts.
#![no_std]
#![no_main]
use h92::prelude::*;
use h92_launcher::{Launcher, FOLDER};

h92::entry!(main, home);
h92::about!("Launcher");

fn main(mut h: H92) {
    Launcher::new(FOLDER).run(&mut h);
}
