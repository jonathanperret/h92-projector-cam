//! The flash: read only, and as it was afterwards.
use h92_app_tests::{Camera, SECOND, built, dump};

#[test]
fn flash() {
    let elf = std::fs::read(built("test-apps", "--bin", "flash")).unwrap();
    let (flash, mut identity) = (dump("flash.bin"), vec![0; 16 + 3 * 1024]);
    let unique: Vec<u8> = (0xA0..0xB0).collect();
    identity[..16].copy_from_slice(&unique);
    for start in [Camera::with_app, Camera::taken_over] {
        let mut c = start(None, &elf);
        c.m.bus.per.flash.set_identity(&identity).unwrap();
        let said = c.until_said(5 * SECOND, "done");
        let window = format!(
            "start: {:x?}\nend: Some({:x})\nsame: true",
            &flash[..4],
            flash[flash.len() - 1]
        );
        for line in ["id: Ok([85, 60, 17])", &format!("unique: Ok({unique:x?})"), &window] {
            assert!(said.contains(line), "{line} not in {said}");
        }
        let f = &c.m.bus.per.flash;
        assert!(f.data == flash && f.erases == 0 && f.programs == 0 && f.unknown.is_empty());
    }
}
