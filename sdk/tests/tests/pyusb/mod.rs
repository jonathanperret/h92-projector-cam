//! A program of `tools/` that uses pyusb, with the emulated camera at the other end.
use h92_app_tests::{Camera, SECOND};
use h92emu::computer::{Speed, Transfer};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Answers `tests/pyusb/usb/core.py`, which stands for pyusb.
fn serve(c: &mut Camera, port: &mut UnixStream) -> bool {
    let mut head = [0; 22];
    if let Err(e) = port.read_exact(&mut head) {
        assert_eq!(e.kind(), ErrorKind::UnexpectedEof);
        return false;
    }
    let word = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap());
    let setup: [u8; 8] = head[2..10].try_into().unwrap();
    let (n, seconds) = (word(10) as usize, word(14) as f64 / 1e3);
    let mut data = vec![0; word(18) as usize];
    port.read_exact(&mut data).unwrap();
    let answer = match head[0] {
        0 => Ok(match &c.m.bus.per.usb.host.device {
            Some(d) if [d.id().0, d.id().1].map(u16::to_le_bytes).concat() == setup[..4] => {
                let mut a = vec![if d.speed == Speed::High { 3 } else { 2 }];
                a.extend(d.strings[1].as_ref().unwrap().bytes());
                a
            }
            _ => vec![],
        }),
        1 => c.m.usb_transfer(0, Transfer::Control(setup, data), seconds),
        2 => c.m.usb_in(head[1], n, seconds),
        3 => c.m.usb_out(head[1], &data, seconds),
        4 => {
            c.m.usb_until(seconds, |_| false).unwrap();
            Ok(vec![])
        }
        _ => Ok((c.m.cpu.steps * 1_000_000 / SECOND).to_le_bytes().into()),
    };
    let (good, d) = match answer {
        Ok(d) => (1u32, d),
        Err(e) => (0, format!("{e:?}").into_bytes()),
    };
    port.write_all(&good.to_le_bytes()).unwrap();
    port.write_all(&(d.len() as u32).to_le_bytes()).unwrap();
    port.write_all(&d).unwrap();
    true
}

/// Runs a program of `tools/`, whose pyusb is the emulator's computer. It must end well.
pub fn tool(c: &mut Camera, name: &str, arguments: &[&str]) {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::temp_dir().join(format!("h92-pyusb-{}", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let python = Command::new("python3")
        .arg("-Bu")
        .arg(here.join("../../tools").join(name))
        .args(arguments)
        .env("PYTHONPATH", here.join("tests/pyusb"))
        .env("H92_PORT", &path)
        // More than the probe's pattern of 64 KiB, so that it starts over
        .env("H92_TEST_BYTES", (256 << 10).to_string())
        .stdout(Stdio::inherit())
        .spawn()
        .unwrap();
    let (mut port, _) = listener.accept().unwrap();
    while serve(c, &mut port) {}
    let _ = std::fs::remove_file(path);
    let done = python.wait_with_output().unwrap();
    assert!(done.status.success());
}
