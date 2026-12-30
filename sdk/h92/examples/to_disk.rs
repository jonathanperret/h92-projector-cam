//! Starts the stock firmware's disk at once, from the memory: for a program that cannot do it itself, such as the rescue
//! program (`tools/rescue.py run`).
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

fn main(_: H92) {
    h92::usb::restart_to_loader()
}
