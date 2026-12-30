# Examples

Small programs for the camera's chip, in ARM assembly. Each was run on the camera. They run in RAM
beside the stock firmware, restore what they change, and end by themselves. None writes to the
flash.

The code below is the part that matters; the whole is in
[tools/ram/examples](../../tools/ram/examples), with what all of them share in
[example.inc](../../tools/ram/examples/example.inc). Register names are the *Generalplus SDK*'s
([about them](README.md#the-generalplus-sdk)).

## Results

The conditions: the stock firmware running, its USB disk connected to a computer, a card inserted.

| Example | Result |
|---|---|
| [clock](#clock-how-fast-is-the-cpu) | The CPU runs at 144 MHz, measured against three slow clocks, which then have 32757, 8191 and 4096 Hz |
| [timer](#timer-preload-and-count) | Starting the timer loads the preload; writing the count has no effect; the preload register holds 32 bits |
| [loop](#loop-with-the-cache-and-without) | **The loop takes 4014 cycles with the cache, 68948 without** |
| [adc](#adc-buttons-and-battery) | Forty readings with no button held gave 508 to 521; each button's value is in [keys](camera/keys.md) |
| [dma](#dma-a-copy-and-the-cache) | The copy is correct in memory, but **all 64 words read through the cache are stale**. Channel 4 does not run |
| [rtc](#rtc-the-time-of-day) | The time read was 01:11:41, then 01:11:46 after 5.0 s |
| [rtcbits](#rtcbits-what-runs-the-real-time-clock) | **Bit 15 alone enables the clock; a write does not reset the fraction of a second**: written 0.30 s after a new second, the next came 0.70 s later |
| [extrtc](#extrtc-the-power-units-registers) | **The trim values are where the BootROM copies them**: they read `0x26`, 6, 0 and 1. An access takes 5 µs. After Reset and a restart every register was the same, and the counter had kept running |
| [alarmflags](#alarmflags-the-alarms-flag) | **Writing 0 clears the flag, writing 1 leaves it. An alarm time already past does not trigger. The alarm is not on time**: set 0.25 s ahead, it came after 0.03, 0.09 and 0.11 s, and once not within 0.4 s |
| [wake](#wake-an-alarm-left-on) | Nothing lit up at the time of the alarm, which is inconclusive |
| [pllen](#pllen-bit-15-of-r_system_pllen) | **Bit 15 is a read/write bit**: the register read back `0x171D` at once, with no visible effect, then `0x971D` again after it was restored |
| [square](#square-draw-on-the-screen) | The square blinks in the middle of the screen, inverting the USB logo behind it; a frame transfer takes 16.0 ms |
| [turn](#turn-rotate-an-image) | All seven modes give the correct image, with each pixel compared. They take 1792 to 2048 cycles for 32 x 16 pixels |
| [refresh](#refresh-the-panels-refresh-rate) | **The panel refreshes at 49.76 Hz** in one run, at 48.84 Hz in another. A second start 4.98 ms after the first is ignored. The frame transfer takes 16.03 ms |
| [lines](#lines-the-external-interrupt-lines) | **Line 1 follows `IOC13`**: it had 13 flags for 13 rising edges, or 12 for 12 falling edges. Line 0 follows `IOC12`. Line 2 had no edge |
| [handler](#handler-an-interrupt-at-each-projector-refresh) | **The handler was called 13 times for 13 rising edges of `IOC13`**, then 12 times for 12, each time with the pin at 1 |
| [pace](#pace-the-panels-refresh-rate) | **Command `0xB1` changes the refresh rate of both panels**, from 48.8 Hz down to 37.9; see the [warning](camera/screen.md#the-panel) |
| [timers](#timers-source-b-width-time-bases-which-irq) | **Source B gates the count**: it is one of three square waves, a time base, a constant level or the projector's TE signal. **The count has 16 bits.** Time base B runs at 8, 16, 32 and 64 Hz. **Of several pending interrupts, the highest IRQ number is served first** |
| [panel](#panel-counting-the-projectors-refreshes) | **Source B 7 counts the falling edges of `IOC13`**, the projector's TE signal: all 99 counts came just after one |
| [tear](#tear-a-moving-bar) | **There is no tearing on the panel whose TE signal the frames are synchronised with**, screen or projector; the other shows tearing |
| [tone](#tone-a-sound) | The output takes 16000.1 samples per second, and everything is restored afterwards. **The tone is audible**, softly |
| [sprite](#sprite-a-small-image-into-a-larger-one) | **The rectangle, the transparent colour and the fill are all correct**, with each of 864 pixels compared. They take 10752 to 13568 cycles for 512 pixels |
| [invalidate](#invalidate-see-what-dma-wrote) | Without an invalidate command, 64 words of 64 are stale, 996 of 1024 and 3728 of 4096; **none are stale after any of the three commands** |
| [cache](#cache-how-it-works) | **There is no write-allocate. `0x20000000` and address 0 use separate lines. The cache is unified for code and data.** The result 16 0 16 16 means that a line fill replaces the [way after the last used one](soc/clocks-power.md#cache) |
| [replace](#replace-which-way-a-line-fill-replaces) | The results are 16 16 0 16, 16 0 16 16, 16 0 16 16 and 8 0, twice the same: **an invalid way is filled first; a write hit counts as a use of the way, the line fill of a read does not; instruction prefetches allocate lines** |
| [cost](#cost-of-an-access) | **A read hit takes 3 cycles, a read miss 20.6, an uncached read 19.4. A write takes 2, an uncached write 8. An access to the on-chip RAM or to a timer takes 8** |
| [single, tags, writeback, lock](#the-cache-more-of-it) | **A prefetched word does not count as a use of the way, only a hit does. An invalid tag holds the page of the program that invalidated it. Write back works, without write-allocate. A locked line stays until its range is invalidated** |
| [cost2, window, sram, flashcache](#the-cache-more-of-it) | **In the on-chip RAM a write takes 7 cycles and a fetch 6. In the flash, words 16 bytes apart take 610 cycles each, and a line fill 860.** A [second read](#readahead-the-flash-after-a-first-word) soon after the first takes 560 |
| [readahead](#readahead-the-flash-after-a-first-word) | **The CPU gets the first word before the line fill ends, and the flash controller reads ahead by itself.** Consecutive words upwards take 221 cycles each, words far apart 475, words 16 bytes apart 618 |
| [readahead2](#readahead2-how-far-and-how-far-apart) | **The flash controller reads 8 words at a time, starting at the one requested**, in 192 cycles each; a read of one of them waits for those before it |
| [counters, buffer](#the-cache-more-of-it) | **The counters count writes, but not uncached accesses. 11 consecutive writes take 2 cycles each, the next ones 5 each** |
| [sensor](#sensor-which-image-sensor-is-it) | The registers `0x09` to `0x0B` read `0x01`, `0x08` and `0x48`: the sensor is a JX-H63P |
| [projector](#projector-lamp-and-fan) | `IOC6` was at 1 for 0.2 s, then for 1 s: **the lamp lights, the fan runs, and the USB logo is projected** |
| [backlight](#backlight-the-screens-light) | `IOC5` was set to 0, then to 1 again, and the pin reads as it is set: **the backlight goes off and on again, the projection stays** |
| [alternate](#alternate-screen-and-projection-in-turn) | `IOC5` and `IOC6` change together; **the screen and the projection alternate, and the fan starts and stops each time** |

## How they are called

An example is a routine that takes its argument in `r6` and the address of its results, seven words,
in `r5`. How to load and start them is beside [their source](../../tools/ram/examples/README.md).

## clock: how fast is the CPU?

Timer F counts the CPU clock / 256 while timer G counts a clock of known frequency; the ratio gives
the CPU clock. [clock.s](../../tools/ram/examples/clock.s), [timers](soc/timers.md)

```asm
        ldr     r0, =0x2061             @ run, source B 6 (always on), source A 1 (clock / 256)
        str     r0, [r4, #CTRL]
        bic     r0, r0, #15
        orr     r0, r0, r6
        str     r0, [r4, #G + CTRL]
```

Then it waits for G to increment, reads F, waits for 1/128 s of G, and reads F again. Interrupts are
disabled meanwhile, for 8 ms. On the camera:

| Source A of G | Counts of G | CPU cycles | Frequency, if the CPU is at 144 MHz |
|---|---|---|---|
| 2 | 256 | 1125376 | 32757 Hz |
| 3 | 64 | 1125120 | 8191 Hz |
| 4 | 32 | 1125120 | 4096 Hz |

`R_SYSTEM_PLLEN` (`0xD000005C`) was `0x971D`: 144 MHz by [the
formula](soc/clocks-power.md#cpu-clock).

## timer: preload and count

[timer.s](../../tools/ram/examples/timer.s), [timers](soc/timers.md)

```asm
        mov     r0, #0x8000
        str     r0, [r4, #PRELOAD]
        ldr     r0, =0x1234
        str     r0, [r4, #UPCOUNT]
        ldr     r0, =0x2064             @ run, source B 6 (always on), source A 4 (4096 Hz)
        str     r0, [r4, #CTRL]
        ldr     r0, [r4, #UPCOUNT]
```

The count is then `0x8000`, not `0x1234`: **starting the timer loads the preload**. With the timer
stopped again, writing `0x12345678` to the count has no effect, and `0x87654321` written to the
preload reads back unchanged.

## loop: with the cache and without

The same loop of two instructions, at its address and through `0xA0000000`.
[loop.s](../../tools/ram/examples/loop.s), [cache](soc/clocks-power.md#cache)

```asm
count:  subs    r0, r0, #1
        bne     count
        bx      lr
```

1000 iterations take 4014 cycles with the cache, 4 per iteration, and 68948 without, 69 per
iteration: **17 times slower**.

## adc: buttons and battery

One conversion of input 0, between two of the stock firmware's own.
[adc.s](../../tools/ram/examples/adc.s), [adc](soc/adc.md), [keys](camera/keys.md)

```asm
        str     r0, [r4, #MADC_CTRL]    @ clear the flags
        orr     r0, r8, #STRCNV
        str     r0, [r4, #MADC_CTRL]    @ start
        mov     r2, #0x4000
poll:   ldr     r1, [r4, #MADC_CTRL]
        tst     r1, #ADCRIF
        bne     over
        subs    r2, r2, #1
        bne     poll
over:   str     r1, [r5, #12]
        ldr     r0, [r4, #MADC_DATA]
        lsl     r0, r0, #16
        lsr     r0, r0, #20             @ bits 15:4
```

With no button held the value is the battery's, 510 on average, above the stock firmware's highest
threshold, 495. The camera was then plugged into USB. Run repeatedly while the buttons were pressed,
it gave the values of [each button](camera/keys.md).

## dma: a copy, and the cache

256 bytes on channel 3, which the stock firmware was not using.
[dma.s](../../tools/ram/examples/dma.s), [dma](soc/dma.md)

```asm
        orr     r0, r7, #0x20000000     @ DMA wants the SDRAM's own address
        str     r0, [r4, #SRC_ADDR]
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TAR_ADDR]
        mov     r0, #WORDS
        str     r0, [r4, #TX_COUNT]
        ldr     r0, =0x22109            @ words, bursts of 8, interrupt, start: as the BootROM does
        str     r0, [r4]
```

What the cache does (`R_CACHE_CTRL` (+0x0) = 3, as the stock firmware sets it):

- **Source**: written through the cache just before, and DMA copied the new values, with no cache
  maintenance. [invalidate](#invalidate-see-what-dma-wrote) shows it with a copy that starts at
  once.
- **Destination**: read before the copy, so it was in the cache, and **a normal read after the copy
  gave stale data**, all 64 words. Read what DMA wrote through `0xA0000000`, or invalidate its
  cache lines first.

On channel 4 the same program sees no completion and nothing copied, which agrees with the
datasheet's four channels.

## rtc: the time of day

[rtc.s](../../tools/ram/examples/rtc.s), [real-time clock](soc/clocks-power.md#real-time-clock)

```asm
again:  ldr     r3, [r4]
        ldr     r2, [r4, #MIN]
        ldr     r1, [r4, #HOUR]
        ldr     r0, [r4]
        cmp     r0, r3
        beq     same
```

The seconds are read twice, to detect a change between two reads.

The clock runs because the stock firmware started it: until it is started it reads 0:00:00 every
time (*inferred*).

## rtcbits: what runs the real-time clock

Clears bit 15 of `R_RTC_CTRL` (+0x50), then bit 9, for 1.3 s each, and checks whether the seconds
advance; then writes the seconds 0.3 s and 0.7 s after a new one, and times the next change with
timer D. [rtcbits.s](../../tools/ram/examples/rtcbits.s), [real-time
clock](soc/clocks-power.md#real-time-clock)

```asm
        bicne   r0, r0, r9              @ the bit
        strne   r0, [r4, #CTRL]
```

The time is restored from the ticks since the first start, 0.1 to 0.6 s after a whole second, so the
error does not accumulate from one test to the next and stays under a second. The stock firmware
keeps a second copy of the time in RAM, updated by the interrupt of each second: a stopped clock
stops this copy too, and both are corrected.

## square: draw on the screen

Inverts 64 x 64 pixels in the middle of the framebuffer and sends the frame; a second call restores
them. [square.s](../../tools/ram/examples/square.s), [screen](camera/screen.md),
[display](soc/display.md)

```asm
        add     r1, r1, r0
        mov     r2, #64
column: mov     r3, #64
pixel:  ldrh    r0, [r1]
        mvn     r0, r0
        strh    r0, [r1], #2
        subs    r3, r3, #1
        bne     pixel
        add     r1, r1, #(240 - 64) * 2
        subs    r2, r2, #1
        bne     column
```

```asm
        ldr     r0, [r4]
        orr     r0, r0, #1
        str     r0, [r4]                @ send
```

The frame transfer is complete when bit 19 of `R_PPU_IRQ_STATUS` (+0x18C) is set: 2309120 cycles
after the start, 16.04 ms, twice the same. **Bit 0 of `R_TFT2_CTRL` (+0x2C0) does not show it**: it
was 0 again at the first read.

## sensor: which image sensor is it?

Reads the sensor's registers `0x09` to `0x0B`, byte by byte.
[sensor.s](../../tools/ram/examples/sensor.s), [I2C](soc/i2c.md),
[image sensor](camera/board.md#image-sensor)

```asm
        mov     r1, #MASTER_TX
        mov     r2, #SENSOR
        bl      start                   @ address to write, 0x80
        orreq   r12, r12, #1
        str     r6, [r4, #IDSR]         @ number of the register
        bl      go_on
        bl      ack
```

After a stop condition, a second start condition with address `0x81` reads the value. Nothing else
is sent.

The sensor must be woken up first ([how](camera/board.md#image-sensor)). The program uses the I2C
only while the stock firmware does not, and leaves it with the FIFO disabled, as the stock firmware
does after a read of its own. Do not run it during a live preview.

## projector: lamp and fan

Switches the projector on for 0.2 s, then for 1 s.
[projector.s](../../tools/ram/examples/projector.s), [projector](camera/screen.md#the-projector)

```asm
off:    bl      levels
        str     r1, [r5, #16]
        irq_off r2
        ldr     r0, [r4, #O_DATA]
        bic     r0, r0, #IOC6
        str     r0, [r4, #O_DATA]       @ off
        irq_back r2
```

**Do not look into the lens.** The program itself limits the time, so the lamp goes off even if the
computer stops. Timer D measures it; the stock firmware's ticks, then an iteration count, end it if
that timer stops. The program does nothing if the projector is on already. If the lamp stays on,
press Reset.

While on, the pin's input register reads 1, and 0 after the end.

To project another image, draw it first. The projection shows it upright (*seen*).

## backlight: the screen's light

Sets `IOC5` to 0 or to 1. [backlight.s](../../tools/ram/examples/backlight.s),
[pins](camera/board.md#pins)

```asm
        irq_off r2
        ldr     r7, [r4, #O_DATA]       @ again: interrupts were on
        cmp     r6, #1
        biceq   r7, r7, #IOC5
        orrne   r7, r7, #IOC5
        str     r7, [r4, #O_DATA]
        irq_back r2
```

The computer waits 2 s between the two, and sets the pin to 1 at the end. If the backlight stays
off, press a button. The program does nothing if the backlight is off already.

## alternate: screen and projection in turn

Sets `IOC5` and `IOC6` in one write, so that only the screen, only the projector or both are lit.
[alternate.s](../../tools/ram/examples/alternate.s), [projector](camera/screen.md#the-projector)

```asm
        irq_off r2
        ldr     r7, [r4, #O_DATA]       @ again: interrupts were on
        bic     r7, r7, #BOTH
        orr     r7, r7, r6, lsl #5
        str     r7, [r4, #O_DATA]
        irq_back r2
```

**Do not look into the lens.** The computer waits 2 s between two changes, five rounds, and restores
the initial state. If the projector stays on, hold the top left button, or switch the camera off.

## turn: rotate an image

Transforms an image of 32 x 16 pixels, each one different, in the seven modes of the rotation
engine. [turn.s](../../tools/ram/examples/turn.s), [display](soc/display.md#rotation-engine)

```asm
        orr     r0, r7, #0x20000000     @ the SDRAM's own address
        str     r0, [r4]
        str     r0, [r4, #SOURCE2]
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TARGET]
```

The image is written, and the result read, through `0xA0000000`, uncached.

## refresh: the panel's refresh rate

Times 24 refreshes of the panel, then starts a frame transfer while another is in progress.
[refresh.s](../../tools/ram/examples/refresh.s), [display](soc/display.md#timing)

```asm
ack:    irq_off r2                      @ the flag of line 0 and no other
        ldr     r0, [r4]
        and     r0, r0, #0x3f
        orr     r0, r0, #LINE0
        str     r0, [r4]
        irq_back r2
        bx      lr
```

The stock firmware's handlers clear the flags that the program polls, so it masks their two
interrupts meanwhile, in the interrupt controller. The flags are still set. At each edge it also
reads `IOC12` and `IOC13`: the first was at 1 at all 25, the second at none, though it rose 24
times.

## lines: the external interrupt lines

Enables external lines 1 and 2 for 0.25 s, and records which edge of `IOC12` or `IOC13` comes with
each flag. Then the same with the other edge selected. [lines.s](../../tools/ram/examples/lines.s),
[interrupts](soc/interrupts.md#external-lines)

```asm
        str     r0, [r4]                @ the edges first
        orr     r0, r0, #6
        str     r0, [r4]                @ then the lines
        orr     r0, r0, #FLAGS
        str     r0, [r4]                @ what this may have caused is not counted
```

Interrupts `0x15` and `0x16` stay masked, and `0x26` is masked meanwhile: the stock firmware's
handler for it would clear the flags of the other lines too.

## handler: an interrupt at each projector refresh

Installs an interrupt handler that is called at each rising edge of `IOC13` for 0.25 s, beside the
stock firmware. [handler.s](../../tools/ram/examples/handler.s),
[interrupts](soc/interrupts.md#external-lines)

```asm
        ldr     r0, =ROUTINE            @ 0xBCA10
        adr     r1, rise
        str     r1, [r0]
        ldr     r0, =HANDLER            @ 0xBCA70
        ldr     r1, =STOCK_HANDLER      @ 0x1B520
        str     r1, [r0]
```

The line and its interrupt are enabled after that, and disabled before the two pointers are set back
to 0. The handler may change `r0` to `r3` only. It disables the line after 100 calls, so that a
signal of much too high a frequency cannot take all the CPU time.

## pace: the panels' refresh rate

Measures the refresh rate of both panels, or changes it with the panel command `0xB1`.
[pace.s](../../tools/ram/examples/pace.s), [screen](camera/screen.md#the-panel)

The argument selects which:

| Argument | What it does |
|---|---|
| 0 | For 0.5 s, counts and times the rising edges of the two TE signals, `IOC12` (screen) and `IOC13` (projector). The rate is (edges - 1) / time from the first edge to the last |
| `0x10000` + h x `0x100` + v | Sends `0xB1` with these h and v. A larger h makes each line longer, a larger v adds lines to each refresh: both lower the rate. `0x10F02` restores the stock firmware's values |

To change the rate, it sends this sequence to the panels. Each byte is followed by 0 if it is a
command, or by `DATA` if it is a parameter of the command before it: that is the level of `IOB1`
while the byte is sent.

```asm
bytes:  .byte   0xfd, 0, 0x06, DATA, 0x08, DATA         @ open the private commands
        .byte   0xb1, 0                                 @ set the refresh rate:
h:      .byte   0x0f, DATA, 0x02, DATA, 0x04, DATA      @ h, v, clock divider
        .byte   0xfd, 0, 0xfa, DATA, 0xfc, DATA         @ close the private commands
        .byte   0x2c, 0                                 @ memory write: ready for the next frame
```

The program first writes h and v from the argument into the table. It then waits until no frame is
being sent, disables interrupts, sets `R_TFT2_CTRL` to 0 to take the pins from the display
controller, and [sends each byte through the pins](camera/screen.md#the-panel).

The rates measured for several h and v are in [the panel's table](camera/screen.md#the-panel). **Do
not use values below the stock firmware's**, h = `0x0F` and v = `0x02`: in one such test the screen
went dim for some minutes (*seen*; the cause is not known).

## timers: source B, width, time bases, which IRQ

Four tests of parts that the stock firmware does not use: timers F, G, H and time bases A, B.
[timers.s](../../tools/ram/examples/timers.s), [timers](soc/timers.md),
[interrupts](soc/interrupts.md)

- What each value of source B does, with source A 1, then 5: the counts against timer D.
- Whether a preload of `0xFFF0`, `0x1FFF0` or `0xFFFFFFF0` overflows after 16 counts.
- How often bit 15 of a time base is set, and whether writing 1 clears it.
- Which number `R_INT_IRQNUM` (+0x28) gives when three timers' interrupts are pending, then two,
  then one.

*Seen*: [the table of source B](soc/timers.md), a count of 16 bits, 7.999 to 63.993 Hz for time base
B, whose bit 15 is cleared at once by writing 1, and the [highest number first](soc/interrupts.md),
in the four orders tried. Time base A runs on the camera, so its rate is not measured.

```asm
        ldr     r0, [r10, #IRQMASK_LOW] @ the CPU's interrupts are off
        bic     r0, r0, r11
        str     r0, [r10, #IRQMASK_LOW]
```

For the last test, the three are unmasked in the controller only while the CPU's interrupts are
disabled; they are stopped, cleared and masked again before that ends. Run this part alone: if
reading the number had an unknown side effect, the camera could hang.

## panel: counting the projector's refreshes

Has timer F count the rising edges of source B 7 for 0.25 s, and polls `IOC12` and `IOC13` in the
same loop: which edge comes just before each count? [timers.s](../../tools/ram/examples/timers.s),
argument `0x500`, [timers](soc/timers.md)

```asm
        ldr     r3, =0xa075             @ clear the flag, run, source B 7, source A 5
        str     r3, [r4]
        ldr     r3, [r4, #UPCOUNT]
```

The phase between the two panels' refreshes drifts, so eight runs rule out an edge that is close by
coincidence. *Seen*: 99 counts, all just after a falling edge of `IOC13`, none just after another
edge.

## extrtc: the power unit's registers

Reads the documented registers behind the window `EXT_RTC`, each twice, and the words at
`0xC0150000`. [extrtc.s](../../tools/ram/examples/extrtc.s),
[power unit](soc/clocks-power.md#power-unit)

```asm
        ldr     r2, [r4, #ADDR]
        str     r5, [r4, #ADDR]
        moveq   r0, #2
        str     r0, [r4, #REQ]
        bl      done                    @ bit 0 of R_EXT_RTC_READY
        ldr     r0, [r4, #RD_DATA]
        and     r5, r0, #0xff
        str     r2, [r4, #ADDR]
```

The stock firmware uses the window as well, in several steps and with interrupts on (*read*). So the
program makes each access atomic, with interrupts disabled, and only while the semaphore of the
stock firmware's tasks is free and no access is in progress. Afterwards it writes the old number
back and has that register read again, so that a preempted task finds the window as it left it. This
requires that `R_EXT_RTC_ADDR` (+0x4) can be read, which the program checks and prints. Interrupts
are disabled for 6 ms at most, and only if the unit is that slow.

The program writes no register of the unit: only `R_EXT_RTC_ADDR`, and `R_EXT_RTC_REQ` (+0xC) = 2,
to read. To see what survives a power-off, compare two runs. Registers that are the same afterwards
may have been written again, by the stock firmware at each start or by the BootROM after a loss.

## alarmflags: the alarm's flag

Sets the alarm of the power unit 0.25 s ahead, then 2 s in the past, and polls bit 1 of
`R_EXTRTC_INT_STATUS` (`0x40`) for 0.4 s; when it is set, writes 1 to it, then 0.
[extrtc.s](../../tools/ram/examples/extrtc.s), [power unit](soc/clocks-power.md#power-unit)

```asm
        orr     r1, r0, #RINGS          @ a 1; the other bits as they are
        mov     r0, #INT_STATUS
        bl      put
```

IRQ `0x23` is masked meanwhile, and only bit 1 of `R_EXTRTC_INT_ENABLE` (`0x50`) is set: the stock
firmware sets bit 2 as well for the alarm that is to switch the camera on (*read*). The program does
nothing if an alarm is set already. The alarm, the enable bits and the mask are restored; if that
fails, the IRQ stays masked: run it again.

**Stay beside the camera**, and do not press its buttons: nothing read shows that a running camera
stays on after an alarm, and the stock firmware's code for the alarm does not take the semaphore.

## wake: an alarm left on

Sets the alarm of the power unit 90 s ahead, enables it and leaves it on, for a camera that is then
switched off. [extrtc.s](../../tools/ram/examples/extrtc.s), argument `0x6005A`,
[switching off](soc/clocks-power.md#switching-off-and-on-again)

```asm
        mov     r0, #INT_ENABLE
        mov     r1, #RINGS
        bl      put
```

Eject the camera's disk, and pull the cable: the stock firmware then switches off, and sets bit 2 of
`R_EXTRTC_INT_ENABLE` (`0x50`) as well (*run*). Nothing lit up at the alarm's time (*seen*), so
whether it started is [not known](open-questions.md#chip). `wakeoff` disables the alarm again; so
does a start of the stock firmware (*read*).

## pllen: bit 15 of R_SYSTEM_PLLEN

Clears bit 15 of the register (`0xD000005C`), reads it back twice, and restores the old value.
[extrtc.s](../../tools/ram/examples/extrtc.s), [CPU clock](soc/clocks-power.md#cpu-clock)

```asm
        str     r9, [r4, #PLLEN]
        ldr     r1, [r4, #PLLEN]
        powered r12                     @ until R_SYSTEM_POWER_STATE is not 0
        ldr     r2, [r4, #PLLEN]
        str     r6, [r4, #PLLEN]
```

It first does the same with the bit unchanged, which the stock firmware also does while it runs, so
that the code is in the cache the second time. Interrupts are disabled, and the program does nothing
if the register is not `0x971D`.

**Stay beside the camera**: if the bit controls the PLL that the CPU clock comes from, the camera
can hang before the old value is restored. The watchdog should then restart it, if it still has a
clock (*inferred*); if not, unplug USB and switch the camera off. Neither happened.

## tear: a moving bar

Moves a white bar up and down, and sends the frames at each TE signal of the screen or of the
projector, without synchronisation, or with a delay. [tear.s](../../tools/ram/examples/tear.s),
[display](soc/display.md#timing)

```asm
1:      bl      limit
        bne     late
        ldr     r0, [r4]
        tst     r0, #LINE0
        beq     1b
```

White squares at the bottom number the rounds. The two framebuffers are at `0x700000` and
`0x740000`. A frame takes 0.88 ms to draw, as only the bar changes. The stock firmware's frame is
sent again at the end.

## tone: a sound

Plays 440 Hz for 0.5 s, more softly than a button's sound at the lowest volume.
[tone.s](../../tools/ram/examples/tone.s), [audio](soc/audio.md#output)

```asm
        ldr     r0, =RATE
        str     r0, [r7, #PRELOAD]
        ldr     r0, =0x2060             @ run, no interrupt, always on, clock / 2
        str     r0, [r7]
        ldr     r0, [r4]
        orr     r0, r0, #0xf
        bic     r0, r0, #0x40
        str     r0, [r4]
```

The program does nothing while another sound plays. The DMA channel is allocated by the stock
firmware's driver, as its tasks share the channels. The CPU writes the samples through the cache,
with no cache maintenance.

## sprite: a small image into a larger one

Copies 32 x 16 pixels into an image of 48 x 18, all of them, then without the transparent colour,
then fills the same rectangle. [sprite.s](../../tools/ram/examples/sprite.s),
[dma](soc/dma.md#copy-a-sprite)

```asm
        mov     r0, #W                          @ both in pixels
        str     r0, [r4, #SPRITE_SIZE]
        mov     r0, #TW
        str     r0, [r4, #LINE_LEN]
        ldr     r0, =KEY
        str     r0, [r4, #TRANSPARENT]
```

## invalidate: see what DMA wrote

Reads a copy made by DMA through the cache, whose lines are stale, after each of the three commands
that invalidate them, and after none.
[invalidate.s](../../tools/ram/examples/invalidate.s), [cache](soc/clocks-power.md#cache)

```asm
range:  ldr     r0, words
        lsl     r0, r0, #2
        str     r0, [r10, #INVALID_RANGE_SIZE]
        orr     r0, r8, #GO
        orr     r0, r0, #1
        str     r0, [r10, #INVALID_RANGE_ADDR]
```

The copy also starts right after the last write of its source, and is correct.

## cache: how it works

Which line a line fill replaces, whether there is write-allocate, whether 0 and `0x20000000` are two
addresses to the cache, whether it is unified for code and data, and what its tags hold.
[cache.s](../../tools/ram/examples/cache.s), [cache](soc/clocks-power.md#cache)

```asm
        ldr     r1, [r0]                        @ A
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!                  @ D
        ldr     r1, [r4, r7]                    @ A
        ldr     r1, [r0, r12]!                  @ the fifth
```

A line is still in the cache if a normal read gives stale data after a write through `0xA0000000`.
The program uses 16 sets that its own code is not in, with interrupts disabled, and restores the
memory.

## replace: which way a line fill replaces

What `cache` leaves open, on the same sets: whether an invalid way is filled first, whether a write
hit and a line fill count as a use of the way, and whether the CPU's prefetches of the next two
instructions allocate lines. [replace.s](../../tools/ram/examples/replace.s),
[cache](soc/clocks-power.md#cache)

```asm
        orr     r1, r3, #GO
        orr     r1, r1, #1
        str     r1, [r10, #INVALID_RANGE_ADDR]  @ C
2:      ldr     r1, [r0, r12]!                  @ E
```

## cost of an access

64 times the same access, in a loop that runs from the cache: read and write hits, misses, and
uncached accesses; on-chip RAM; registers. [cost.s](../../tools/ram/examples/cost.s),
[cache](soc/clocks-power.md#cache)

```asm
1:      \access
        add     r3, r3, r8
        subs    r2, r2, #1
        bne     1b
```

## The cache: more of it

More arguments of the three programs above, and [modes.s](../../tools/ram/examples/modes.s). The
head of each program says what every value means.

| Name | Program, argument | Question | Result on the camera |
|---|---|---|---|
| `single` | [replace.s](../../tools/ram/examples/replace.s), 4 and 5 | Is the line fill of a fetch a use of the way? | 8 0 8 8: it is not one when one word is prefetched. 8 0 0 8: the hit of a second word is one |
| `tags` | [cache.s](../../tools/ram/examples/cache.s), 4 and 5 | What do the tags of invalid lines hold, read by code in two different pages? | The program's page, `0x7FE`, both times: in 1007 tags of 1007, and in 1008 of 1008. It is not the page of the code that reads |
| `counters` | cache.s, 6 | Do the two counters count writes, and uncached accesses? | They count writes, as a hit only if they hit. They do not count uncached accesses, nor accesses to registers |
| `cost2` | [cost.s](../../tools/ram/examples/cost.s), 11 to 14 | What do writes to the on-chip RAM and to registers cost, and a read at `0xD0000000`? | A write to the on-chip RAM takes 7 cycles, one to a timer's register 6, one to `R_CACHE_CFG` 2; the read takes 7 |
| `buffer` | cost.s, `0x100` + n and `0x200` + n | How many writes does the write buffer take? | 11 consecutive writes cost 2 cycles each, those after them about 5. Uncached writes cost 8 each |
| `window` | cost.s, 15 | What does a read of the flash through `0xB0000000` cost, 16 bytes further each time? | It takes 607 and 619 cycles; [other orders](#readahead-the-flash-after-a-first-word) take less |
| `sram` | cost.s, 16 | What does a fetch from the on-chip RAM cost? | It takes 6 cycles: 414 for 64 instructions and the return, against 78 from the cache |
| `writeback` | modes.s, 0 | Does write back work as described? | Yes; a write miss goes to the memory |
| `flashcache` | modes.s, 1 | Is the flash at `0x30000000` cached, and what does a line fill from it cost? | Yes; 867 cycles for each of 16 new lines, with the loop. The second read of a word took 560 cycles in all three runs, the first 466 or 468: it [waits for the line fill](#readahead-the-flash-after-a-first-word) |
| `lock` | modes.s, 2 | What does the lockdown command do, and what unlocks a line? | The line is filled and stays; the invalidate command on its range unlocks it |

`single` ran once, `window`, `sram`, `writeback`, `flashcache` and `lock` three times, the others
twice, each time with the same result to within some cycles. The meaning of the numbers is on the
page of the [cache](soc/clocks-power.md#cache). In `counters`, the 87 hits of the first loop for 88
accesses are a miss of the measuring code itself, so each number of hits after it is 1 too high.

## readahead: the flash after a first word

Why does a second read of the same word of the flash, just after the first, [take longer than
it](soc/clocks-power.md#cache)? Two causes are possible, or both: the CPU gets its word before the
line fill ends, and the flash controller reads further than requested.
[readahead.s](../../tools/ram/examples/readahead.s)

```asm
        ldr     r0, [r4, #UPCOUNT]
        ldr     r1, [r7]                @ a line that the cache does not have
        ldr     r1, [r4, #UPCOUNT]
1:      subs    r12, r12, #1            @ the wait, 4 cycles a turn
        bpl     1b
        ldr     r2, [r4, #UPCOUNT]
        ldr     r3, [r9]                @ the second read
        ldr     r3, [r4, #UPCOUNT]
```

- **Two reads**, with a wait from 4 to 1988 cycles between them, in steps of 32. Through the cache,
  the second is of the same word, of the last one of the line, or of the first one of the next line;
  through `0xB0000000`, of the next word, or of one `0x10000` further.
- **32 consecutive reads** through `0xB0000000`: the same word, words upwards, downwards, 16 bytes
  apart, `0x1C710` bytes apart.

Each point has a line that the cache does not have, after 5120 cycles without a read of the flash.
Timer F counts, at half the CPU's clock.

On the camera, two runs with the same result (*seen*), in cycles:

| Second read | First, second and the wait together | Costs, once the wait is long enough |
|---|---|---|
| The same word, or the last one of the line | 1044 to 1048 | 10, a hit, from about 590 on |
| The first word of the next line | 1234 to 1238 | 16 to 18, from 750 on |
| Uncached, the next word | 658 to 662 | 16, from 202 on |
| Uncached, `0x10000` further | | 466 to 502, whatever the wait |

32 consecutive reads: the same word 22.1 each, upwards 221.5, downwards and far apart 474.6, 16
bytes apart 618.5. **Both causes apply** (*inferred*); the consequences are on the page of the
[cache](soc/clocks-power.md#cache).

## readahead2: how far, and how far apart

How far does the flash controller read ahead by itself, and why do words 16 bytes apart cost more
than far ones? All through `0xB0000000`, each point after 5120 cycles without a read of the flash.
[readahead2.s](../../tools/ram/examples/readahead2.s) shares its checks and its timing with
`readahead` in [window.inc](../../tools/ram/examples/window.inc).

- **A.** One word, a wait of up to 5000 cycles, then one word, from 4 words before to 67 after it:
  what the second costs. Some 16 cycles: the controller had read it already. The first word is at
  `0x0`, `0x4`, `0x8`, `0xC` or `0xFC` of 256 bytes.
- **B.** One word, a wait, then 24 consecutive reads, with the time of each.
- **C.** 32 consecutive reads, 4 to 64 bytes apart in steps of 4, then 128, 256 and 1024, upwards
  and downwards. And `CTRL`, `CMD` and `PARA` of the controller, which hold the command it reads
  with.

On the camera, two runs with the same result (*seen*), in cycles:

- **A.** After 1606 cycles or more, words 0 to 7 cost 16 each, all others 466 to 470, for each of
  the five starts. After a wait of 10, words 1 to 7 cost 182, 374, 566, 758, 950, 1142 and 1334: 192
  more for each. The others cost 466 to 506 after any wait.
- **B.** In order: 192 for each word, 474 for every 8th; after a wait of 5000, 22 for the first
  seven. 16 bytes apart: alternately 768 and 480. 32 bytes apart, or downwards: 480 each.
- **C.** Upwards 221.5, 402.6, 537.6, 618.6, 714.6, 810.6 and 900.9 for 4 to 28 bytes; 474.6 from 32
  bytes on, and downwards at every distance. `CTRL` = `0x2001`, `CMD` = `0x3`, `PARA` = `0x4000`.

So the controller [reads 8 words at a time](soc/spi-flash.md#the-window), and does not skip those
between.

**Sources.** Stock firmware: its copy of the time in RAM, `0xCCB50`.
