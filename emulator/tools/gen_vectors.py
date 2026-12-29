"""Random single instructions run in Unicorn, for tests/unicorn.rs to compare. Uses nothing from the camera's firmware.

    ../.venv/bin/python tools/gen_vectors.py > tests/data/unicorn.txt

Core: Unicorn's `ti925t`, an ARMv4T model. Left out because Unicorn does not behave as an ARM7TDMI there, or because
the architecture leaves the result open: unaligned accesses, r15 as a stored or shift-by-register operand, base
register in the list of an LDM/STM with write-back. tests/cpu.rs has those that matter, written by hand.

One line per case: A|T, seed, opcode, next pc, CPSR, then the registers changed (r<n>=) and the bytes written (@addr=).
The start state is made from the seed, in the same way here and in the test.
"""
import random, sys
from unicorn import *
from unicorn.arm_const import *

CODE, RAM, SIZE = 0x8000, 0x10000, 0x10000
REGS = [UC_ARM_REG_R0 + i for i in range(13)] + [UC_ARM_REG_R13, UC_ARM_REG_R14]
EDGE = [0, 1, 0xffffffff, 0x80000000, 0x7fffffff, 0xff, 32, 31]

def rng(seed):
    x = (seed * 2654435761 + 12345) & 0xffffffff or 1
    while True:
        x ^= x << 13 & 0xffffffff; x ^= x >> 17; x ^= x << 5 & 0xffffffff
        yield x

def state(seed):
    g = rng(seed); r = []
    for _ in range(15):
        k, v = next(g) >> 8 & 3, next(g)
        r.append([v, RAM + 0x4000 + (v & 0x7ffc), v >> 5 & 63, EDGE[v >> 5 & 7]][k])
    return r, next(g) & 0xf0000000

def ram():
    return bytes((a * 167 + (a >> 8) * 91 + 13) & 0xff for a in range(SIZE))

def arm(R):
    k, w = R.random(), R.getrandbits(32)
    cond = 0xe0000000 if R.random() < .8 else R.randrange(14) << 28
    rn, rd, rs, rm = w >> 16 & 15, w >> 12 & 15, w >> 8 & 15, w & 15
    if k < .45:                                                     # data processing
        w &= 0x03ffffff
        o = w >> 21 & 15
        if 8 <= o < 12: w = (w | 1 << 20) & ~0xf000; rd = 0
        if rd == 15 and w >> 20 & 1: return
        if not w >> 25 & 1:
            if w & 0x90 == 0x90: w &= ~0x80
            if w & 0x10 and 15 in (rn, rd, rs, rm): return
        if o in (13, 15): w &= ~0xf0000
        return cond | w
    if k < .53:                                                     # MUL, MLA, UMULL ...
        w = w & 0x00ffff0f | 0x90
        if w >> 23 & 1 == 0:
            w &= ~0x400000
            if 15 in (rn, rs, rm) or rn == rm: return
            if not w >> 21 & 1: w &= ~0xf000
            elif rd == 15: return
        elif 15 in (rn, rd, rs, rm) or rn == rd or rn == rm or rd == rm: return
        return cond | w
    if k < .72:                                                     # LDR, STR, LDRB, STRB
        w = w & 0x03ffffff | 1 << 26
        if w >> 25 & 1:
            w &= ~0x10
            if rm == 15 or rm == rn: return
        elif R.random() < .7: w &= ~0xf00
    elif k < .82:                                                   # LDRH, STRH, LDRSB, LDRSH
        w = w & 0x01ffff0f | 0x90 | R.choice((0x20, 0x40, 0x60))
        if w & 0x40 and not w >> 20 & 1: return
        if not w >> 22 & 1:
            w &= ~0xf00
            if rm == 15 or rm == rn: return
        if rd == 15: return
    elif k < .92:                                                   # LDM, STM
        w = w & 0x01bfffff | 1 << 27
        if rn == 15 or w & 0xffff == 0: return
        if w >> 21 & 1 and w >> rn & 1: return
        if not w >> 20 & 1 and w >> 15 & 1: return
        return cond | w
    elif k < .94:                                                   # SWP, SWPB
        if 15 in (rn, rd, rm) or rn in (rd, rm): return
        return cond | w & 0x004ff00f | 0x01000090
    elif k < .97:                                                   # MRS, MSR of the flags
        if rd == 15: return
        return cond | R.choice((0x010f0000 | rd << 12, 0x0328f000 | w & 0xfff, 0x0128f000 | (rm if rm < 15 else 0)))
    elif k < .985: return cond | 0x0a000000 | w & 0x01000fff        # B, BL
    else: return cond | 0x012fff10 | rm if rm < 15 else None        # BX
    if not w >> 24 & 1 and w >> 21 & 1: return                      # LDRT, STRT
    wb = w >> 21 & 1 or not w >> 24 & 1
    if wb and (rn == 15 or rn == rd): return
    if rd == 15 and (not w >> 20 & 1 or w >> 22 & 1): return
    return cond | w

def thumb(R):
    w = R.getrandbits(16)
    if w >> 11 in (0b11101, 0b11110, 0b11111): return               # BLX suffix, BL halves (by hand)
    if w >> 12 == 13 and w >> 8 & 15 >= 14: return
    if w >> 6 == 0b0100001101 and w & 7 == w >> 3 & 7: return        # MUL Rd = Rm
    if w >> 10 == 0b010001:
        if w >> 8 & 3 == 3:
            if w & 0x87: return
        elif w & 0xc0 == 0: return
        elif w >> 8 & 3 == 1 and w & 0x87 == 0x87: return
    if w >> 12 == 0b1011 and (w >> 8 & 15 not in (0, 4, 5, 12, 13) or w >> 9 & 3 == 2 and w & 0x1ff == 0): return
    if w >> 12 == 0b1100:
        if w & 255 == 0 or not w >> 11 & 1 and w >> (w >> 8 & 7) & 1: return
    return w

def main(count):
    R = random.Random(2247); mem = ram(); seed = 0
    u = Uc(UC_ARCH_ARM, UC_MODE_ARM); u.ctl_set_cpu_model(UC_CPU_ARM_TI925T)
    u.mem_map(0, 0x20000)
    bad, wrote = [False], {}
    def access(u, kind, a, n, v, _):
        if a % n or not RAM <= a < RAM + SIZE: bad[0] = True
        if kind == UC_MEM_WRITE:
            for i in range(n): wrote[a + i] = v >> 8 * i & 255
    def unmapped(u, kind, a, n, v, _): bad[0] = True; return False
    u.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, access)
    u.hook_add(UC_HOOK_MEM_READ_UNMAPPED | UC_HOOK_MEM_WRITE_UNMAPPED, unmapped)
    for isa, make, n in (('A', arm, count * 3 // 5), ('T', thumb, count * 2 // 5)):
        done = 0
        while done < n:
            seed += 1; op = make(R)
            if op is None: continue
            r, flags = state(seed); t = isa == 'T'
            u.mem_write(RAM, mem); bad[0] = False; wrote.clear()
            u.mem_write(CODE, op.to_bytes(2 if t else 4, 'little')); u.ctl_remove_cache(CODE, CODE + 16)
            u.reg_write(UC_ARM_REG_CPSR, flags | 0xd3 | (0x20 if t else 0))
            for i, v in zip(REGS, r): u.reg_write(i, v)
            try: u.emu_start(CODE | t, 0xfffffff0, count=1)
            except UcError: continue
            if bad[0]: continue
            if not t and op & 0x0ffffff0 == 0x012fff10 and op & 15 < 15 and r[op & 15] & 3 == 2: continue  # BX to a halfword address in ARM state
            out = [f'r{i}={v:x}' for i, (q, o) in enumerate(zip(REGS, r)) if (v := u.reg_read(q)) != o]
            out += [f'@{a:x}={b:x}' for a, b in sorted(wrote.items())]
            print(isa, seed, f'{op:x}', f'{u.reg_read(UC_ARM_REG_PC):x}', f'{u.reg_read(UC_ARM_REG_CPSR):x}', *out)
            done += 1

main(int(sys.argv[1]) if len(sys.argv) > 1 else 10000)
