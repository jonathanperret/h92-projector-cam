//! The launcher: what it shows, how it starts apps, and how they come back.
use fatfs::FatType;
use h92_app_tests::{Camera, SECOND, built, built_mute, empty_card, fill};
use h92emu::machine::Stop;
use h92emu::periph::sdc::Card;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROJECTOR: u32 = 2;
const SHUTTER: u32 = 12;
const RIGHT: u32 = 8;
const LEFT: u32 = 7;
const OK: u32 = 1;

fn launcher() -> Vec<u8> {
    std::fs::read(built("launcher", "--bin", "launcher")).unwrap()
}
/// What `install.py` puts on a card, for these ELF files.
fn installed(name: &str, apps: &[PathBuf]) -> Vec<(String, Vec<u8>)> {
    let card = std::env::temp_dir().join(format!("sdk-tests-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&card).unwrap();
    let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../install.py");
    let done = Command::new("python3")
        .arg(tool)
        .arg(&card)
        .args(apps)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let in_root: Vec<_> = std::fs::read_dir(&card)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(in_root, ["APPS"]);
    let files = std::fs::read_dir(card.join("APPS")).unwrap().map(|e| e.unwrap().path());
    let files = files.map(|p| {
        (
            format!("APPS/{}", p.file_name().unwrap().to_str().unwrap()),
            std::fs::read(p).unwrap(),
        )
    });
    let files = files.collect();
    std::fs::remove_dir_all(&card).unwrap();
    files
}
fn full_card(name: &str) -> Vec<u8> {
    let ends = built("test-apps", "--bin", "ends");
    let whole = std::fs::read(&ends).unwrap();
    let mut files = installed(name, &[ends, built("h92", "--example", "hello")]);
    assert_eq!(files.len(), 2);
    // Cargo's own file works too, debugger's part and all
    files.push((
        "APPS/A name that is much too long for the screen.elf".into(),
        whole.clone(),
    ));
    files.push(("APPS/cut short.elf".into(), whole[..20_000].to_vec()));
    let mut other = whole[..5000].to_vec();
    other[18] = 62;
    files.push(("APPS/From a computer.elf".into(), other));
    files.push(("APPS/text.elf".into(), b"no app".to_vec()));
    files.push(("APPS/notes.txt".into(), b"not shown".to_vec()));
    files.push(("APPS/doom1.wad".into(), vec![0x57; 300_000]));
    files.push(("APPS/README".into(), b"not shown".to_vec()));
    files.push(("APPS/A folder.elf/save.dat".into(), b"not shown".to_vec()));
    files.push(("APPS/._ENDS.ELF".into(), b"not shown".to_vec()));
    let mut card = empty_card(40, FatType::Fat32);
    // `fill` makes a folder for each path that has one
    h92_app_tests::files(&mut card).root_dir().create_dir("APPS").unwrap();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
    fill(&mut card, &files);
    card
}

trait Hands {
    fn press(&mut self, key: u32);
    fn next(&mut self, text: &str) -> String;
    fn picture(&mut self, name: &str);
}
impl Hands for Camera {
    fn press(&mut self, key: u32) {
        self.m.hold(Some(key));
        self.run(SECOND / 10);
        self.m.hold(None);
        self.run(SECOND / 10);
    }
    /// Waits for this in what is printed from now on, and forgets it and what came before.
    fn next(&mut self, text: &str) -> String {
        let said = self.until_said(8 * SECOND, text);
        self.run(SECOND / 5);
        let raw = text.replace('\n', "\r\n").into_bytes();
        let out = &mut self.m.bus.per.uart.out;
        let at = out.windows(raw.len()).position(|w| w == raw).unwrap();
        out.drain(..at + raw.len());
        said
    }
    /// Keeps what the screen shows, if the environment asks for it.
    fn picture(&mut self, name: &str) {
        self.run(SECOND / 10);
        if let Some(folder) = std::env::var_os("PICTURES") {
            std::fs::write(
                Path::new(&folder).join(name).with_extension("ppm"),
                self.m.bus.screen.ppm(),
            )
            .unwrap();
        }
    }
}

fn there_and_back(start: fn(Option<Vec<u8>>, &[u8]) -> Camera, name: &str) {
    let mut c = start(Some(full_card(name)), &launcher());
    c.next("launcher: 6 apps in APPS, 0 is selected\n");
    c.picture("list");
    // By title: cut short, From a computer, HELLO, text, Ways to end (cargo's file, then the installed one). Beyond the end it stays there
    for _ in 0..7 {
        c.press(SHUTTER);
    }
    c.picture("end-of-list");
    for (way, key) in [("returns", Some(OK)), ("panics", Some(LEFT)), ("power key", None)] {
        c.press(OK);
        c.next("app: true, home true\n");
        c.next("app: filled");
        c.run(SECOND / 5);
        match key {
            Some(key) => c.press(key),
            None => {
                c.m.power_key(true);
                c.run(SECOND * 31 / 10);
                c.m.power_key(false);
            }
        }
        if key == Some(LEFT) {
            assert!(c.said().contains("as you wish"));
            c.picture("panic");
            c.press(OK);
        }
        println!("{way}: {}", c.said());
        c.next("launcher: 6 apps in APPS, 5 is selected\n");
    }
    // Another app, after coming back
    for _ in 0..3 {
        c.press(PROJECTOR);
    }
    c.press(OK);
    c.next("hello from Rust");
    c.m.power_key(true);
    c.run(SECOND * 31 / 10);
    c.m.power_key(false);
    c.next("6 apps in APPS, 2 is selected\n");

    // The files that are no apps say so
    c.press(PROJECTOR);
    c.press(OK);
    c.next("From a computer.elf does not start: not made for this camera");
    c.picture("problem");
    c.press(OK);
    c.press(PROJECTOR);
    c.press(OK);
    c.next("cut short.elf does not start: the file is damaged");
    c.press(OK);

    // Cargo's own file; and a home that is damaged is not started
    c.press(SHUTTER);
    c.press(SHUTTER);
    c.press(SHUTTER);
    c.press(SHUTTER);
    c.press(OK);
    c.next("app: filled");
    c.run(SECOND / 5);
    c.m.hold(Some(RIGHT));
    let restart = (0..300).find_map(|_| match c.m.run(SECOND / 100, &[], |_| {}) {
        Stop::Limit => None,
        other => Some(other),
    });
    assert_eq!(restart, Some(Stop::Reset));
}
#[test]
fn there_and_back_from_power_on() {
    there_and_back(Camera::with_app, "on");
}
#[test]
fn there_and_back_after_the_stock_firmware() {
    there_and_back(Camera::taken_over, "after");
}

#[test]
fn cards_without_apps() {
    let mut c = Camera::with_app(None, &launcher());
    c.next("launcher: no memory card\n");
    c.picture("no-card");
    let mut card = empty_card(8, FatType::Fat16);
    c.m.bus.per.sdc.card = Some(Card::new(card.clone()));
    c.next("launcher: no folder APPS\n");
    c.picture("no-folder");
    c.m.bus.per.sdc.card = None;
    c.next("launcher: no memory card\n");
    h92_app_tests::files(&mut card).root_dir().create_dir("APPS").unwrap();
    c.m.bus.per.sdc.card = Some(Card::new(card));
    c.next("launcher: 0 apps in APPS");
    c.picture("no-apps");
    c.press(OK);
    c.m.bus.per.sdc.card = Some(Card::new(vec![0; 8 << 20]));
    // It does not see at once that this is another card: the first look finds none
    c.m.bus.per.sdc.card = None;
    c.next("launcher: no memory card\n");
    c.m.bus.per.sdc.card = Some(Card::new(vec![0; 8 << 20]));
    c.next("launcher: the card is not formatted as FAT32\n");
    c.picture("not-formatted");
    // The power key leaves; there is nobody to go back to
    c.m.power_key(true);
    c.run(SECOND / 5);
    c.m.power_key(false);
    let restart = (0..100).find_map(|_| Some(c.m.run(SECOND / 100, &[], |_| {})).filter(|s| *s != Stop::Limit));
    assert_eq!(restart, Some(Stop::Reset));
}

/// Without sound, the launcher starts only what is without sound too.
#[test]
fn mute() {
    let elf = std::fs::read(built_mute("launcher", "--bin", "launcher")).unwrap();
    let silent = installed("mute", &[built_mute("test-apps", "--bin", "ends")]);
    let mut card = full_card("loud");
    h92_app_tests::files(&mut card)
        .root_dir()
        .remove("APPS/ENDS.ELF")
        .unwrap();
    // `fill` would make the folder again
    let on_it = h92_app_tests::files(&mut card);
    let mut file = on_it.root_dir().create_file("APPS/ZZ.ELF").unwrap();
    std::io::Write::write_all(&mut file, &silent[0].1).unwrap();
    drop(file);
    drop(on_it);
    let mut c = Camera::with_app(Some(card), &elf);
    c.next("6 apps in APPS, 0 is selected\n");
    for _ in 0..3 {
        c.press(SHUTTER);
    }
    c.press(OK);
    c.next("HELLO.ELF does not start: not built to be silent");
    c.press(OK);
    for _ in 0..2 {
        c.press(SHUTTER);
    }
    c.press(OK);
    c.next("app: true, home true");
}

/// `icon.py`, with a picture of every kind of line that a PNG file can have.
#[test]
fn icon_tool() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let test = r#"
import sys,zlib,struct; sys.path.insert(0,sys.argv[1]); import icon
def chunk(k,d): return struct.pack('>I',len(d))+k+d+bytes(4)
P=[[(x*8,y*8,255 if x>y else 0,0 if x==y else 255) for x in range(32)] for y in range(32)]
data=b''; old=bytes(128)
for y,row in enumerate(P):
    line=bytes(v for p in row for v in p); f=y%5; out=[]
    for i,v in enumerate(line):
        a,u,c=(line[i-4] if i>3 else 0),old[i],(old[i-4] if i>3 else 0); p=a+u-c
        best=a if abs(p-a)<=abs(p-u) and abs(p-a)<=abs(p-c) else u if abs(p-u)<=abs(p-c) else c
        out.append(v-(0,a,u,(a+u)//2,best)[f]&255)
    data+=bytes([f])+bytes(out); old=line
png=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>2I5B',32,32,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(data))+chunk(b'IEND',b'')
want=[0xF81F if a==0 else 0xF81E if (r,g,b)==(248,0,255) else r>>3<<11|g>>2<<5|b>>3 for row in P for r,g,b,a in row]
assert list(struct.unpack('<1024H',icon.icon(png)))==want
"#;
    let done = Command::new("python3")
        .args(["-B", "-c", test])
        .arg(folder)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}

/// `install.py` with data files: what it copies, and what it leaves alone.
#[test]
fn install_tool() {
    let card = std::env::temp_dir().join(format!("sdk-tests-{}-install", std::process::id()));
    let from = card.with_extension("from");
    std::fs::create_dir_all(card.join("APPS")).unwrap();
    std::fs::create_dir_all(&from).unwrap();
    let hello = built("h92", "--example", "hello");
    let file = |name: &str, d: &[u8]| {
        std::fs::write(from.join(name), d).unwrap();
        from.join(name)
    };
    let wad = file("doom1.wad", &[7; 100_000]);
    let run = |args: &[&Path]| {
        let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../install.py");
        let done = Command::new("python3")
            .arg(tool)
            .arg(&card)
            .args(args)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
        (done.status.success(), said.into_owned())
    };
    let on_card = |name: &str| std::fs::read(card.join("APPS").join(name)).ok();
    let names = |folder: &Path| {
        let all = std::fs::read_dir(folder).unwrap();
        let mut all: Vec<_> = all.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    };
    let photo = card.join("APPS/photo.jpg");
    std::fs::write(&photo, b"the owner's").unwrap();

    assert!(run(&[&hello, &wad]).0);
    let app = on_card("HELLO.ELF").unwrap();
    assert!(app.len() < 100_000 && app.starts_with(b"\x7fELF"));
    assert_eq!(on_card("doom1.wad").unwrap(), [7; 100_000]);
    assert!(run(&[&hello, &wad]).1.contains("there already"));

    // An older copy of an app gives way; another file of the same name does not, and then nothing is copied
    let mut older = app.clone();
    older[200] ^= 1;
    std::fs::write(card.join("APPS/HELLO.ELF"), older).unwrap();
    let other = file("photo.jpg", b"another");
    let (good, said) = run(&[&hello, &other]);
    assert!(
        !good && said.contains("photo.jpg on the card is another file"),
        "{said}"
    );
    assert!(on_card("HELLO.ELF").unwrap() != app && on_card("photo.jpg").unwrap() == b"the owner's");
    assert!(run(&[&hello]).0);
    assert!(on_card("HELLO.ELF").unwrap() == app);
    assert!(run(&[Path::new("--replace"), &other]).0);
    assert_eq!(on_card("photo.jpg").unwrap(), b"another");

    // Refused: no ELF file, one for another processor, the root folder, more than there is room for
    let fake = file("fake.elf", b"text");
    let foreign = file("tool", &[b"\x7fELF\x02\x01", &[0; 100][..]].concat());
    let huge = from.join("huge.bin");
    for bad in [&[&*wad, &*fake][..], &[&wad, &foreign], &[&wad, &from.join("missing")]] {
        assert!(!run(bad).0);
    }
    for folder in [".", "/", "..", "APPS/.."] {
        assert!(!run(&[Path::new("--folder"), Path::new(folder), &wad]).0, "{folder}");
    }
    std::fs::write(&huge, b"x").unwrap();
    let full = format!(
        "import sys,shutil,types; sys.path.insert(0,{:?}); sys.dont_write_bytecode=True; import install; \
         shutil.disk_usage=lambda p: types.SimpleNamespace(free=600); install.main(sys.argv[1:])",
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
    );
    let done = Command::new("python3")
        .args(["-c", &full])
        .arg(&card)
        .arg(&huge)
        .output()
        .unwrap();
    assert!(!done.status.success() && String::from_utf8_lossy(&done.stderr).contains("KB free"));

    assert_eq!(names(&card), ["APPS"]);
    assert_eq!(names(&card.join("APPS")), ["HELLO.ELF", "doom1.wad", "photo.jpg"]);
    std::fs::remove_dir_all(&card).unwrap();
    std::fs::remove_dir_all(&from).unwrap();
}
