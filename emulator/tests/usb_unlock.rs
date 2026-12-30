//! The stock firmware's own USB command code, stock and with the one-byte patch of ../tools/mkupdate.py.
//! Reads the flash dump from ../dumps. The routines that drive the USB hardware are replaced.
use h92emu::cpu::Event;
use h92emu::image;
use h92emu::machine::Machine;
use std::collections::VecDeque;

const ST: u32 = 0xbbb6c;
const LUNS: u32 = 0xada64;
const CSW: u32 = 0x300000;
const END: u32 = 0x3f0000;

struct Session {
    m: Machine,
    sent: Vec<Vec<u8>>,
    inbox: VecDeque<Vec<u8>>,
}

impl Session {
    fn new(patched: bool) -> Self {
        let mut flash = image::load(&image::dumps_dir().join("flash.bin")).unwrap();
        if patched {
            image::patch_usb_unlock(&mut flash).unwrap();
        }
        let mut m = Machine::direct(vec![0; image::ROM_SIZE], flash);
        m.bus.poke(ST, &[0; 0x5c]);
        m.bus.poke32(ST + 4, LUNS);
        m.bus.poke32(ST + 8, CSW);
        Session {
            m,
            sent: vec![],
            inbox: VecDeque::new(),
        }
    }

    fn call(&mut self, f: u32, r0: u32) {
        let m = &mut self.m;
        m.cpu.set_reg(13, 0x3e0000);
        m.cpu.set_reg(14, END);
        m.cpu.set_reg(0, r0);
        m.cpu.set_pc_bx(f);
        for _ in 0..200_000 {
            let (r0, r1) = (m.cpu.reg(0), m.cpu.reg(1));
            match m.cpu.pc() {
                END => return,
                0x5cfd0 => self.sent.push(m.bus.peek(r0, r1 as usize)),
                0x5d160 => {
                    let d = self.inbox.pop_front().expect("nothing to receive");
                    m.bus.poke(r0, &d)
                }
                0x5d4c0 | 0x10cb8 | 0x5d458 | 0x5d3ec => {}
                _ => {
                    assert_eq!(m.step(), Event::None);
                    continue;
                }
            }
            let lr = m.cpu.reg(14);
            m.cpu.set_pc_bx(lr);
        }
        panic!("{f:x} did not return");
    }

    /// One command block, in its USB wrapper. Returns what the stock firmware sends.
    fn cmd(&mut self, op: u16, body: &[u8], n: u32, data: Option<&[u8]>) -> Vec<Vec<u8>> {
        self.sent.clear();
        let mut cbw = b"USBC".to_vec();
        cbw.extend(7u32.to_le_bytes());
        cbw.extend(n.to_le_bytes());
        cbw.extend([if data.is_some() { 0 } else { 0x80 }, 0, 16]);
        cbw.extend(op.to_be_bytes());
        cbw.extend(body);
        cbw.resize(15 + 14, 0);
        cbw.extend(b"GP");
        self.m.bus.poke(ST + 0x30, &cbw);
        self.m.bus.poke32(ST + 0x18, n);
        self.call(0x10700, op as u32);
        if let Some(d) = data {
            self.inbox.push_back(d.to_vec());
            self.call(0x1003c, 0x26);
        }
        self.sent.clone()
    }

    /// Read a word before the handshake (must be refused), do the handshake, read again.
    fn handshake_and_read(&mut self) -> Vec<Vec<u8>> {
        self.m.bus.poke32(0x200000, 0x11223344);
        let a = 0x200000u32.to_be_bytes();
        let before = self.cmd(0xfd28, &a, 4, None);
        assert_eq!((&before[0][..4], before[0][12]), (&b"USBS"[..], 1));
        let r: Vec<u8> = (1..8).collect();
        let sum = r.iter().map(|b| *b as u16).sum::<u16>() ^ 0x4750;
        assert_eq!(self.cmd(0xf0f0, &r, 2, None), [sum.to_be_bytes().to_vec()]);
        self.cmd(0xfd28, &a, 4, None)
    }
}

#[test]
fn stock_refuses_memory_commands() {
    let r = Session::new(false).handshake_and_read();
    println!("stock read a word: {:02x?} (status 1: refused)", r[0]);
    assert_eq!((&r[0][..4], r[0][12]), (&b"USBS"[..], 1));
}

#[test]
fn patched_reads_and_writes_memory() {
    let mut s = Session::new(true);
    let r = s.handshake_and_read();
    println!("patched read a word: {:02x?}", r[0]);
    assert_eq!(r, [[0x11, 0x22, 0x33, 0x44]]);
    let r = s.cmd(
        0xfd2a,
        &0x200000u32.to_be_bytes(),
        4,
        Some(&[0xde, 0xad, 0xbe, 0xef]),
    );
    assert_eq!(s.m.bus.peek32(0x200000), 0xdeadbeef);
    assert_eq!(r.last().unwrap()[12], 0);
    println!("patched write a word: done, status 0");
}

/// ../tools/ram/identity.s reads the numbers of the flash chip with the stock firmware's own routines, and changes
/// nothing.
#[test]
fn flash_identity_from_ram() {
    const CODE: u32 = 0x7f_e000;
    let code = image::load(&image::dumps_dir().join("../tools/ram/identity.bin")).unwrap();
    let id: Vec<u8> = (0..3088u32).map(|i| (i * 167 + i / 256) as u8).collect();
    let mut s = Session::new(true);
    s.m.bus.per.flash.set_identity(&id).unwrap();
    let flash = s.m.bus.per.flash.data.clone();
    let command = s.m.bus.peek(0xc001_0000, 0x40);
    s.m.bus.poke(CODE, &code);
    s.m.bus.poke32(ST + 0x18, 12);
    // Twice, as read_identity.py does
    for _ in 0..2 {
        s.sent.clear();
        s.call(CODE, 0xf1f1);
        assert_eq!((s.sent.len(), &s.sent[0][..4]), (1, &b"H92I"[..]));
        let at = u32::from_le_bytes(s.sent[0][4..8].try_into().unwrap());
        assert_eq!(at, CODE + code.len() as u32 - 3148);
        let raw = s.m.bus.peek(at, 3148);
        assert_eq!(raw[..8], [0; 8]);
        assert_eq!(raw[12..28], id[..16]);
        for i in 0..12 {
            assert_eq!(raw[28 + 260 * i + 1..][..256], id[16 + 256 * i..][..256]);
        }
    }
    let f = &s.m.bus.per.flash;
    assert_eq!((f.erases, f.programs, f.unknown.len()), (0, 0, 0));
    assert!(f.data == flash);
    assert_eq!(s.m.bus.peek(0xc001_0000, 0x40), command);
}

/// ../tools/ram/flash_disk.s writes the flash with its own driver. The BootROM's variant of the same code is tested by
/// ../tools/test_write_flash.py.
#[test]
fn flash_written_from_ram() {
    const CODE: u32 = 0x7f_e000;
    const BUFFER: u32 = 0xf800_0400;
    const AT: usize = 0x7f_0000;
    let code = image::load(&image::dumps_dir().join("../tools/ram/flash_disk.bin")).unwrap();
    let mut s = Session::new(true);
    let before = s.m.bus.per.flash.data.clone();
    s.m.bus.per.flash.busy_reads = 3;
    s.m.bus.poke(CODE, &code);
    // The controller's registers, as something to be put back: +0, +4, +8, +2C
    let held = [(0, 0x35), (4, 0xeb), (8, 0x0040_00aa), (0x2c, 1)];
    for (o, v) in held {
        s.m.bus.per.write(0xc001_0000 + o, v, !0, s.m.cpu.steps);
    }
    let data: Vec<u8> = (0..512u32).map(|i| (i * 7 + i / 256) as u8).collect();
    s.m.bus.poke(BUFFER, &data);
    let sum = data.chunks(4).fold(0u32, |v, w| {
        v.rotate_right(1)
            .wrapping_add(u32::from_le_bytes(w.try_into().unwrap()))
    });
    let mut ask = |op: u8, at: usize, sum: u32| {
        let mut c = vec![0xf1, 0xf1, op];
        c.extend(&(at as u32).to_be_bytes()[1..]);
        c.extend(sum.to_be_bytes());
        s.m.bus.poke(ST + 0x3f, &c);
        s.m.bus.poke32(ST + 0x18, 12);
        s.sent.clear();
        s.call(CODE, 0xf1f1);
        assert_eq!(s.sent[0].len(), 12);
        assert_eq!(s.sent[0][4..7], [0x85, 0x60, 0x17]);
        for (o, v) in held {
            let now = s.m.bus.per.read(0xc001_0000 + o, s.m.cpu.steps).0;
            // Bits 0 and 13 to 15 of +0 are the controller's own
            assert_eq!(now & !0xe001, v & !0xe001, "+{o:x}");
        }
        let f = &s.m.bus.per.flash;
        assert_eq!(f.too_early, 0);
        (s.sent[0][0], f.data.clone())
    };
    let mut written = before.clone();
    written[AT..AT + 512].copy_from_slice(&data);
    assert!(ask(0x02, AT, sum ^ 1) == (1, before.clone()));
    // The controller cannot fetch from the internal RAM: it writes zeros, as the camera did
    let mut zeros = before.clone();
    zeros[AT..AT + 512].fill(0);
    assert!(ask(0x02, AT, sum) == (0, zeros));
    assert!(ask(0x20, AT, 0) == (0, before.clone()));
    assert!(ask(0x12, AT, sum) == (0, written));
    assert!(ask(0x20, AT, 0) == (0, before));
}
