# Timers

Eight up-counting timers, `0x20` apart from `0xC0020000` (*read*, *run*). Timers 0 to 7 are `A` to
`H` in the *Generalplus SDK*'s names.

| Offset | Name, for timer 0 | Meaning |
|---|---|---|
| 0x0 | `R_TIMERA_CTRL` | Control. Bits 3:0: clock source A. Bits 7:4: source B, a gate. Bits 9:8 and 12:10: edge select of the external inputs (*Generalplus SDK*); the meaning of the values is not known here. Bit 13: 1 enables the timer, 0 stops it. Bit 14: interrupt enable: 1 enables it, 0 disables it. Bit 15: overflow flag; 1 = the counter has overflowed, write 1 to clear |
| 0x4 | `R_TIMERA_CCP_CTRL` | Control of capture, compare and PWM (*Generalplus SDK*) |
| 0x8 | `R_TIMERA_PRELOAD` | Reload value (preload) of the counter; the register keeps 32 bits (*seen*) |
| 0xC | `R_TIMERA_CCP_REG` | Value for capture, compare or PWM (*Generalplus SDK*) |
| 0x10 | `R_TIMERA_UPCOUNT` | Current value of the counter, which counts up on 16 bits (*seen*) and is reloaded from the preload on overflow. Writing it has no effect on a stopped timer (*seen*) |

| Source A | Rate | Known |
|---|---|---|
| 0 | CPU clock / 2 | *read* |
| 1 | CPU clock / 256 | *read*; *seen* to agree with the three below at 144 MHz |
| 2 | 32768 Hz | *Generalplus SDK*, *seen*: 32757 Hz |
| 3 | 8192 Hz | *Generalplus SDK*, *seen*: 8191 Hz |
| 4 | 4096 Hz | *read*, *Generalplus SDK*, *seen*: 4096 Hz |
| 5 | Constantly 1: the rising edges of source B are then counted | *Generalplus SDK*, *read*, *seen* |
| 6 | Overflow of another timer | *Generalplus SDK* |
| 7, 8 | External input A; constantly 0 | *Generalplus SDK* |

The *seen* rates were measured against a CPU clock taken as 144 MHz. **Starting a timer loads its
preload into the counter** (*seen*).

**The counter has 16 bits** (*seen*): with a preload of `0xFFF0`, `0x1FFF0` or `0xFFFFFFF0` it
starts at `0xFFF0`, goes up to `0xFFFF`, then overflows to `0xFFF0` and sets the flag: a period of
16 counts. The data sheet says 32. The preload for a frequency f is 65536 − rate / f.

**Source B gates source A** (*seen*): the timer counts while B is at 1. More exactly, it counts the
rising edges of A AND B (*inferred*): with source A constantly 1, one count for each rising edge of
B. Measured in 62.50 ms, names from the *Generalplus SDK*:

| Source B | What it is | Counts with source A 1 | With source A 5 |
|---|---|---|---|
| 0 | 2048 Hz, a square wave | Half of them; paused 128 times | 128 |
| 1 | 1024 Hz, the same | Half; 64 times | 64 |
| 2 | 256 Hz, the same | Half; 16 times | 16 |
| 3 | [Time base](#time-bases) B, which was disabled | None | None |
| 4 | Time base A, which was running, with setting 2 | All, without a pause | None |
| 5 | Constantly 0 | None | None |
| 6 | Constantly 1; what the stock firmware uses | All | 1, at the start |
| 7 | External input B: a pulse at each falling edge of `IOC13`, the projector's TE signal | 3, some 20.33 ms apart | 3, 20.32 ms apart |
| 8 to 11, 14 | Constantly 0; not in the *Generalplus SDK* | None | None |
| 12, 13, 15 | Constantly 1; not in the *Generalplus SDK* | All | 1, at the start |

A time base as source B is probably a square wave of its rate (*inferred*): the two results for A
fit one of 2 Hz, sampled in a high half-period, then in a low one.

A routine that the stock firmware never calls sets source A 5 with source B 2, 1 or 0 (*read*).

**A timer can count the projector's refreshes**, without the CPU: source A 5 with source B 7,
control register (+0x0) = `0x2075`. It counts the falling edges of `IOC13` (*seen*): 99 counts, each
within 7 µs of a falling edge of that pin, none that close to a rising edge of it or to an edge of
`IOC12`, the screen's. With source A 1, some 11000 counts between two of them, each gave one count
only: so the pulse at the gate is probably short, not the 1.9 ms that the pin stays at 1
(*inferred*). `IOC13` is [external line 1](interrupts.md#external-lines) as well; whether the edge
bit of that line, 0 then, [also chooses the edge counted](../open-questions.md#chip) is not known.

**Example:** [clock](../examples.md#clock-how-fast-is-the-cpu),
[timer](../examples.md#timer-preload-and-count),
[timers](../examples.md#timers-source-b-width-time-bases-which-irq),
[panel](../examples.md#panel-counting-the-projectors-refreshes).

Interrupt lines, timers 0 to 7: `0x39`, `0x31`, `0x2A`, `0x29`, `0x32`, `0x1C`, `0x18`, `0x17`.

In the stock firmware, timer 0 gives a tick of 100 Hz (source 1, preload `0xEA07`), timer 3 is used
for short delays, and timer 4 gives the sample clock of the [sound](audio.md), at twice the sample
rate: 32000 Hz for the start-up sound (source 0, preload `0xF736`) (*run*).

## Time bases

`0xC0030000`: three periodic interrupts, control registers `R_TIMEBASEA_CTRL` (+0x0),
`R_TIMEBASEB_CTRL` (+0x4) and `R_TIMEBASEC_CTRL` (+0x8), with the same bits 13, 14 and 15 as a
timer; `R_TIMEBASE_RESET` (+0x20) = `0x5555` resets them (*read*, *Generalplus SDK*). The stock
firmware does not start them in what was run; its code starts C only (*read*).

**A runs all the same** (*seen*): `R_TIMEBASEA_CTRL` reads `0xA002`, enabled with setting 2, its
interrupt disabled, also right after a press on `Reset` and a restart. No code found starts it, so
it probably runs from reset (*inferred*). B and C read 0.

The lowest bits select the frequency:

| Setting | A (*Generalplus SDK*) | B (*Generalplus SDK*, *seen*) | C (*Generalplus SDK*) |
|---|---|---|---|
| 0 | | 8 Hz; 7.999 measured | 128 Hz |
| 1 | 1 Hz | 16 Hz; 15.998 | 256 Hz |
| 2 | 2 Hz | 32 Hz; 31.996 | 512 Hz |
| 3 | 4 Hz | 64 Hz; 63.993 | 1024 Hz |

Bit 15 is set at each period, with the interrupt disabled too, and **writing 1 clears it at once**
(*seen* on B). The first one after a start comes at any moment of a period: after 2.2, 50.5, 27.8
and 8.7 ms for settings 0 to 3 (*seen*). So a start does not reset the phase (*inferred*).

Interrupt lines, A to C: `0x22`, `0x14`, `0x13` (*read*).

**Example:** [timers](../examples.md#timers-source-b-width-time-bases-which-irq).

**Sources.** Stock firmware: `0x16304`, `0x1634C`, `0x16D98`, `0x17168` (source A 5); time bases
`0x17428`, `0x17698`, `0x176B8`, `0x17C14`, `0x17AA4` (interrupt lines), `0xD93C`, `0xD9D0`,
`0xDAB4` (start of C). BootROM: `0x24E8`, `0x2502`.
