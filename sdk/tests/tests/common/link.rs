//! A program of `tools/` that talks to the link, with the emulated camera at the other end.
use h92_app_tests::{Camera, SECOND};
use h92emu::computer::{Device, Failure};
use h92emu::machine::Machine;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// One request of the program on the computer, if there is one: `Test` in `tools/usb_link.py`
fn serve(c: &mut Camera, s: &mut UnixStream) -> bool {
    let mut setup = [0; 8];
    match s.read(&mut setup) {
        Ok(8) => {}
        Ok(_) => return false,
        // The tool was stopped before it read an answer: Linux says so, macOS gives an end of file
        Err(e) if e.kind() == ErrorKind::ConnectionReset => return false,
        Err(e) => {
            assert_eq!(e.kind(), ErrorKind::WouldBlock);
            return false;
        }
    }
    s.set_nonblocking(false).unwrap();
    // The link has the last interface of an app
    let Some(device) = c.m.bus.per.usb.host.device.clone() else {
        let _ = s.write_all(&[2, 0, 0, 0, 0]);
        s.set_nonblocking(true).unwrap();
        return true;
    };
    setup[4] = interface(&device);
    let outcome = if setup[0] & 0x80 != 0 {
        c.m.control_in(setup)
    } else {
        let mut d = vec![0; u16::from_le_bytes([setup[6], setup[7]]) as usize];
        s.read_exact(&mut d).unwrap();
        c.m.control_out(setup[..6].try_into().unwrap(), &d)
    };
    let (state, d) = match outcome {
        Ok(d) => (0, d),
        Err(Failure::Stall) => (1, vec![]),
        Err(e) => {
            println!("request {setup:x?}: {e:?}");
            (2, vec![])
        }
    };
    // The program may have been killed
    let _ = s.write_all(&[&[state], &(d.len() as u32).to_le_bytes()[..], &d].concat());
    s.set_nonblocking(true).unwrap();
    true
}
/// The number of the link's interface
pub fn interface(d: &Device) -> u8 {
    let c = &d.configuration;
    let mut at = 0;
    while c[at + 1] != 4 || c[at + 5..at + 7] != [0xff, 0x92] {
        at += c[at] as usize;
    }
    c[at + 2]
}
/// Runs a tool until it ends, or until `stop`, which is given the number of requests so far; whether it says that all went well, and what it printed.
pub fn tool_until(c: &mut Camera, args: &[&str], stop: impl Fn(&Machine, usize) -> bool) -> (bool, String) {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let name = format!("h92r-{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(name);
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut python = Command::new("python3")
        .arg("-Bu")
        .arg(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tools")
                .join(args[0]),
        )
        .args(&args[1..])
        .env("H92_LINK", &path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut port, mut served): (Option<UnixStream>, _) = (None, 0);
    while python.try_wait().unwrap().is_none() {
        if stop(&c.m, served) {
            python.kill().unwrap();
        }
        match &mut port {
            Some(p) => match serve(c, p) {
                true => served += 1,
                false => c.run(SECOND / 1000),
            },
            None => {
                port = listener.accept().ok().map(|(p, _)| p);
                if let Some(p) = &port {
                    p.set_nonblocking(true).unwrap();
                }
            }
        }
    }
    let _ = std::fs::remove_file(path);
    let done = python.wait_with_output().unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}
