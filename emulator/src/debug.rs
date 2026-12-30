//! Observers for the stock firmware. They only look: nothing here changes what the code does.
use crate::machine::Machine;

/// The stock firmware's debug print, reduced to `mov pc, lr` in this build (read): its texts go nowhere on the camera.
const PRINT: u32 = 0x514;
/// uC/OS-II task table by priority (read, 0x3B48 and 0x3C10); task record: +0 stack pointer, +0x1C event waited for,
/// +0x2A ticks left, +0x2C state (read, for the offsets that the scheduler code uses; the names are uC/OS-II's).
const TASKS: u32 = 0xb_6fd4;

fn text(m: &mut Machine, a: u32) -> String {
    m.bus
        .peek(a, 200)
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| *b as char)
        .collect()
}

/// If the next instruction is the debug print, the text it was given.
pub fn debug_print(m: &mut Machine) -> Option<String> {
    if m.cpu.pc() != PRINT || !m.bus.sdram_at_0 || m.bus.peek32(PRINT) != 0xe1a0_f00e {
        return None;
    }
    let f: Vec<char> = text(m, m.cpu.reg(0)).chars().collect();
    let sp = m.cpu.reg(13);
    let mut n = 0;
    let mut arg = |m: &mut Machine| {
        n += 1;
        if n < 4 {
            m.cpu.reg(n)
        } else {
            m.bus.peek32(sp.wrapping_add(4 * (n as u32 - 4)))
        }
    };
    let mut s = String::new();
    let mut i = 0;
    while i < f.len() {
        if f[i] != '%' {
            s.push(f[i]);
            i += 1;
            continue;
        }
        i += 1;
        while i < f.len() && (f[i].is_ascii_digit() || "-+ #.lh".contains(f[i])) {
            i += 1;
        }
        match f.get(i) {
            Some('%') => s.push('%'),
            Some('d' | 'i') => s += &(arg(m) as i32).to_string(),
            Some('u') => s += &arg(m).to_string(),
            Some('c') => s.push(arg(m) as u8 as char),
            Some('s') => {
                let a = arg(m);
                s += &text(m, a);
            }
            Some(_) => s += &format!("{:x}", arg(m)),
            None => {}
        }
        i += 1;
    }
    Some(s)
}

/// The tasks, what they wait for, and the likely return addresses on their stacks (words that follow a BL).
pub fn tasks(m: &mut Machine) -> String {
    let mut out = String::new();
    for prio in 0..64 {
        let t = m.bus.peek32(TASKS + 4 * prio);
        if !(0x1000..crate::bus::SDRAM_SIZE as u32).contains(&t) || t & 3 != 0 {
            continue;
        }
        let sp = m.bus.peek32(t);
        let ticks = m.bus.peek32(t + 0x28) >> 16;
        let state = m.bus.peek32(t + 0x2c) & 0xff;
        let what = match state {
            0 if ticks > 0 => "sleeps",
            0 => "ready",
            1 => "waits for a semaphore",
            2 => "waits for a mailbox",
            4 => "waits for a queue",
            8 => "suspended",
            0x10 => "waits for a mutex",
            0x20 => "waits for flags",
            _ => "?",
        };
        let mut calls = vec![format!("0x{:x}", m.bus.peek32(sp + 15 * 4))];
        for i in 16..200 {
            let w = m.bus.peek32(sp + 4 * i);
            if w & 3 == 0
                && (0x100..0xb0000).contains(&w)
                && m.bus.peek32(w - 4) >> 24 == 0xeb
                && calls.len() < 8
            {
                calls.push(format!("0x{w:x}"));
            }
        }
        out += &format!(
            "  {prio:>2} {what:<22} event {:<#9x} ticks {ticks:<5} at {}\n",
            m.bus.peek32(t + 0x1c),
            calls.join(" < ")
        );
    }
    out
}
