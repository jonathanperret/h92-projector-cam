//! Apps in C.
use fatfs::FatType;
use h92_app_tests::{App, Silence, empty_card, files, fill, frequency, heard, noise, read, run, section};
use h92emu::periph::rtc::{counter_seconds, parse_date};
use h92emu::periph::sdc::Card;

#[test]
fn the_c_library_works() {
    let mut app = App::in_c("tests/selftest.c");
    app.run(3.0);
    let m = app.m;
    assert!(m.serial().contains("all is well"), "{}", m.serial());
    // The last thing it does, on purpose
    assert!(m.serial().contains("was freed before"), "{}", m.serial());
    let [red, green, _] = m.bus.screen.pixel(300, 200);
    assert!(red > 100 && green == 0, "the message is not on the screen");
}

#[test]
fn hello_shows_keys_and_ends() {
    let mut app = App::in_c("examples/hello.c");
    app.run(0.5);
    assert_eq!(app.m.bus.screen.pixel(50, 190), [255, 0, 0]);
    app.press(7, 0.3);
    let said = app.m.serial();
    assert!(said.contains("Left pressed\r\nLeft held for "), "{said}");
}

#[test]
fn a_tone_and_a_stream() {
    let mut app = App::in_c("examples/sound.c");
    app.run(1.0);
    assert!((frequency(heard(&app.sound), 16_000.0) - 440.0).abs() < 1.0);
    let scale = app.press(8, 1.5);
    let scale = heard(&scale);
    let length = scale.len() as f64 / 16_000.0;
    assert!((length - 0.8).abs() < 0.02, "{length} s");
    assert!(frequency(&scale[scale.len() - 1500..], 16_000.0) > 500.0);
}

#[test]
fn a_muted_app_in_c_is_silent() {
    let mut m = App::in_c_muted("examples/sound.c").m;
    let mut silence = Silence::from_now_on(&mut m);
    for step in 0..80 {
        // The first tone, then another
        m.hold((50..55).contains(&step).then_some(1));
        run(&mut m, 0.02);
        silence.check(&mut m);
    }
    assert!(silence.volume == 0 && silence.samples > 10_000, "{}", silence.samples);
}

#[test]
fn files_of_the_card() {
    let mut card = empty_card(34, FatType::Fat32);
    let big = noise(200_003, 5);
    let on_it: [(&str, &[u8]); 4] = [
        ("Folder/A long name, with é.txt", "contents, with é".as_bytes()),
        ("Folder/big.bin", &big),
        ("Folder/old.txt", b"old"),
        ("At the root.txt", b"12345"),
    ];
    fill(&mut card, &on_it);
    let mut app = App::in_c_with_card("tests/files.c", card);
    app.run(4.0);
    let said = app.m.serial();
    for line in [
        "text: contents, with é, 17",
        "nothing: not found on the card",
        "entry Folder 0 1",
        "entry At the root.txt 5 0",
        "take it out",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    let Card { mut data, size, .. } = app.m.bus.per.sdc.card.take().unwrap();
    app.run(1.0);
    assert!(app.m.serial().contains("all is well"), "{}", app.m.serial());
    data.resize(size, 0);
    let on_it = files(&mut data);
    assert!(read(&on_it, "New/copy.bin") == big);
    assert_eq!(read(&on_it, "New/Note 2.txt"), b"one, Two");
    assert_eq!(read(&on_it, "empty"), b"");
    let left = on_it.root_dir().open_dir("Folder").unwrap();
    assert!(left.open_file("old.txt").is_err());
}

#[test]
fn a_title_for_the_launcher() {
    let app = std::env::temp_dir().join(format!("sdk-tests-{}-title.elf", std::process::id()));
    let done = std::process::Command::new("python3")
        .args(["../h92-c/build.py", "../h92-c/examples/hello.c", "-o"])
        .arg(&app)
        .status()
        .unwrap();
    assert!(done.success());
    let elf = std::fs::read(&app).unwrap();
    std::fs::remove_file(&app).unwrap();
    assert_eq!(section(&elf, ".h92.about"), Some(&b"\x0C\0Hello from C"[..]));
}

#[test]
fn timers_clock_microphone_and_usb() {
    let mut m = App::in_c("tests/devices.c").m;
    let date = counter_seconds(parse_date("2027-12-31 23:00:00").unwrap()).unwrap();
    m.bus.per.pmu.set_seconds(date);
    m.plug_in_computer();
    for _ in 0..100 {
        if m.serial().contains("all is well") {
            break;
        }
        run(&mut m, 0.1);
    }
    let said = m.serial();
    println!("{said}");
    for line in [
        "ticks 50 30",
        "now 2027-12-31 23:00:0",
        ", day 4",
        "set 2028-01-01 23:00:0",
        ", day 5",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    // The emulator's tone has 16 samples, whatever the rate
    let number = |what: &str| -> u32 {
        let rest = said.split_once(what).unwrap().1;
        rest.split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    assert!((498..=500).contains(&number("recorded ")) && (498..=500).contains(&number("listened ")));
    assert!((990..=1020).contains(&number(" in ")));
    assert!(said.contains("all is well"));
    m.enumerated(3.0).unwrap();
    assert_eq!(m.usb_in(0x81, 64, 0.5).unwrap(), b"all is well\r\n");
    m.usb_out(9, b"Hello", 0.5).unwrap();
    assert_eq!(m.usb_in(0x81, 64, 0.5).unwrap(), b"hELLO");
    assert!(!m.bus.per.blue_led());
    m.control_out([0x21, 0x22, 3, 0, 0, 0], &[]).unwrap();
    run(&mut m, 0.05);
    assert!(m.bus.per.blue_led());
}
