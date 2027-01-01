use h92emu::cardimage;
use h92emu::cpu::mode_name;
use h92emu::debug;
use h92emu::elf;
use h92emu::image;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::adc::BUTTONS;
use h92emu::periph::pins;
use h92emu::periph::rtc;
use h92emu::periph::sdc::Card;
use h92emu::scene::{Picture, Scene};
use std::path::{Path, PathBuf};

#[cfg(feature = "window")]
mod kept;
#[cfg(feature = "window")]
mod window;

const USAGE: &str = "\
h92emu [options]
Opens a window with the camera's picture, sound and buttons, at the camera's speed, until it is closed or the camera
goes off. With an option marked * it runs without a window, as fast as it can, and stops at --limit; also when there
is no display.
  --flash FILE       flash image (default: dumps/flash.bin)
  --rom FILE         BootROM image (default: dumps/bootrom.bin)
  --patch usb-unlock apply the patch of tools/mkupdate.py to the copy in memory
  --start MODE       bootrom (default): from the reset vector
                     direct: SHORTCUT, the stock firmware copied to RAM and started at address 0
  --app FILE         run an app of ours, an ELF file. SHORTCUT: it is copied to RAM and started, without the
                     BootROM or the stock firmware
* --takeover N       with --app: the stock firmware runs N instructions first, then the app takes its place, as
                     the loader for the camera does it. --limit counts from the start
  --card FILE        put a card in the slot: the image of a whole card, which is never changed (default: in the
                     window a card of 2 GiB that is kept from run to run, in a file that the start names; without
                     a window none)
  --card-file FILE   put FILE on that card, in place of one with its name, or without a window on a new one; may be
                     repeated. JPEG, AVI and MP3 files go where Album and My music look for them, ELF and WAD
                     files in APPS, GBA and SAV files in ROMS/GBA, others in the root folder
  --scene FILE       what the image sensor sees: a picture, binary PPM (default: a moving test picture)
* --limit N          stop after N instructions (default 200M, with --app 360M; 0 = none); k and M suffixes work
* --break ADDR       stop when the program counter reaches ADDR (hexadecimal); may be repeated
* --trace            print every instruction address, with registers
* --trace-from ADDR  the same, from the first time ADDR is reached
  --log MODE         register accesses as they come: off, new (default: not modelled or guessed, first time
                     each value is seen; in the window, off), all (modelled ones too)
  --summary MODE     table of register accesses at the end: off, unmodelled (default; in the window, off), all
  --date DATE        date and time at power-on, YYYY-MM-DDTHH:MM[:SS] (default 2026-01-01T00:00)
  --power N          value of the power inputs, 0xD0000068 bits 2-0 (default 1; a guess, see README);
                     in the window bit 0 is the power button's
  --computer         with bit 2 of --power: a computer at the other end of the USB cable, not a charger
  --battery N        what the battery reads (default 512, full; the stock firmware switches off below 415)
* --press N:B:T      hold button B (its code: 2, 8, 7, 1 or 12; 9 = power) from instruction N, for T; may be repeated,
                     and two may be held at once
* --release-power N  let go of the power button at instruction N
* --screen FILE      write the last picture sent to the display to FILE (PPM)
* --projection FILE  the same for what the projector shows at the end; no file if it is off. Button 2 held for 0.9 s
                     of the camera (65M instructions) switches it
  --times            begin each line of the serial port with the camera's time, in seconds since it started
  --debug-print      show the texts given to the stock firmware's debug print, which this build of it discards
* --tasks            at the end, list the stock firmware's uC/OS-II tasks and what they wait for
* --dump ADDR LEN    print LEN bytes (hexadecimal numbers) of memory at the end; may be repeated
* --save-flash FILE  write the flash as the run left it to FILE (never to the image that was loaded)
* --save-card FILE   the same for the card
What the code sends to the serial port goes to standard output, everything else to standard error.";

/// The power button's code in the stock firmware (table at 0xB1288); it is on its own input
const POWER_BUTTON: u32 = 9;

fn fail(m: &str) -> ! {
    eprintln!("{m}");
    std::process::exit(2)
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches("0x"), 16)
        .unwrap_or_else(|_| fail(&format!("not a hexadecimal number: {s}")))
}

fn count(s: &str) -> u64 {
    let (n, k) = match s.as_bytes().last() {
        Some(b'k') => (&s[..s.len() - 1], 1000),
        Some(b'M') => (&s[..s.len() - 1], 1_000_000),
        _ => (s, 1),
    };
    n.parse::<u64>()
        .unwrap_or_else(|_| fail(&format!("not a number: {s}")))
        * k
}

fn main() {
    let mut flash = image::dumps_dir().join("flash.bin");
    let mut rom = image::dumps_dir().join("bootrom.bin");
    let (mut direct, mut patch, mut trace) = (false, false, false);
    let mut trace_from = None;
    let (mut app, mut takeover) = (None, None);
    let mut limit = None;
    let mut windowless = false;
    let mut breaks = vec![];
    let (mut log, mut summary) = (None, None);
    let mut power = 1;
    let mut clock = 0;
    let (mut computer, mut battery) = (false, None);
    let mut dumps = vec![];
    let (mut save, mut save_card) = (None, None);
    let mut presses = vec![];
    let mut release = u64::MAX;
    let mut screen: Option<PathBuf> = None;
    let mut projection: Option<PathBuf> = None;
    let mut card = None;
    let mut card_files = vec![];
    let mut scene = Scene::Test;
    let (mut prints, mut tasks, mut times) = (false, false, false);

    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || {
            args.next()
                .unwrap_or_else(|| fail(&format!("{a} needs a value\n\n{USAGE}")))
        };
        windowless |= ends_by_itself(&a);
        match a.as_str() {
            "--flash" => flash = PathBuf::from(val()),
            "--rom" => rom = PathBuf::from(val()),
            "--patch" => match val().as_str() {
                "usb-unlock" => patch = true,
                p => fail(&format!("unknown patch {p}")),
            },
            "--start" => match val().as_str() {
                "bootrom" => direct = false,
                "direct" => direct = true,
                m => fail(&format!("unknown start mode {m}")),
            },
            "--app" => app = Some(PathBuf::from(val())),
            "--takeover" => takeover = Some(count(&val())),
            "--limit" => limit = Some(count(&val())),
            "--break" => breaks.push(hex(&val())),
            "--trace" => trace = true,
            "--trace-from" => trace_from = Some(hex(&val())),
            "--log" => log = Some(val()),
            "--summary" => summary = Some(val()),
            "--power" => power = hex(&val()) & 7,
            "--computer" => computer = true,
            "--battery" => battery = Some(count(&val()) as u32),
            "--date" => {
                clock = rtc::parse_date(&val())
                    .and_then(rtc::counter_seconds)
                    .unwrap_or_else(|e| fail(&e))
            }
            "--times" => times = true,
            "--debug-print" => prints = true,
            "--tasks" => tasks = true,
            "--dump" => {
                let at = hex(&val());
                dumps.push((at, hex(&val()) as usize));
            }
            "--press" => presses.push(press(&val())),
            "--release-power" => release = count(&val()),
            "--screen" => screen = Some(PathBuf::from(val())),
            "--projection" => projection = Some(PathBuf::from(val())),
            "--card" => card = Some(PathBuf::from(val())),
            "--card-file" => card_files.push(PathBuf::from(val())),
            "--scene" => {
                let p = image::load(&PathBuf::from(val())).and_then(|d| Picture::from_ppm(&d));
                scene = Scene::Still(p.unwrap_or_else(|e| fail(&format!("--scene: {e}"))));
            }
            "--save-card" => save_card = Some(PathBuf::from(val())),
            "--save-flash" => save = Some(PathBuf::from(val())),
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            _ => fail(&format!("unknown option {a}\n\n{USAGE}")),
        }
    }
    let in_window = !windowless && window_possible();
    let or = |given: Option<String>, usual: &str| {
        given.unwrap_or_else(|| if in_window { "off" } else { usual }.into())
    };
    let (log, summary) = (or(log, "new"), or(summary, "unmodelled"));
    if !["off", "new", "all"].contains(&log.as_str())
        || !["off", "unmodelled", "all"].contains(&summary.as_str())
    {
        fail(USAGE)
    }

    let mut flash_data = image::load(&flash).unwrap_or_else(|e| fail(&e));
    let rom = image::load(&rom).unwrap_or_else(|e| fail(&e));
    if rom.len() != image::ROM_SIZE
        || flash_data.len() > image::FLASH_SIZE
        || flash_data.len() < image::FW_OFFSET + image::FW_SIZE
    {
        fail("the images do not have the expected sizes: 32 KiB BootROM, flash of at most 8 MiB");
    }
    flash_data.resize(image::FLASH_SIZE, 0xff); // a card update file is shorter than the chip
    if patch {
        image::patch_usb_unlock(&mut flash_data).unwrap_or_else(|e| fail(&e));
    }

    let mut m = if direct {
        eprintln!("SHORTCUT: firmware copied to RAM and started at 0, without the BootROM.");
        Machine::direct(rom, flash_data)
    } else {
        Machine::from_reset(rom, flash_data)
    };
    if card.is_some() && !card_files.is_empty() {
        fail("--card and --card-file exclude each other");
    }
    let slot = match &card {
        Some(p) => {
            if in_window {
                eprintln!("card: a copy of {}, which is not kept", p.display());
            }
            Some(Card::new(image::load(p).unwrap_or_else(|e| fail(&e))))
        }
        None if in_window => Some(window_card(&card_files).unwrap_or_else(|e| fail(&e))),
        None if card_files.is_empty() => None,
        None => Some(new_card(&card_files).unwrap_or_else(|e| fail(&e))),
    };
    if let Ok(d) = std::fs::read(image::dumps_dir().join("flash-identity.bin")) {
        m.bus
            .per
            .flash
            .set_identity(&d)
            .unwrap_or_else(|e| fail(&e));
    }
    m.bus.per.sdc.card = slot;
    m.bus.scene = scene;
    m.bus.per.uart.echo = true;
    m.bus.per.uart.times = times;
    m.bus.per.sys.power = power;
    m.bus.per.usb.computer = computer;
    if let Some(v) = battery {
        m.bus.per.adc.battery = v;
    }
    m.bus.per.pmu.set_seconds(clock);
    m.bus.log.live = log != "off";
    m.bus.log.all = log == "all";

    if takeover.is_some() && app.is_none() || direct && app.is_some() && takeover.is_none() {
        fail(
            "--takeover needs --app, and --app starts by itself: --start is for the stock firmware",
        );
    }
    let name = app.as_deref().and_then(Path::file_name);
    let name = name.map_or("Stock firmware".into(), |n| {
        n.to_string_lossy().into_owned()
    });
    let app = app.map(|p| {
        let d = image::load(&p).unwrap_or_else(|e| fail(&e));
        elf::App::new(&d).unwrap_or_else(|e| fail(&format!("{}: {e}", p.display())));
        d
    });
    if let (Some(a), None) = (&app, takeover) {
        eprintln!("SHORTCUT: app copied to RAM and started, without the BootROM.");
        m.start_app(a).unwrap_or_else(|e| fail(&e));
    }

    let usual = if app.is_some() {
        360_000_000
    } else {
        200_000_000
    };
    let mut limit = match limit.unwrap_or(usual) {
        0 => u64::MAX,
        n => n,
    };
    let mut next_change = 0;
    let t = std::time::Instant::now();
    let mut each = |m: &mut Machine| {
        if m.cpu.steps >= next_change {
            next_change = set_buttons(m, &presses, power, release);
        }
        if trace_from == Some(m.cpu.pc()) {
            trace = true;
        }
        if prints {
            if let Some(t) = debug::debug_print(m) {
                eprintln!(
                    "[{:>10}] print from 0x{:x}: {}",
                    m.cpu.steps,
                    m.cpu.reg(14),
                    t.trim_end()
                );
            }
        }
        if trace {
            print_state(m);
        }
    };
    let mut stop = if in_window {
        match play(&mut m, &name, app.is_some(), prints) {
            None | Some(Stop::Off) => {
                print_stale(&m);
                if summary != "off" {
                    eprintln!("\n{}", m.bus.log.summary(summary == "unmodelled"));
                }
                return;
            }
            Some(stop) => stop,
        }
    } else {
        m.run(takeover.unwrap_or(limit).min(limit), &breaks, &mut each)
    };
    if let (Some(a), Some(n), Stop::Limit) = (&app, takeover, &stop) {
        m.take_over(a).unwrap_or_else(|e| fail(&e));
        eprintln!("[{:>10}] the app takes over", m.cpu.steps);
        limit = limit.saturating_sub(n);
        stop = m.run(limit, &breaks, &mut each);
    }
    let dt = t.elapsed().as_secs_f64();

    eprintln!("\n--- stopped: {}", describe(&stop));
    eprintln!(
        "{} instructions in {dt:.2} s ({:.0} M/s)",
        m.cpu.steps,
        m.cpu.steps as f64 / dt / 1e6
    );
    print_stale(&m);
    print_state(&m);
    let sp = m.cpu.reg(13);
    eprint!("stack:");
    for i in 0..12 {
        eprint!(" 0x{:08x}", m.bus.peek32(sp.wrapping_add(i * 4)));
    }
    eprintln!();
    let names = [
        "reset",
        "undefined",
        "swi",
        "prefetch",
        "data",
        "-",
        "irq",
        "fiq",
    ];
    let ex: Vec<String> = names
        .iter()
        .zip(m.cpu.taken)
        .filter(|(_, n)| *n > 0)
        .map(|(k, n)| format!("{k} {n}"))
        .collect();
    eprintln!(
        "exceptions taken: {}",
        if ex.is_empty() {
            "none".into()
        } else {
            ex.join(", ")
        }
    );
    if !m.bus.per.flash.unknown.is_empty() {
        eprintln!(
            "flash commands without a model: {:02x?}",
            m.bus.per.flash.unknown
        );
    }
    eprintln!(
        "flash: {} erases, {} page programs",
        m.bus.per.flash.erases, m.bus.per.flash.programs
    );
    let state = |pin| if m.bus.per.drives(pin) { "on" } else { "off" };
    eprintln!(
        "screen light {}, projector {}, power light {}",
        state(pins::BACKLIGHT),
        state(pins::PROJECTOR),
        match (m.bus.per.blue_led(), m.bus.per.red_led()) {
            (true, true) => "purple",
            (true, false) => "blue",
            (false, true) => "red",
            (false, false) => "off",
        }
    );
    let sdc = &m.bus.per.sdc;
    if sdc.card.is_some() {
        eprintln!(
            "card: {} bytes read, {} written",
            sdc.bytes_read, sdc.bytes_written
        );
        if !sdc.unknown.is_empty() {
            eprintln!(
                "card commands without a model (number, after CMD55): {:?}",
                sdc.unknown
            );
        }
    }
    if matches!(stop, Stop::Limit) {
        eprintln!("last instructions, by address (times among the last 4096):");
        let r = m.recent();
        for c in r.chunks(8).take(12) {
            eprintln!(
                "  {}",
                c.iter()
                    .map(|(a, n)| format!("0x{a:x}({n})"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        eprintln!(
            "last new register access: at instruction {}",
            m.bus.log.last_new
        );
    } else {
        eprintln!(
            "came from: {}",
            m.last_pcs(16)
                .iter()
                .map(|a| format!("0x{a:x}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    if tasks {
        eprintln!("tasks, by priority:\n{}", debug::tasks(&mut m));
    }
    if summary != "off" {
        eprintln!("\n{}", m.bus.log.summary(summary == "unmodelled"));
    }
    for (a, n) in dumps {
        let d = m.bus.peek(a, n);
        for (i, l) in d.chunks(16).enumerate() {
            let h: String = l.iter().map(|b| format!("{b:02x} ")).collect();
            let t: String = l
                .iter()
                .map(|b| {
                    if (32..127).contains(b) {
                        *b as char
                    } else {
                        '.'
                    }
                })
                .collect();
            eprintln!("{:08x}  {h:<48} {t}", a as usize + i * 16);
        }
    }
    if let Some(why) = m.bus.refused {
        eprintln!("the last picture sent was not shown: {why}");
    }
    if let Some(why) = m.bus.spoilt {
        eprintln!("the last picture sent was not the one in the memory: {why}");
    }
    if let Some(p) = screen {
        save_copy(&p, None, &m.bus.screen.ppm());
    }
    if let Some(p) = projection {
        match m.bus.projection() {
            Some(s) => save_copy(&p, None, &s.ppm()),
            None => eprintln!("the projector is off: {} not written", p.display()),
        }
    }
    if let Some(p) = save {
        save_copy(&p, Some(&flash), &m.bus.per.flash.data);
    }
    if let (Some(p), Some(c)) = (save_card, &m.bus.per.sdc.card) {
        save_copy(&p, card.as_ref(), &c.data);
        // The rest of the card is zeros, which take no room on most disks
        std::fs::File::options()
            .write(true)
            .open(&p)
            .and_then(|f| f.set_len(c.size as u64))
            .unwrap_or_else(|e| fail(&format!("{}: {e}", p.display())));
    }
}

/// The option asks for a run that ends by itself, without a window: it has a mark in the help.
fn ends_by_itself(option: &str) -> bool {
    let mark = format!("* {option} ");
    USAGE.lines().any(|l| l.starts_with(&mark))
}

#[cfg(feature = "window")]
fn window_possible() -> bool {
    let display = window::display();
    if !display {
        eprintln!("no display for a window: the run ends by itself");
    }
    display
}
#[cfg(not(feature = "window"))]
fn window_possible() -> bool {
    eprintln!("built without the window: the run ends by itself");
    false
}

/// Runs in the window. `None` when it was closed.
#[cfg(feature = "window")]
fn play(m: &mut Machine, name: &str, app: bool, debug_print: bool) -> Option<Stop> {
    let start = window::Start {
        name,
        app,
        power: m.bus.per.sys.power & !1,
        debug_print,
    };
    window::play(m, &start).unwrap_or_else(|e| fail(&format!("the window: {e}")))
}
#[cfg(not(feature = "window"))]
fn play(_: &mut Machine, _: &str, _: bool, _: bool) -> Option<Stop> {
    None
}

fn print_stale(m: &Machine) {
    for (pc, (n, a)) in &m.bus.cache.stale {
        eprintln!(
            "stale: {n} reads of stale data from the cache at pc 0x{pc:x}, the last of 0x{a:x}"
        );
    }
}

/// A button held: its code, and the instructions at which it goes down and up
struct Press {
    code: u32,
    from: u64,
    to: u64,
}

fn press(s: &str) -> Press {
    let p: Vec<&str> = s.split(':').collect();
    let [from, code, time] = p[..] else {
        fail("--press wants N:B:T")
    };
    let code = count(code) as u32;
    if code != POWER_BUTTON && !BUTTONS.contains(&code) {
        fail(&format!("--press: no button {code}"));
    }
    let from = count(from);
    Press {
        code,
        from,
        to: from + count(time),
    }
}

/// Puts the buttons as they should be now; gives the instruction of the next change.
fn set_buttons(m: &mut Machine, presses: &[Press], power: u32, release: u64) -> u64 {
    let now = m.cpu.steps;
    let held = |p: &&Press| (p.from..p.to).contains(&now);
    let held = presses.iter().filter(held).map(|p| p.code);
    let (power_button, others): (Vec<u32>, Vec<u32>) = held.partition(|c| *c == POWER_BUTTON);
    let mut others = others
        .iter()
        .filter_map(|c| BUTTONS.iter().position(|b| b == c));
    (m.bus.per.adc.button, m.bus.per.adc.second) = (others.next(), others.next());
    m.bus.per.sys.power = if now >= release { power & !1 } else { power };
    if !power_button.is_empty() {
        m.bus.per.sys.power |= 1;
    }
    presses
        .iter()
        .flat_map(|p| [p.from, p.to])
        .chain([release])
        .filter(|t| *t > now)
        .min()
        .unwrap_or(u64::MAX)
}

fn save_copy(to: &PathBuf, loaded: Option<&PathBuf>, data: &[u8]) {
    let same = loaded
        .and_then(|l| l.canonicalize().ok())
        .is_some_and(|l| to.canonicalize().is_ok_and(|t| t == l));
    if same {
        fail(&format!(
            "{}: refusing to overwrite the image that was loaded",
            to.display()
        ));
    }
    std::fs::write(to, data).unwrap_or_else(|e| fail(&format!("{}: {e}", to.display())));
}

/// The card of the window, with the files of --card-file: the one that is kept, or a new one if that cannot be used.
#[cfg(feature = "window")]
fn window_card(paths: &[PathBuf]) -> Result<Card, String> {
    match kept::folder(|name| std::env::var_os(name)).and_then(|f| kept::Kept::open(&f)) {
        Ok(kept) => {
            kept.put(card_files(paths)?)?;
            eprintln!(
                "card: {}, kept from run to run; delete the file for a new card",
                kept.path.display()
            );
            Ok(kept.card())
        }
        Err(e) => {
            eprintln!("{e}\ncard: a new one for this run, WHICH IS NOT KEPT");
            new_card(paths)
        }
    }
}
#[cfg(not(feature = "window"))]
fn window_card(paths: &[PathBuf]) -> Result<Card, String> {
    new_card(paths)
}

fn new_card(paths: &[PathBuf]) -> Result<Card, String> {
    let files = cardimage::placed(card_files(paths)?);
    cardimage::with_files(&files).map(Card::new)
}

/// The files, with their names
fn card_files(paths: &[PathBuf]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files = vec![];
    for p in paths {
        let name = p.file_name().ok_or("--card-file: not a file")?;
        files.push((name.to_string_lossy().into_owned(), image::load(p)?));
    }
    Ok(files)
}

fn describe(s: &Stop) -> String {
    match s {
        Stop::Limit => "instruction limit".into(),
        Stop::Breakpoint(a) => format!("breakpoint at 0x{a:08x}"),
        Stop::Lost(a) => format!("program counter outside the memories, 0x{a:08x}"),
        Stop::Undefined(a, op) => format!("undefined instruction 0x{op:08x} at 0x{a:08x}"),
        Stop::Unpredictable(a, op) => {
            format!("instruction 0x{op:08x} at 0x{a:08x}, whose result is not defined")
        }
        Stop::DeadLoop(a) => format!("endless loop at 0x{a:08x} with interrupts masked"),
        Stop::Off => "the stock firmware switched the camera off".into(),
        Stop::Reset => "the watchdog restarts the chip".into(),
    }
}

fn print_state(m: &Machine) {
    let c = &m.cpu;
    let mut s = format!(
        "pc=0x{:08x} {}{}",
        c.pc(),
        mode_name(c.cpsr()),
        if c.thumb() { " T" } else { "  " }
    );
    for (i, f) in ["n", "z", "c", "v"].iter().enumerate() {
        s += &if c.cpsr() >> (31 - i) & 1 != 0 {
            f.to_uppercase()
        } else {
            f.to_string()
        };
    }
    for i in 0..15 {
        s += &format!(" r{i}=0x{:x}", c.reg(i));
    }
    eprintln!("{s}");
}
