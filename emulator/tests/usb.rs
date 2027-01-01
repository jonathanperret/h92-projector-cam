//! The USB controller, driven by the stock firmware and by the BootROM, with a computer at the other end. The numbers
//! are those that a computer gets from the camera: ../../docs/notes/usb-and-card.md.
use h92emu::computer::{Failure, Speed};
use h92emu::image;
use h92emu::machine::Machine;
#[path = "common/camera.rs"]
mod camera;

/// SCSI over bulk: the command, then `n` bytes of data to the computer, then the status
fn disk(m: &mut Machine, command: &[u8], n: usize) -> Vec<u8> {
    let mut c = b"USBC\x07\0\0\0".to_vec();
    c.extend((n as u32).to_le_bytes());
    c.extend([0x80, 0, command.len() as u8]);
    c.extend(command);
    c.resize(31, 0);
    m.usb_out(2, &c, 1.0).unwrap();
    let data = m.usb_in(0x81, n, 1.0).unwrap();
    let status = m.usb_in(0x81, 13, 1.0).unwrap();
    assert_eq!((&status[..8], status[12]), (&b"USBS\x07\0\0\0"[..], 0));
    data
}

#[test]
fn disk_of_the_stock_firmware() {
    let mut c = camera::Camera::new("2026-12-30T10:00", Some(&[]));
    c.switch_on();
    c.m.plug_in_computer();
    c.run_to("usb enter", 4.0);
    let d = c.m.enumerated(2.0).unwrap();
    println!("{d:x?}");
    assert_eq!((d.id(), d.speed), ((0x1b3f, 0x8301), Speed::High));
    assert_eq!(d.strings[2].as_deref(), Some("eEGENARPLUL-SSMC"));
    let sizes: Vec<_> = d
        .endpoints()
        .iter()
        .map(|e| (e.address, e.largest))
        .collect();
    assert_eq!(sizes, [(0x81, 512), (2, 512)]);
    assert_eq!(
        c.m.control_in([0xa1, 0xfe, 0, 0, 0, 0, 1, 0])
            .unwrap()
            .len(),
        1
    );
    let id = disk(&mut c.m, &[0x12, 0, 0, 0, 36, 0], 36);
    println!("{:?}", String::from_utf8_lossy(&id[8..]));
    // The first sector of the card, by DMA
    let sector = disk(&mut c.m, &[0x28, 0, 0, 0, 0, 0, 0, 0, 1, 0], 512);
    assert_eq!(sector[510..], [0x55, 0xaa]);
    assert_eq!(c.m.usb_in(0x81, 512, 0.01), Err(Failure::Timeout));
}

#[test]
fn disk_of_the_bootrom() {
    let load = |name| image::load(&image::dumps_dir().join(name)).unwrap();
    let mut m = Machine::from_reset(load("bootrom.bin"), vec![0xff; image::FLASH_SIZE]);
    m.plug_in_computer();
    let d = m.enumerated(3.0).unwrap();
    println!("{d:x?}");
    assert_eq!((d.id(), d.speed), ((0x1b3f, 0x8006), Speed::Full));
    assert_eq!(disk(&mut m, &[0x12, 0, 0, 0, 36, 0], 36).len(), 36);
}

#[test]
fn webcam_of_the_stock_firmware() {
    let mut c = camera::Camera::new("2026-12-30T10:00", None);
    c.switch_on();
    c.m.plug_in_computer();
    let d = c.m.enumerated(6.0).unwrap();
    assert_eq!((d.id(), d.speed), ((0x1b3f, 0x2002), Speed::High));
    assert_eq!(d.configuration.len(), 225);
    let text = |i: usize| d.strings[i].as_deref().unwrap_or("");
    assert!(
        text(0).starts_with("GENERAL") && text(1).starts_with("GENERAL - UVC"),
        "{:?}",
        d.strings
    );

    // The computer tries what it wants, takes it, and starts the pictures with the largest packets
    let choice = c.m.control_in([0xa1, 0x81, 0, 1, 1, 0, 26, 0]).unwrap();
    println!("{choice:x?}");
    c.m.control_out([0x21, 1, 0, 1, 1, 0], &choice).unwrap();
    c.m.control_out([0x21, 1, 0, 2, 1, 0], &choice).unwrap();
    c.m.set_interface(1, 3).unwrap();
    let pictures = c.m.usb_pictures(0x85, 2.0).unwrap();
    println!("{:?}", pictures.iter().map(Vec::len).collect::<Vec<_>>());
    assert!(pictures.len() > 3);
    for p in &pictures {
        assert!(p.starts_with(&[0xff, 0xd8]), "{:x?}", &p[..8]);
    }
}
