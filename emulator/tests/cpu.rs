//! What tests/unicorn.rs cannot compare: exceptions, modes, and the ARM7TDMI's treatment of unaligned addresses,
//! of r15 as an operand and of later architectures' instructions. Expected values: ARM7TDMI manual (DDI 0029) and
//! the ARM architecture reference manual.
mod common;
use common::Ram;
use h92emu::cpu::*;

/// CPU in supervisor mode, interrupts masked, with this ARM code at 0x8000.
fn arm(code: &[u32]) -> (Cpu, Ram) {
    let (mut c, mut m) = (Cpu::new(), Ram::new());
    code.iter()
        .enumerate()
        .for_each(|(i, w)| m.put32(0x8000 + 4 * i as u32, *w));
    c.set_pc_bx(0x8000);
    (c, m)
}
fn thumb(code: &[u16]) -> (Cpu, Ram) {
    let (mut c, mut m) = (Cpu::new(), Ram::new());
    code.iter()
        .enumerate()
        .for_each(|(i, w)| m.put16(0x8000 + 2 * i as u32, *w));
    c.set_pc_bx(0x8001);
    (c, m)
}
fn steps(c: &mut Cpu, m: &mut Ram, n: usize) {
    for _ in 0..n {
        assert_eq!(c.step(m), Event::None);
    }
}

#[test]
fn starts_like_a_reset() {
    let c = Cpu::new();
    assert_eq!((c.pc(), c.cpsr()), (0, SVC | I | F));
}

#[test]
fn unaligned_loads_are_rotated() {
    // ldr r0,[r1] / ldrh r2,[r1] / ldrsh r3,[r1]
    let (mut c, mut m) = arm(&[0xe5910000, 0xe1d120b0, 0xe1d130f0]);
    m.put32(0x10000, 0x8433_2211);
    c.set_reg(1, 0x10001);
    steps(&mut c, &mut m, 3);
    assert_eq!(c.reg(0), 0x1184_3322);
    assert_eq!(c.reg(2), 0x1100_0022); // halfword 0x2211 rotated right by 8
    assert_eq!(c.reg(3), 0x22); // the byte, sign-extended
}

#[test]
fn unaligned_stores_are_aligned_down() {
    // str r0,[r1] / strh r0,[r1,#4]
    let (mut c, mut m) = arm(&[0xe5810000, 0xe1c100b4]);
    c.set_reg(0, 0x1234_5678);
    c.set_reg(1, 0x10003);
    steps(&mut c, &mut m, 2);
    assert_eq!(
        (m.get32(0x10000), m.get32(0x10004)),
        (0x1234_5678, 0x5678_0000)
    );
}

#[test]
fn r15_as_an_operand() {
    // mov r0,pc / add r1,pc,r2,lsl r3 / str pc,[r4]
    let (mut c, mut m) = arm(&[0xe1a0000f, 0xe08f1312, 0xe584f000]);
    c.set_reg(4, 0x10000);
    steps(&mut c, &mut m, 3);
    assert_eq!(c.reg(0), 0x8008);
    assert_eq!(c.reg(1), 0x8004 + 12);
    assert_eq!(m.get32(0x10000), 0x8008 + 12);
}

#[test]
fn interworking() {
    // ldr pc,[r0]: ARMv4 ignores bit 0 and stays in ARM state; bx r1 goes to Thumb; there, bx pc returns to ARM.
    let (mut c, mut m) = arm(&[0xe590f000]);
    m.put32(0x10000, 0x8101);
    m.put32(0x8100, 0xe12fff11);
    m.put16(0x8200, 0x4778);
    c.set_reg(0, 0x10000);
    c.set_reg(1, 0x8201);
    steps(&mut c, &mut m, 1);
    assert_eq!((c.pc(), c.thumb()), (0x8100, false));
    steps(&mut c, &mut m, 1);
    assert_eq!((c.pc(), c.thumb()), (0x8200, true));
    steps(&mut c, &mut m, 1);
    assert_eq!((c.pc(), c.thumb()), (0x8204, false));
}

#[test]
fn thumb_bl_and_pop_pc() {
    // bl 0x8100 (two halves); at 0x8100 push {r0,lr} / pop {r0,pc}
    let (mut c, mut m) = thumb(&[0xf000, 0xf87e]);
    m.put16(0x8100, 0xb501);
    m.put16(0x8102, 0xbd01);
    c.set_reg(13, 0x10100);
    steps(&mut c, &mut m, 2);
    assert_eq!((c.pc(), c.reg(14)), (0x8100, 0x8005));
    steps(&mut c, &mut m, 2);
    assert_eq!((c.pc(), c.thumb(), c.reg(13)), (0x8004, true, 0x10100));
}

#[test]
fn banked_registers() {
    let mut c = Cpu::new();
    for (mode, base) in [
        (SYS, 0x100),
        (SVC, 0x200),
        (IRQ, 0x300),
        (UND, 0x400),
        (ABT, 0x500),
        (FIQ, 0x600),
    ] {
        c.set_cpsr(mode | I | F);
        for n in 8..15 {
            c.set_reg(n, base + n as u32);
        }
        c.set_spsr(base >> 4);
    }
    let all = |c: &mut Cpu, mode| {
        c.set_cpsr(mode | I | F);
        [c.reg(8), c.reg(12), c.reg(13), c.reg(14)]
    };
    assert_eq!(all(&mut c, FIQ), [0x608, 0x60c, 0x60d, 0x60e]);
    // r8-r12 are shared by the others: ABT wrote them last
    assert_eq!(all(&mut c, SYS), [0x508, 0x50c, 0x10d, 0x10e]);
    assert_eq!(all(&mut c, USR), [0x508, 0x50c, 0x10d, 0x10e]);
    assert_eq!(all(&mut c, SVC), [0x508, 0x50c, 0x20d, 0x20e]);
    assert_eq!(c.spsr(), 0x20);
    assert_eq!(all(&mut c, IRQ), [0x508, 0x50c, 0x30d, 0x30e]);
    assert_eq!(all(&mut c, UND), [0x508, 0x50c, 0x40d, 0x40e]);
}

#[test]
fn irq_and_return() {
    // cmp r0,r0 / nop, interrupted in between; at 0x18 subs pc,lr,#4
    let (mut c, mut m) = arm(&[0xe1500000, 0xe1a00000]);
    m.put32(0x18, 0xe25ef004);
    c.set_cpsr(SYS);
    steps(&mut c, &mut m, 1);
    let before = c.cpsr();
    c.irq_line = true;
    let mut d = c.clone();
    d.exception(0x18, IRQ, 0x8008);
    assert_eq!((d.pc(), d.reg(14), d.spsr()), (0x18, 0x8008, before));
    assert_eq!(d.cpsr() & 0xff, IRQ | I);
    steps(&mut c, &mut m, 1); // takes the interrupt and runs the handler's instruction
    assert_eq!((c.pc(), c.cpsr(), c.taken[6]), (0x8004, before, 1));
    // masked: not taken
    c.set_cpsr(SYS | I);
    steps(&mut c, &mut m, 1);
    assert_eq!((c.pc(), c.taken[6]), (0x8008, 1));
}

#[test]
fn irq_from_thumb() {
    let (mut c, mut m) = thumb(&[0x46c0, 0x46c0]);
    m.put32(0x18, 0xe25ef004);
    c.set_cpsr(SYS | T);
    steps(&mut c, &mut m, 1);
    c.irq_line = true;
    steps(&mut c, &mut m, 1);
    assert_eq!((c.pc(), c.thumb()), (0x8002, true));
}

#[test]
fn fiq_masks_both() {
    let (mut c, mut m) = arm(&[0xe1a00000]);
    c.set_cpsr(SYS);
    c.fiq_line = true;
    c.irq_line = true;
    m.put32(0x1c, 0xe1a00000);
    steps(&mut c, &mut m, 1);
    assert_eq!(
        (c.pc(), c.cpsr() & 0xff, c.reg(14)),
        (0x20, FIQ | I | F, 0x8004)
    );
}

#[test]
fn swi_from_both_states() {
    let (mut c, mut m) = arm(&[0xef123456]);
    c.set_cpsr(USR);
    assert_eq!(c.step(&mut m), Event::Swi(0x123456));
    assert_eq!(
        (c.pc(), c.reg(14), c.spsr(), c.cpsr()),
        (8, 0x8004, USR, SVC | I)
    );
    let (mut c, mut m) = thumb(&[0xdf42]);
    c.set_cpsr(USR | T);
    assert_eq!(c.step(&mut m), Event::Swi(0x42));
    assert_eq!(
        (c.pc(), c.reg(14), c.spsr(), c.cpsr()),
        (8, 0x8002, USR | T, SVC | I)
    );
}

#[test]
fn later_architectures_are_undefined() {
    // clz, blx r1, mcr p15, mrc p15, cdp, bkpt is left out (unpredictable before v5)
    for op in [
        0xe16f0f11, 0xe12fff31, 0xee010f10, 0xee110f10, 0xee000000, 0xe7f000f0,
    ] {
        let (mut c, mut m) = arm(&[op]);
        assert_eq!(c.step(&mut m), Event::Undefined(op), "{op:08x}");
        assert_eq!((c.pc(), c.reg(14), c.cpsr() & 31), (4, 0x8004, UND));
    }
}

#[test]
fn user_bank_transfers() {
    // stmia r0,{r13,r14}^ / ldmia r1,{r13,r14}^ from supervisor mode
    let (mut c, mut m) = arm(&[0xe8c06000, 0xe8d16000]);
    c.set_cpsr(SYS | I | F);
    c.set_reg(13, 0x1111);
    c.set_reg(14, 0x2222);
    c.set_cpsr(SVC | I | F);
    c.set_reg(13, 0x3333);
    c.set_reg(0, 0x10000);
    c.set_reg(1, 0x10100);
    m.put32(0x10100, 0x4444);
    m.put32(0x10104, 0x5555);
    steps(&mut c, &mut m, 2);
    assert_eq!(
        (m.get32(0x10000), m.get32(0x10004), c.reg(13)),
        (0x1111, 0x2222, 0x3333)
    );
    c.set_cpsr(SYS | I | F);
    assert_eq!((c.reg(13), c.reg(14)), (0x4444, 0x5555));
}

#[test]
fn exception_return_by_ldm() {
    // ldmfd sp!,{r0,pc}^ restores the CPSR, here to Thumb in user mode
    let (mut c, mut m) = arm(&[0xe8fd8001]);
    c.set_spsr(USR | T | Z);
    c.set_reg(13, 0x10000);
    m.put32(0x10000, 7);
    m.put32(0x10004, 0x8102);
    steps(&mut c, &mut m, 1);
    assert_eq!((c.pc(), c.cpsr(), c.reg(0)), (0x8102, USR | T | Z, 7));
    c.set_cpsr(SVC);
    assert_eq!(c.reg(13), 0x10008);
}

#[test]
fn user_mode_cannot_change_mode() {
    // msr cpsr_cf,r0
    let (mut c, mut m) = arm(&[0xe129f000]);
    c.set_cpsr(USR);
    c.set_reg(0, N | SVC | I);
    steps(&mut c, &mut m, 1);
    assert_eq!(c.cpsr(), N | USR);
}
