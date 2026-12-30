# Timers

Eight timers, `0x20` apart from `0xC0020000` (*read*, *run*). Timers 0 to 7 are `A` to `H` in the
*SDK*'s names.

| Offset | Name, for timer 0 | Meaning |
|---|---|---|
| 0x0 | `R_TIMERA_CTRL` | 3:0 source A, 7:4 source B, 9:8 and 12:10 edges of the external inputs (*SDK*), 13 run, 14 interrupt, 15 overflow flag (write 1 to clear) |
| 0x4 | `R_TIMERA_CCP_CTRL` | Capture, compare and PWM (*SDK*) |
| 0x8 | `R_TIMERA_PRELOAD` | Preload; keeps 32 bits (*seen*) |
| 0xC | `R_TIMERA_CCP_REG` | Value for these (*SDK*) |
| 0x10 | `R_TIMERA_UPCOUNT` | Count, up; goes back to the preload when it overflows. Writing it has no effect on a stopped timer (*seen*) |

| Source A | Rate | Known |
|---|---|---|
| 0 | CPU clock / 2 | *read* |
| 1 | CPU clock / 256 | *read*; *seen* to agree with the three below at 144 MHz |
| 2 | 32768 Hz | *SDK*, *seen*: 32757 Hz |
| 3 | 8192 Hz | *SDK*, *seen*: 8191 Hz |
| 4 | 4096 Hz | *read*, *SDK*, *seen*: 4096 Hz |
| 5 | Constantly 1: source B is then what is counted (*inferred*) | *SDK*, *read* |
| 6 | Overflow of another timer | *SDK* |
| 7, 8 | External input A; constantly 0 | *SDK* |

The *seen* rates were measured against a CPU clock taken as 144 MHz. **Starting a timer loads its
preload into the count** (*seen*).

Source B gates source A (*inferred*): the stock firmware gives it 6 in all that we have run, which
the *SDK* calls "1", always on. Other values are slow clocks: 0 is 2048 Hz, 1 is 1024 Hz, 2 is
256 Hz; 3 and 4 are time bases B and A, 5 is constantly 0, 7 external input B (*SDK*). A routine
that the stock firmware never calls sets source A 5 with source B 2, 1 or 0 (*read*, `0x17168`). The
preload for a frequency f is 65536 − rate / f. The data sheet says that the timers have 32 bits; the
stock firmware uses 16. Whether the count goes beyond 16 is not known.

**Example:** [clock](../examples.md#clock-how-fast-is-the-cpu),
[timer](../examples.md#timer-preload-and-count).

Interrupt lines, timers 0 to 7: `0x39`, `0x31`, `0x2A`, `0x29`, `0x32`, `0x1C`, `0x18`, `0x17`.

In the stock firmware, timer 0 gives a tick of 100 Hz (source 1, preload `0xEA07`), timer 3 counts
time for short waits, and timer 4 sets the pace of the [sound](audio.md), at twice the sample rate:
32000 Hz for the start-up sound (source 0, preload `0xF736`) (*run*).

## Time bases

`0xC0030000`: three periodic interrupts, control words at +0x0, +0x4 and +0x8 with the same bits 13,
14 and 15 as a timer (`R_TIMEBASEA_CTRL`, `R_TIMEBASEB_CTRL`, `R_TIMEBASEC_CTRL`); +0x20 takes
`0x5555` to reset them (`R_TIMEBASE_RESET`) (*read*, *SDK*). The stock firmware does not start them
in what we have run; its code starts C only (*read*, `0xD93C`, `0xD9D0`, `0xDAB4`).

**A runs all the same** (*seen*): `R_TIMEBASEA_CTRL` reads `0xA002`, on with setting 2, without its
interrupt, also right after a press on `Reset` and a restart. No code found starts it, so it
probably runs from reset (*inferred*). B and C read 0.

The lowest bits choose the rate (*SDK*): for A, 1 to 3 are 1, 2 and 4 Hz; for B, 0 to 3 are 8, 16,
32 and 64 Hz; for C, 0 to 3 are 128, 256, 512 and 1024 Hz. Interrupt lines, A to C: `0x22`, `0x14`,
`0x13` (*read*, `0x17AA4`).

**Example:** [timers](../examples.md#timers-source-b-width-time-bases-which-irq), not yet run on the
camera.

**In the emulator**: the timers are modelled, without source B or source A 6, and with a count
of 16 bits. The time bases are not modelled.

**Sources.** Stock firmware: `0x16304`, `0x1634C`, `0x16D98`; time bases `0x17428`, `0x17698`,
`0x176B8`, `0x17C14`. BootROM: `0x24E8`, `0x2502`.
