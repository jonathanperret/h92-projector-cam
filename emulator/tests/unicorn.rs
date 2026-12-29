//! Compares random single instructions with Unicorn's results (tests/data/unicorn.txt, made by tools/gen_vectors.py).
mod common;
use common::Ram;
use h92emu::cpu::{Cpu, Event};
use std::collections::BTreeMap;

const EDGE: [u32; 8] = [0, 1, 0xffff_ffff, 0x8000_0000, 0x7fff_ffff, 0xff, 32, 31];

fn state(seed: u32) -> ([u32; 15], u32) {
    let mut x = seed.wrapping_mul(2654435761).wrapping_add(12345).max(1);
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    let mut r = [0; 15];
    for q in &mut r {
        let (k, v) = (next() >> 8 & 3, next());
        *q = [
            v,
            0x14000 + (v & 0x7ffc),
            v >> 5 & 63,
            EDGE[(v >> 5 & 7) as usize],
        ][k as usize];
    }
    (r, next() & 0xf000_0000)
}

#[test]
fn same_results_as_unicorn() {
    let text = include_str!("data/unicorn.txt");
    let (mut count, mut failures) = ([0; 2], vec![]);
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
    for line in text.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let thumb = f[0] == "T";
        let (r, flags) = state(f[1].parse().unwrap());
        let op = hex(f[2]);
        let mut m = Ram::new();
        for a in 0..0x10000u32 {
            m.b[0x10000 + a as usize] = (a.wrapping_mul(167) + (a >> 8) * 91 + 13) as u8;
        }
        m.put32(0x8000, op);
        let mut c = Cpu::new();
        c.set_cpsr(flags | 0xd3);
        c.set_pc_bx(0x8000 | thumb as u32);
        (0..15).for_each(|i| c.set_reg(i, r[i]));
        let ev = c.step(&mut m);

        let (mut want, mut bytes) = (r, BTreeMap::new());
        for x in &f[5..] {
            let (k, v) = x.split_once('=').unwrap();
            match k.strip_prefix('r') {
                Some(n) => want[n.parse::<usize>().unwrap()] = hex(v),
                None => drop(bytes.insert(hex(&k[1..]), hex(v) as u8)),
            }
        }
        let got: [u32; 15] = std::array::from_fn(|i| c.reg(i));
        if ev != Event::None
            || got != want
            || c.pc() != hex(f[3])
            || c.cpsr() != hex(f[4])
            || m.wrote != bytes
        {
            failures.push(format!(
                "{line}\n   got {ev:?} pc={:x} cpsr={:x} {got:x?} {:x?}",
                c.pc(),
                c.cpsr(),
                m.wrote
            ));
        }
        count[thumb as usize] += 1;
    }
    println!(
        "{} ARM and {} Thumb instructions compared, {} differ",
        count[0],
        count[1],
        failures.len()
    );
    assert!(count[0] > 1000 && count[1] > 1000);
    assert!(
        failures.is_empty(),
        "{} differ:\n{}",
        failures.len(),
        failures[..failures.len().min(12)].join("\n")
    );
}
