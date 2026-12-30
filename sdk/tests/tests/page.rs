//! The emulator's page (../../../emulator/apps.json) offers every program of the H92 SDK, or says why not.
use std::process::Command;

#[test]
fn the_page_lists_every_app() {
    let tool = concat!(env!("CARGO_MANIFEST_DIR"), "/../../emulator/build-apps.py");
    let done = Command::new("python3").args([tool, "--check"]).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}
