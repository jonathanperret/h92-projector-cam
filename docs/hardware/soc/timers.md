# Timers

Eight timers, `0x20` apart from `0xC0020000` (*read*, *run*). Timers 0 to 7 are `A` to `H` in the
*Generalplus SDK*'s names.

| Offset | Name, for timer 0 | Meaning |
|---|---|---|
| 0x0 | `R_TIMERA_CTRL` | 3:0 source A, 7:4 source B, a gate, 9:8 and 12:10 edges of the external inputs (*Generalplus SDK*), 13 run, 14 interrupt, 15 overflow flag (write 1 to clear) |
| 0x4 | `R_TIMERA_CCP_CTRL` | Capture, compare and PWM (*Generalplus SDK*) |
| 0x8 | `R_TIMERA_PRELOAD` | Preload; keeps 32 bits (*seen*) |
| 0xC | `R_TIMERA_CCP_REG` | Value for these (*Generalplus SDK*) |
| 0x10 | `R_TIMERA_UPCOUNT` | Count, up, 16 bits (*seen*); goes back to the preload when it overflows. Writing it has no effect on a stopped timer (*seen*) |

| Source A | Rate | Known |
|---|---|---|
| 0 | CPU clock / 2 | *read* |
| 1 | CPU clock / 256 | *read*; *seen* to agree with the three below at 144 MHz |
| 2 | 32768 Hz | *Generalplus SDK*, *seen*: 32757 Hz |
| 3 | 8192 Hz | *Generalplus SDK*, *seen*: 8191 Hz |
| 4 | 4096 Hz | *read*, *Generalplus SDK*, *seen*: 4096 Hz |
| 5 | Constantly 1: the rises of source B are then what is counted | *Generalplus SDK*, *read*, *seen* |
| 6 | Overflow of another timer | *Generalplus SDK* |
| 7, 8 | External input A; constantly 0 | *Generalplus SDK* |

The *seen* rates were measured against a CPU clock taken as 144 MHz. **Starting a timer loads its
preload into the count** (*seen*).

**The count has 16 bits** (*seen*): with a preload of `0xFFF0`, `0x1FFF0` or `0xFFFFFFF0` it starts
at `0xFFF0`, goes up to `0xFFFF`, then back to `0xFFF0` with the flag, 16 counts in all. The data
sheet says 32. The preload for a frequency f is 65536 − rate / f.

**Source B gates source A** (*seen*): the timer counts while B is at 1. More exactly, it counts the
rises of A and B together (*inferred*): with source A constantly 1, one count for each rise of B.
Measured in 62.50 ms, names from the *Generalplus SDK*:

| Source B | What it is | Counts with source A 1 | With source A 5 |
|---|---|---|---|
| 0 | 2048 Hz, a square wave | Half of them; stood still 128 times | 128 |
| 1 | 1024 Hz, the same | Half; 64 times | 64 |
| 2 | 256 Hz, the same | Half; 16 times | 16 |
| 3 | [Time base](#time-bases) B, which was off | None | None |
| 4 | Time base A, which was running, with setting 2 | All, without a pause | None |
| 5 | Constantly 0 | None | None |
| 6 | Constantly 1; what the stock firmware uses | All | 1, at the start |
| 7 | External input B: a pulse at each fall of `IOC13`, the projector's refresh | 3, some 20.33 ms apart | 3, 20.32 ms apart |
| 8 to 11, 14 | Constantly 0; not in the *Generalplus SDK* | None | None |
| 12, 13, 15 | Constantly 1; not in the *Generalplus SDK* | All | 1, at the start |

A time base as source B is probably a square wave of its rate (*inferred*): the two results for A
fit one of 2 Hz, looked at in a half at 1, then in a half at 0.

A routine that the stock firmware never calls sets source A 5 with source B 2, 1 or 0 (*read*,
`0x17168`).

**A timer can count the projector's refreshes**, without the CPU: source A 5 with source B 7,
`0x2075` in the control register. It counts the falls of `IOC13` (*seen*): 99 counts, each within
7 µs of a fall of that pin, none that close to a rise of it or to a change of `IOC12`, the screen's.
With source A 1, some 11000 counts between two of them, each gave one count only: so the pulse that
gets to the gate is probably short, not the 1.9 ms that the pin stays at 1 (*inferred*). `IOC13` is
[external line 1](interrupts.md#external-lines) as well; whether the edge bit of that line, 0 then,
[also chooses the edge counted](../open-questions.md#chip) is not known.

**Example:** [clock](../examples.md#clock-how-fast-is-the-cpu),
[timer](../examples.md#timer-preload-and-count),
[timers](../examples.md#timers-source-b-width-time-bases-which-irq),
[panel](../examples.md#panel-counting-the-projectors-refreshes).

Interrupt lines, timers 0 to 7: `0x39`, `0x31`, `0x2A`, `0x29`, `0x32`, `0x1C`, `0x18`, `0x17`.

In the stock firmware, timer 0 gives a tick of 100 Hz (source 1, preload `0xEA07`), timer 3 counts
time for short waits, and timer 4 sets the pace of the [sound](audio.md), at twice the sample rate:
32000 Hz for the start-up sound (source 0, preload `0xF736`) (*run*).

## Time bases

`0xC0030000`: three periodic interrupts, control words at +0x0, +0x4 and +0x8 with the same bits 13,
14 and 15 as a timer (`R_TIMEBASEA_CTRL`, `R_TIMEBASEB_CTRL`, `R_TIMEBASEC_CTRL`); +0x20 takes
`0x5555` to reset them (`R_TIMEBASE_RESET`) (*read*, *Generalplus SDK*). The stock firmware does not
start them in what was run; its code starts C only (*read*, `0xD93C`, `0xD9D0`, `0xDAB4`).

**A runs all the same** (*seen*): `R_TIMEBASEA_CTRL` reads `0xA002`, on with setting 2, without its
interrupt, also right after a press on `Reset` and a restart. No code found starts it, so it
probably runs from reset (*inferred*). B and C read 0.

The lowest bits choose the rate:

| Setting | A (*Generalplus SDK*) | B (*Generalplus SDK*, *seen*) | C (*Generalplus SDK*) |
|---|---|---|---|
| 0 | | 8 Hz; 7.999 measured | 128 Hz |
| 1 | 1 Hz | 16 Hz; 15.998 | 256 Hz |
| 2 | 2 Hz | 32 Hz; 31.996 | 512 Hz |
| 3 | 4 Hz | 64 Hz; 63.993 | 1024 Hz |

Bit 15 comes at each period, with the interrupt off too, and **writing 1 clears it at once**
(*seen* on B). The first one after a start comes at any moment of a period: after 2.2, 50.5, 27.8
and 8.7 ms for settings 0 to 3 (*seen*). So a start does not begin a new period (*inferred*); leave
the first out when measuring time.

Interrupt lines, A to C: `0x22`, `0x14`, `0x13` (*read*, `0x17AA4`).

**Example:** [timers](../examples.md#timers-source-b-width-time-bases-which-irq).

**In the emulator**: the timers are modelled with sources A 0 to 5 and all of source B but 7, with
which they stand still; the time bases too, with their interrupts, but for setting 0 of A and
`R_TIMEBASE_RESET`. The slow clocks and the time bases come from one divider that never stops
(*inferred*), and A runs from reset (*inferred*). *Guesses*: a time base that runs is a square wave
as source B, each wave is at 0 in the first half of its period, and the count at a start with
source A 5 comes 64 cycles later.

**Sources.** Stock firmware: `0x16304`, `0x1634C`, `0x16D98`; time bases `0x17428`, `0x17698`,
`0x176B8`, `0x17C14`. BootROM: `0x24E8`, `0x2502`.
