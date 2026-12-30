//! The stock firmware's My music, and what reaches the sound output.
use h92emu::machine::{Machine, Stop};

/// 5 s of silence for the card: MPEG-1 layer III, 128 kbit/s, 44100 Hz
pub fn song() -> (String, Vec<u8>) {
    let mut frame = vec![0u8; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0xC0]);
    ("MP3/A.MP3".into(), frame.repeat(200))
}

/// From the home menu to the first song of the card, which plays for a second
pub fn open_music(m: &mut Machine) {
    const OK: u32 = 1;
    const RIGHT: u32 = 8;
    for (key, seconds) in [
        (RIGHT, 0.6),
        (RIGHT, 0.6),
        (RIGHT, 0.6),
        (OK, 2.0),
        (OK, 2.0),
        (OK, 1.0),
    ] {
        m.hold(Some(key));
        assert_eq!(m.run_for(0.2), Stop::Limit);
        m.hold(None);
        assert_eq!(m.run_for(seconds), Stop::Limit);
    }
}

/// Whether the last stage was switched on, and the volume raised, since the log of accesses was cleared
fn output(m: &Machine) -> (bool, bool) {
    let any = |register: u32, bits: u32| {
        let entries = m.bus.log.entries.iter();
        let mut writes = entries
            .filter(|((a, write, ..), _)| *write && *a == register)
            .flat_map(|(_, e)| &e.values)
            .peekable();
        assert!(writes.peek().is_some(), "nothing written at {register:#x}");
        writes.any(|v| v & bits != 0)
    };
    (any(0xC00E_0000, 0xF), any(0xC00E_002C, 0x3F))
}
/// Nothing was sent to the output, whose volume stayed 0 and whose last stage stayed off, since the samples were taken and the
/// log cleared.
pub fn assert_silent(m: &mut Machine) {
    assert_eq!((m.take_sound().len(), output(m)), (0, (false, false)));
}
/// The control: music has played.
pub fn assert_loud(m: &mut Machine) {
    assert!(m.take_sound().len() > 30_000);
    assert_eq!(output(m), (true, true));
}
