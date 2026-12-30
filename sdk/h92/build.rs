//! Puts the linker script where the linker looks for it, for the app too.
fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::copy("link.x", format!("{out}/link.x")).unwrap();
    println!("cargo:rustc-link-search={out}");
    println!("cargo:rerun-if-changed=link.x");
}
