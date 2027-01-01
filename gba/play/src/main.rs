//! Plays a game in the emulator from a script of button presses, takes pictures and measures the speed:
//! ../../README.md.
mod live;
mod symbols;

use h92emu::image::{FLASH_SIZE, ROM_SIZE};
use h92emu::machine::{Machine, Stop};
use h92emu::periph::rtc::parse_date;
use live::Live;
use std::collections::HashMap;
use std::process::ExitCode;
use symbols::Symbols;

const USAGE: &str =
    "play GBA.ELF GAME.gba PREFIX [--sav FILE] [--state FILE] [--date 2027-02-17T13:58:50] [--live FOLDER] STEP...
The pictures go to PREFIX-01.ppm and so on, the saved game to PREFIX.sav, the state to
PREFIX.state. With --state, the game goes on from there before the first step. Steps:
  w5         wait for 5 s of the camera's time
  p          take a picture, and say how fast the game was since the last one
  A          press a button for 0.12 s, then wait for 0.3 s: U D L R (directions), A, B,
             or by the menu S (Start), E (Select), l, r
  A:0.5      hold it for 0.5 s
  UA:1       two buttons at once, and B with them
  A*20/0.6   press it 20 times, and wait for 0.6 s after each
  save, load the state, by the second menu";
/// Pictures a second of the console
const CONSOLE: f64 = 59.7275;
/// Time between two looks at what the processor does, in s: no divisor of a picture's time
const SAMPLE: f64 = 0.000_137_1;

/// The counters at the last picture
#[derive(Default)]
struct Mark {
    time: f64,
    frames: u32,
    shown: u64,
    samples: u64,
    idle: u64,
}

struct Player {
    machine: Machine,
    symbols: Symbols,
    /// Seconds of the camera's time since the start
    time: f64,
    /// Samples in each function, by its number
    profile: HashMap<Option<usize>, u64>,
    samples: u64,
    idle: u64,
    mark: Mark,
    prefix: String,
    pictures: usize,
    /// Bytes of the program's messages printed so far
    printed: usize,
    live: Option<Live>,
}

impl Player {
    fn run(&mut self, seconds: f64) -> Result<(), String> {
        let mut left = seconds;
        while left > 0.0 {
            let step = left.min(SAMPLE);
            left -= step;
            self.time += step;
            let stop = self.machine.run_for(step);
            let function = self.symbols.at(self.machine.cpu.pc());
            if stop != Stop::Limit {
                self.print_messages();
                self.picture()?;
                let place = self.symbols.name(function);
                return Err(format!("stopped at {:.2} s in {place}: {stop:x?}", self.time));
            }
            *self.profile.entry(function).or_default() += 1;
            self.samples += 1;
            self.idle += self.symbols.name(function).contains("sleep") as u64;
            self.show(false);
        }
        self.print_messages();
        Ok(())
    }

    /// Forgets what the start took, so that the pace and the profile are those of the scene
    fn start_measuring(&mut self) {
        self.profile.clear();
        (self.samples, self.idle) = (0, 0);
        self.machine.take_sound();
        self.mark = Mark {
            time: self.time,
            frames: self.frames(),
            shown: self.machine.bus.screen.count,
            samples: 0,
            idle: 0,
        };
    }

    fn print_messages(&mut self) {
        let all = self.machine.serial();
        for line in all[self.printed..].lines().filter(|l| !l.trim().is_empty()) {
            println!("{:7.2} s  {line}", self.time);
        }
        self.printed = all.len();
    }

    /// Pictures that the game has made
    fn frames(&mut self) -> u32 {
        self.symbols.frame_counter.map_or(0, |a| self.machine.bus.peek32(a))
    }

    /// The game's speed since the last picture, in % of the console's
    fn pace(&mut self) -> f64 {
        let made = self.frames().wrapping_sub(self.mark.frames);
        made as f64 / (self.time - self.mark.time).max(1e-9) / CONSOLE * 100.0
    }

    fn picture(&mut self) -> Result<(), String> {
        self.pictures += 1;
        let (pace, frames, shown) = (self.pace(), self.frames(), self.machine.bus.screen.count);
        let seconds = (self.time - self.mark.time).max(1e-9);
        let idle = (self.idle - self.mark.idle) as f64 / (self.samples - self.mark.samples).max(1) as f64;
        let sound = self.machine.take_sound();
        println!(
            "picture {} at {:.1} s: pace {pace:.0} %, {:.1} shown a second, processor busy {:.0} %, sound's peak {}",
            self.pictures,
            self.time,
            (shown - self.mark.shown) as f64 / seconds,
            100.0 - 100.0 * idle,
            sound.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0)
        );
        self.mark = Mark {
            time: self.time,
            frames,
            shown,
            samples: self.samples,
            idle: self.idle,
        };
        let file = format!("{}-{:02}.ppm", self.prefix, self.pictures);
        write(&file, &self.machine.bus.screen.ppm())
    }

    fn show(&mut self, now: bool) {
        if !self.live.as_mut().is_some_and(|l| now || l.is_due()) {
            return;
        }
        let pace = (self.time - self.mark.time > 0.2).then(|| self.pace());
        if let Some(live) = &mut self.live {
            live.write(&self.machine.bus.screen, self.time, pace);
        }
    }

    fn press(&mut self, buttons: &str, seconds: f64) -> Result<(), String> {
        if let Some(line) = "SElr".find(buttons) {
            // Projector and Left open the menu, whose buttons these are: gba/port/buttons.c
            self.machine.hold_two([2, 7]);
            self.run(0.15)?;
            self.machine.hold(None);
            self.run(0.15)?;
            self.machine.hold(Some([1, 2, 7, 8][line]));
            self.run(seconds.max(0.15))?;
        } else {
            let mut codes = vec![];
            for button in buttons.chars() {
                match button {
                    'U' => codes.push(2),
                    'D' => codes.push(7),
                    'L' => codes.push(12),
                    'R' => codes.push(8),
                    'A' => codes.push(1),
                    'B' => self.machine.power_button(true),
                    _ => return Err(format!("no button {button}\n{USAGE}")),
                }
            }
            match codes[..] {
                [] => {}
                [one] => self.machine.hold(Some(one)),
                [one, two] => self.machine.hold_two([one, two]),
                _ => return Err(format!("{buttons}: the camera sees two buttons at a time, and B")),
            }
            self.run(seconds)?;
        }
        self.machine.hold(None);
        self.machine.power_button(false);
        self.run(0.05)
    }

    /// By the second menu, where OK saves the state and Right loads it, until the program says how it went
    fn state(&mut self, load: bool) -> Result<(), String> {
        let before = self.machine.serial().len();
        for buttons in [&[2, 7][..], &[2, 7], if load { &[8] } else { &[1] }] {
            match *buttons {
                [one, two] => self.machine.hold_two([one, two]),
                _ => self.machine.hold(Some(buttons[0])),
            }
            self.run(0.15)?;
            self.machine.hold(None);
            self.run(0.15)?;
        }
        let from = self.time;
        while self.time < from + 20.0 {
            let said = self.machine.serial();
            if let Some(line) = said[before..].lines().find(|l| l.contains("game.state: ")) {
                if !line.ends_with(if load { ": read" } else { ": written" }) {
                    return Err(line.into());
                }
                self.start_measuring();
                return Ok(());
            }
            self.run(0.1)?;
        }
        Err("the state's menu did not answer".into())
    }

    fn step(&mut self, step: &str) -> Result<(), String> {
        if let Some(live) = &mut self.live {
            live.step = step.into();
        }
        if step == "p" {
            return self.picture();
        }
        if step == "save" || step == "load" {
            return self.state(step == "load");
        }
        if let Some(seconds) = step.strip_prefix('w') {
            return self.run(number(seconds)?);
        }
        let (rest, pause) = step.split_once('/').unwrap_or((step, "0.3"));
        let (rest, times) = rest.split_once('*').unwrap_or((rest, "1"));
        let (buttons, held) = rest.split_once(':').unwrap_or((rest, "0.12"));
        for _ in 0..number(times)? as u32 {
            self.press(buttons, number(held)?)?;
            self.run(number(pause)?)?;
        }
        Ok(())
    }

    fn print_profile(&self) {
        let mut most: Vec<_> = self.profile.iter().map(|(f, n)| (*n, *f)).collect();
        most.sort_by(|a, b| b.cmp(a));
        println!("The processor's time:");
        for (n, function) in most.into_iter().take(12) {
            println!(
                "{:6.1} %  {}",
                n as f64 * 100.0 / self.samples as f64,
                self.symbols.name(function)
            );
        }
    }
}

fn number(text: &str) -> Result<f64, String> {
    text.parse().map_err(|_| format!("{text:?} is no number\n{USAGE}"))
}
fn read(file: &str) -> Result<Vec<u8>, String> {
    std::fs::read(file).map_err(|e| format!("{file}: {e}"))
}
fn write(file: &str, data: &[u8]) -> Result<(), String> {
    std::fs::write(file, data).map_err(|e| format!("{file}: {e}"))
}

fn play() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut option = |name: &str| {
        let at = args.iter().position(|a| a == name).filter(|at| at + 1 < args.len())?;
        args.drain(at..at + 2).nth(1)
    };
    let (sav, state) = (option("--sav"), option("--state"));
    let (date, folder) = (option("--date"), option("--live"));
    let [elf, game, prefix, steps @ ..] = &args[..] else {
        return Err(USAGE.into());
    };
    let elf = read(elf)?;
    let mut files = vec![("ROMS/GBA/game.gba".to_string(), read(game)?)];
    if let Some(file) = sav {
        files.push(("ROMS/GBA/game.sav".into(), read(&file)?));
    }
    let from_state = state.is_some();
    if let Some(file) = state {
        files.push(("ROMS/GBA/game.state".into(), read(&file)?));
    }
    let mut machine = Machine::app(vec![0; ROM_SIZE], vec![0xFF; FLASH_SIZE], &elf)?;
    machine.power_button(false);
    machine.insert_card(&files)?;
    let date = parse_date(date.as_deref().unwrap_or("2026-01-01T00:00"))?;
    machine.bus.per.pmu.set_seconds(date as u64);
    let mut player = Player {
        machine,
        symbols: Symbols::new(&elf).ok_or("the program has no symbols")?,
        time: 0.0,
        profile: HashMap::new(),
        samples: 0,
        idle: 0,
        mark: Mark::default(),
        prefix: prefix.clone(),
        pictures: 0,
        printed: 0,
        live: folder.map(|f| Live::new(&f, game)),
    };
    // The list of games, with this one alone
    player.run(1.0)?;
    player.press("A", 0.12)?;
    if from_state {
        while player.frames() < 3 {
            if player.time > 60.0 {
                return Err("the game does not start".into());
            }
            player.run(0.1)?;
        }
        player.state(true)?;
    }
    let result = steps.iter().try_for_each(|s| player.step(s));
    if let (Err(why), Some(live)) = (&result, &mut player.live) {
        live.note = why.clone();
    }
    player.show(true);
    player.print_profile();
    for (name, data) in player.machine.card_files()? {
        for kind in ["sav", "state"] {
            if name.eq_ignore_ascii_case(&format!("ROMS/GBA/game.{kind}")) {
                write(&format!("{prefix}.{kind}"), &data)?;
                println!("{prefix}.{kind}: {} bytes", data.len());
            }
        }
    }
    if let (Ok(()), Some(live)) = (&result, &player.live) {
        live.remove();
    }
    result
}

fn main() -> ExitCode {
    match play() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
