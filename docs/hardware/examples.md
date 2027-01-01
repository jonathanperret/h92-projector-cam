# Examples

Small programs for the camera's chip, in ARM assembly. Each answers a question about the hardware,
or shows how to use a part of it, and was run on the camera. They run in RAM beside the stock
firmware, and end by themselves. They restore what they change, unless their section says otherwise.
None writes to the flash. Many read variables of the stock firmware, or call its routines, at
addresses defined at the head of the source: these work only beside it.

Each section shows the part of the program that matters; the whole is in
[tools/ram/examples](../../tools/ram/examples), with what all of them share in
[example.inc](../../tools/ram/examples/example.inc). Register names are the *Generalplus SDK*'s
([about them](README.md#the-generalplus-sdk)).

## Results

The conditions: the stock firmware running, its USB disk connected to a computer, a card inserted.

| Example | Result |
|---|---|
| [clock](#clock-how-fast-is-the-cpu) | **The CPU runs at 144 MHz**: with this value, the three slow clocks that it was compared with have 32757, 8191 and 4096 Hz, as expected |
| [timer](#timer-preload-and-count) | Starting the timer loads the preload; writing the count has no effect; the preload register holds 32 bits |
| [loop](#loop-with-the-cache-and-without) | **The loop takes 4014 cycles with the cache, 68948 without** |
| [adc](#adc-buttons-and-battery) | Forty readings with no button held gave 508 to 521; each button's value is in [buttons](camera/buttons.md) |
| [dma](#dma-a-copy-and-the-cache) | The copy is correct in memory, but **all 64 words read through the cache are stale**. Channel 4 does not run |
| [rtc](#rtc-the-time-of-day) | The time read was 01:11:41, then 01:11:46 after 5.0 s |
| [rtcbits](#rtcbits-what-runs-the-real-time-clock) | **Bit 15 alone enables the clock; a write does not reset the fraction of a second**: written 0.30 s after a new second, the next came 0.70 s later |
| [extrtc](#extrtc-the-power-units-registers) | **The trim values are where the BootROM copies them**: the registers `0x08`, `0x09`, `0x63` and `0x64` read `0x26`, 6, 0 and 1. An access takes 5 µs. After Reset and a restart every register was the same, and the counter had kept running |
| [alarmflags](#alarmflags-the-alarms-flag) | **Writing 0 clears the flag, writing 1 leaves it. An alarm time already past does not trigger. The alarm is not on time**: set 0.25 s ahead, it came after 0.03, 0.09 and 0.11 s, and once not within 0.4 s |
| [wake](#wake-an-alarm-left-on) | Nothing lit up at the time of the alarm, for the stock firmware switches off again at once. The alarm [does power the chip on](soc/clocks-power.md#switching-off-and-on-again) |
| [pllen](#pllen-bit-15-of-r_system_pllen) | **Bit 15 is a read/write bit**: the register read back `0x171D` at once, with no visible effect, then `0x971D` again after it was restored |
| [square](#square-draw-on-the-screen) | The square blinks in the middle of the screen, inverting the USB logo behind it; a frame transfer takes 16.0 ms |
| [turn](#turn-rotate-an-image) | All seven modes give the correct image, with each pixel compared. They take 1792 to 2048 cycles for 32 x 16 pixels |
| [scaler](#scaler-formats-interpolation-time) | **The scaler reads four orders of 4:2:2 and packed 4:2:0; with RGB565 it did not end**, and interpolates linearly. 160 x 240 to 240 x 320 pixels takes 0.61 ms. The rotation engine reads by columns, and takes any alignment to 4 bytes |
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
| [cache](#cache-how-it-works) | **There is no write-allocate. `0x20000000` and address 0 use separate lines. The cache is unified for code and data.** A line fill replaces the [way after the last used one](soc/clocks-power.md#cache) |
| [replace](#replace-which-way-a-line-fill-replaces) | **An invalid way is filled first; a write hit counts as a use of the way, the line fill of a read does not; instruction prefetches allocate lines.** Two runs gave the same |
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

An example is a routine, `example`. Its caller puts the argument in `r6` and the address of the
results in `r5`. The routine may change every register but `sp`, and returns with `bx lr`. How to
load and start one is beside [their source](../../tools/ram/examples/README.md).

**The argument** is one number of 24 bits. It selects which variant of the test to run, or gives the
test a value, such as a number of iterations; some arguments have fields for both. One program can
so hold several related tests, and a call runs one of them. A program without variants ignores its
argument, or accepts only 1. Each section lists the values; "no argument" means that it is ignored.

**The results** are seven words, all 0 before the call. The first is the status:

| Status | Meaning |
|---|---|
| 1 | Done: the other words hold the results |
| 0, or `0x10` and above | Nothing was changed: the argument is not known, a timer or a DMA channel is in use, or the hardware is not in the state that the program expects |
| 2 to 6 | Something went wrong on the way, in most cases a time limit reached |

The head of each source gives the exact meaning of each status and of the other six words.

In the code below:

- `irq_off r2` saves the CPSR in `r2` and disables interrupts; `irq_back r2` restores it.
- `UNCACHED` is `0xA0000000`: added to an address of the SDRAM, it gives the same memory without the
  [cache](soc/clocks-power.md#cache).
- Many programs take the time from timer D, which the stock firmware leaves running at the CPU clock
  / 256; they only read it. Its unit is 256 cycles, 1.78 µs at 144 MHz.
- A *tick* is 10 ms: the stock firmware counts them in RAM. Several programs use this count as a
  second time limit, and a number of iterations as a third.

## clock: how fast is the CPU?

Measures the CPU clock: timer F counts CPU clock / 256 while timer G counts a slow clock of known
frequency. [clock.s](../../tools/ram/examples/clock.s), [timers](soc/timers.md)

The argument is source A of timer G, 2, 3 or 4: a clock of 32768, 8192 or 4096 Hz. In the code, `r4`
is the address of timer F's control register, and `r6` the argument:

```asm
        ldr     r0, =0x2061             @ run, source B 6 (always on), source A 1 (clock / 256)
        str     r0, [r4, #CTRL]         @ start timer F
        bic     r0, r0, #15
        orr     r0, r0, r6              @ the same, but source A from the argument
        str     r0, [r4, #G + CTRL]     @ start timer G
```

The program then waits for G to increment, reads F, waits for 1/128 s of G, and reads F again. The
results are the counts of both timers in that time, and `R_SYSTEM_PLLEN`. From them:

    CPU clock = 256 x counts of F x frequency of G / counts of G

Timers F and G must be stopped before. Interrupts are disabled for 8 ms. *Seen*:

| Source A of G | Counts of G | CPU cycles (256 x counts of F) | Frequency of G, if the CPU is at 144 MHz |
|---|---|---|---|
| 2 | 256 | 1125376 | 32757 Hz |
| 3 | 64 | 1125120 | 8191 Hz |
| 4 | 32 | 1125120 | 4096 Hz |

`R_SYSTEM_PLLEN` (`0xD000005C`) was `0x971D`: 144 MHz by [the
formula](soc/clocks-power.md#cpu-clock), which the three clocks confirm.

## timer: preload and count

What does a timer do with its preload and its count when it starts, and can the count be written? No
argument. [timer.s](../../tools/ram/examples/timer.s), [timers](soc/timers.md)

The program writes different values to the two registers of timer F, which must be stopped, starts
it, and reads the count at once. `r4` is the address of the timer's control register:

```asm
        mov     r0, #0x8000
        str     r0, [r4, #PRELOAD]
        ldr     r0, =0x1234
        str     r0, [r4, #UPCOUNT]      @ another value in the count
        ldr     r0, =0x2064             @ run, source B 6 (always on), source A 4 (4096 Hz)
        str     r0, [r4, #CTRL]         @ start
        ldr     r0, [r4, #UPCOUNT]      @ 0x8000 or 0x1234?
```

The count is then `0x8000`, not `0x1234`: **starting the timer loads the preload**. With the timer
stopped again, writing `0x12345678` to the count has no effect, and `0x87654321` written to the
preload reads back unchanged.

## loop: with the cache and without

How much does the cache speed up code? Times the same loop of two instructions, run at its own
address, then through `0xA0000000`, the same memory without the cache.
[loop.s](../../tools/ram/examples/loop.s), [cache](soc/clocks-power.md#cache)

The argument is the number of iterations, 1 to 2000, in `r0` here:

```asm
count:  subs    r0, r0, #1
        bne     count
        bx      lr
```

The results are the CPU cycles of both runs, taken from timer F, which must be stopped before. 1000
iterations take 4014 cycles with the cache, 4 per iteration, and 68948 without, 69 per iteration:
**17 times slower**.

## adc: buttons and battery

Reads ADC input 0 once: the voltage of the battery, or of the button that is held. No argument.
[adc.s](../../tools/ram/examples/adc.s), [adc](soc/adc.md), [buttons](camera/buttons.md)

The stock firmware uses the converter too, so the program waits until none of its conversions is in
progress, then keeps interrupts disabled until its own is over. `r4` is the address of
`R_ADC_SETUP`; `r8` is what `R_ADC_MADC_CTRL` (+0x4) held, with channel 0 selected and the
converter's interrupt disabled:

```asm
        str     r0, [r4, #MADC_CTRL]    @ clear the flags
        orr     r0, r8, #STRCNV
        str     r0, [r4, #MADC_CTRL]    @ start
        mov     r2, #0x4000             @ reads of the register, at most
poll:   ldr     r1, [r4, #MADC_CTRL]
        tst     r1, #ADCRIF             @ conversion complete?
        bne     over
        subs    r2, r2, #1
        bne     poll
over:   str     r1, [r5, #12]
        ldr     r0, [r4, #MADC_DATA]    @ the result
        lsl     r0, r0, #16
        lsr     r0, r0, #20             @ bits 15:4
```

The value is from 0 to 4095. With no button held it is the battery's, 510 on average, above the
stock firmware's highest threshold, 495; the camera was then plugged into USB. With a button held,
it is that of [the button](camera/buttons.md).

## dma: a copy, and the cache

Copies 64 words with DMA, and checks what the cache does to such a copy: does DMA read what the CPU
has just written, and does the CPU read what DMA has written?
[dma.s](../../tools/ram/examples/dma.s), [dma](soc/dma.md)

The argument is the channel, 0 to 7. The stock firmware must not be using it: 3 was free. In the
code, `r4` is the address of the channel's control register, `r7` the source and `r8` the
destination, both at their addresses from 0:

```asm
        orr     r0, r7, #0x20000000     @ DMA wants the SDRAM's own address
        str     r0, [r4, #SRC_ADDR]
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TAR_ADDR]
        mov     r0, #WORDS              @ 64
        str     r0, [r4, #TX_COUNT]
        ldr     r0, =0x22109            @ words, bursts of 8, interrupt, start: as the BootROM does
        str     r0, [r4]                @ the control register: the copy starts
```

The program then polls `R_DMA_INT` (+0x1FC) until the channel's flag is set, and counts the right
words in the destination, read without the cache and with it. Interrupts are disabled meanwhile.
What it shows, with `R_CACHE_CTRL` (+0x0) = 3, as the stock firmware sets it:

- **Source**: written through the cache just before, and DMA copied the new values, with no cache
  maintenance. [invalidate](#invalidate-see-what-dma-wrote) shows it with a copy that starts at
  once.
- **Destination**: read before the copy, so it was in the cache, and **a normal read after the copy
  gave stale data**, all 64 words. Read what DMA wrote through `0xA0000000`, or invalidate its
  cache lines first.

On channel 4 the same program sees no completion and nothing copied, which agrees with the
datasheet's four channels.

## rtc: the time of day

Reads the time of day. No argument. [rtc.s](../../tools/ram/examples/rtc.s), [real-time
clock](soc/clocks-power.md#real-time-clock)

Hours, minutes and seconds are three registers, so a new second between two reads could give a wrong
time, such as 11:00:59 for 10:59:59. The program reads the seconds before and after the others, and
starts again if they differ. `r4` is the address of `R_RTC_SEC`:

```asm
again:  ldr     r3, [r4]                @ seconds
        ldr     r2, [r4, #MIN]          @ minutes
        ldr     r1, [r4, #HOUR]         @ hours
        ldr     r0, [r4]                @ seconds again
        cmp     r0, r3
        beq     same                    @ no new second between the two reads
        subs    r7, r7, #1              @ 100 attempts at most
        bne     again
```

The results are the hours, the minutes, the seconds, `R_RTC_CTRL` and `R_RTC_BUSY`. The clock runs
because the stock firmware started it: until it is started it reads 0:00:00 every time (*inferred*).

## rtcbits: what runs the real-time clock

Which bit of `R_RTC_CTRL` (+0x50) makes the real-time clock run, and does writing the seconds start
a new second? [rtcbits.s](../../tools/ram/examples/rtcbits.s), [real-time
clock](soc/clocks-power.md#real-time-clock)

A test takes several calls, as each waits about half a second at most. The argument selects the
step:

| Argument | What it does |
|---|---|
| `0x10000` | Waits for the time to change, and gives the time before and after, and the moment. Status 2: no change in 0.5 s, call it again |
| `0x20000` + b | Starts a test: waits for a new second, then clears the bits b of `R_RTC_CTRL`: `0x8000` for bit 15, `0x200` for bit 9, 0 for none |
| `0x30000` + n | After a start: n x 10 ms after that new second, n from 10 to 90, writes the seconds, 10 more than they are |
| `0x40000` | Ends the test: restores `R_RTC_CTRL`, then the time |

**Always end with `0x40000`**: until then the clock is stopped or wrong. The code of `0x20000` + b,
with `r4` the address of `R_RTC_SEC` and b in `r9`:

```asm
1:      ldr     r0, [r4, #CTRL]
        str     r0, [r10, #OLD_CTRL]    @ for argument 0x40000
        mov     r1, #1
        str     r1, [r10, #ACTIVE]      @ a test is in progress
        cmp     r9, #0
        bicne   r0, r0, r9              @ the bit given in the argument
        strne   r0, [r4, #CTRL]
```

*Seen*, with calls of `0x10000` after it to see whether the seconds advance:

- With bit 15 at 0 they stop; with bit 9 at 0 they go on. So bit 15 alone enables the clock.
- With the seconds written 0.30 s after a new second, the next one came 0.70 s later: **a write does
  not restart the current second**.

The last step calculates the time from the ticks since the first start, and writes it 0.1 to 0.6 s
after a whole second, so the error does not accumulate from one test to the next and stays under a
second. The stock firmware keeps a second copy of the time in RAM, updated by the interrupt of each
second: a stopped clock stops this copy too, and both are corrected.

## square: draw on the screen

Draws on the screen: inverts 64 x 64 pixels in the middle of the framebuffer, then sends the frame.
No argument: a second call inverts them again, which restores them.
[square.s](../../tools/ram/examples/square.s), [screen](camera/screen.md), [display](soc/display.md)

The pixel (x, y) of the screen is the halfword x * 240 + 239 - y of the
[framebuffer](camera/screen.md#framebuffer), so consecutive halfwords go up a column of the screen,
and the next column is 240 halfwords further. `r1` is the address of the framebuffer, from
`R_TV_FBI_ADDR` (+0x1E0):

```asm
        ldr     r0, =(128 * 240 + 239 - 151) * 2        @ offset of the pixel (128, 151)
        add     r1, r1, r0
        mov     r2, #64                                 @ 64 columns of the screen, each
column: mov     r3, #64                                 @ 64 pixels in a row in memory
pixel:  ldrh    r0, [r1]
        mvn     r0, r0                                  @ invert the colour
        strh    r0, [r1], #2
        subs    r3, r3, #1
        bne     pixel
        add     r1, r1, #(240 - 64) * 2                 @ the same place in the next column
        subs    r2, r2, #1
        bne     column
```

To send the frame, with `r4` the address of `R_TFT2_CTRL` (+0x2C0), `r10` that of
`R_PPU_IRQ_STATUS` (+0x18C) and `r7` that of timer F, which times the transfer and must be stopped
before:

```asm
        irq_off r11
        mov     r0, #SENT
        str     r0, [r10]               @ clear the end-of-frame flag
        mov     r0, #0
        str     r0, [r7, #PRELOAD]
        ldr     r0, =0x2061             @ run, source B 6 (always on), source A 1 (clock / 256)
        str     r0, [r7, #CTRL]         @ timer F starts at 0
        ldr     r0, [r4]
        orr     r0, r0, #1
        str     r0, [r4]                @ send
```

Interrupts are disabled during the transfer, as the stock firmware's handler would clear the flag.
The transfer is complete when bit 19 of `R_PPU_IRQ_STATUS`, `SENT` here, is 1 again: 2309120 cycles
after the start, 16.04 ms, twice the same. **Bit 0 of `R_TFT2_CTRL` does not show it**: it was 0
again at the first read.

## sensor: which image sensor is it?

Reads the registers `0x09` to `0x0B` of the image sensor over I2C; two of them hold its
identification number. [sensor.s](../../tools/ram/examples/sensor.s), [I2C](soc/i2c.md), [image
sensor](camera/board.md#image-sensor)

The sensor does not answer until it [has been woken up](camera/board.md#image-sensor) once. The
argument says what to enable for this during the reads; all is restored after them:

| Argument | Enables |
|---|---|
| 0 | Nothing: enough if the sensor was woken up before |
| Bit 0 = 1 | Its clock |
| Bit 1 = 1 | The image processor's input |
| Bit 2 = 1 | The MIPI input, which is not needed |

So 3 is enough after power-on. The code reads one register, whose number is in `r6`, with `r4` the
address of `R_I2C_ICCR`. `start`, `go_on` and `stop` each wait for the end of their step; `start`
and `ack` return with Z set if the sensor has acknowledged the byte, which `r12` records:

```asm
        mov     r0, #CLOCK >> 8         @ high part of the clock divider
        mov     r1, #MASTER_TX
        mov     r2, #SENSOR
        bl      start                   @ START, address 0x80: write
        orreq   r12, r12, #1            @ acknowledged
        str     r6, [r4, #IDSR]         @ number of the sensor's register
        bl      go_on                   @ send it
        bl      ack
        orreq   r12, r12, #2
        mov     r1, #MASTER_TX
        bl      stop                    @ STOP
        mov     r0, #ACKEN
        orr     r0, r0, #CLOCK >> 8
        mov     r1, #MASTER_RX
        mov     r2, #SENSOR | 1
        bl      start                   @ START, address 0x81: read
        orreq   r12, r12, #4
        bl      go_on                   @ without ACKEN: the only byte is the last one
        ldr     r3, [r4, #IDSR]         @ the value of the register
```

The results are the three values and which bytes were acknowledged. They were `0x01`, `0x08` and
`0x48`: the sensor is a JX-H63P.

Nothing is written to the sensor but the number of the register. The program uses the I2C only while
the stock firmware does not, and leaves it with the FIFO disabled, as the stock firmware does after
a read of its own. Do not run it during a live preview.

## projector: lamp and fan

Switches the projector on for a limited time, by setting `IOC6` to 1. The argument is 1 for 0.2 s, 2
for 1 s. [projector.s](../../tools/ram/examples/projector.s),
[projector](camera/screen.md#the-projector)

**Do not look into the lens.** If the lamp stays on, press Reset.

The program itself ends the time, before it returns, so the lamp goes off even if the computer that
started it stops. Three limits end the wait, in case one of them fails: the time from timer D, `r9`,
reaches `r10`; the count of ticks reaches `r11`, at most 0.02 s later; or the iterations in `r6` are
used up. `r4` is the address of `R_IOC_I_DATA`:

```asm
wait:   bl      turn                    @ wait 4000 cycles
        bl      count                   @ r9 = time since the lamp was lit
        mov     r3, #1
        cmp     r9, r10                 @ 1: the time is over
        bhs     off
        mov     r3, #2
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11             @ 2: the tick that ends it is reached
        bpl     off
        mov     r3, #3
        subs    r6, r6, #1              @ 3: no iterations left
        bne     wait
off:    bl      levels                  @ r1 = levels of the pins
        str     r1, [r5, #16]
        irq_off r2
        ldr     r0, [r4, #O_DATA]
        bic     r0, r0, #IOC6
        str     r0, [r4, #O_DATA]       @ off
```

The status is the limit that ended the wait: 1 the time, 2 the ticks, 3 the iterations. The program
does nothing if the projector is on already.

*Seen*: the lamp lights, the fan runs, and the projection shows the same image as the screen. The
pin's input register reads 1 while it is on, and 0 after the end. To project another image,
[send it as a frame](#square-draw-on-the-screen) first. The projection shows it upright (*seen*).

## backlight: the screen's light

Switches the screen's backlight off or on, by setting `IOC5`. The argument is 1 for off, 2 for on.
[backlight.s](../../tools/ram/examples/backlight.s), [pins](camera/board.md#pins)

`r4` is the address of `R_IOC_I_DATA`. Interrupts are disabled so that no handler changes another
pin of the port between the read and the write:

```asm
        irq_off r2
        ldr     r7, [r4, #O_DATA]       @ read again: interrupts are off now
        cmp     r6, #1                  @ the argument
        biceq   r7, r7, #IOC5           @ 1: off
        orrne   r7, r7, #IOC5           @ 2: on
        str     r7, [r4, #O_DATA]
        irq_back r2
```

The pin keeps its level when the program returns: after 1, call it with 2. If the backlight stays
off, press a button. *Seen*: the screen goes dark at once and the projection stays; with 2 the
screen shows its last frame again.

## alternate: screen and projection in turn

Sets the backlight, `IOC5`, and the projector, `IOC6`, in one write, so that the two can alternate.
[alternate.s](../../tools/ram/examples/alternate.s), [projector](camera/screen.md#the-projector)

The argument is 1 for the screen alone, 2 for the projector alone, 3 for both. Its two bits are the
levels of the two pins; `r4` is the address of `R_IOC_I_DATA`:

```asm
        irq_off r2
        ldr     r7, [r4, #O_DATA]       @ read again: interrupts are off now
        bic     r7, r7, #BOTH
        orr     r7, r7, r6, lsl #5      @ the argument's bits 1:0 to IOC6 and IOC5
        str     r7, [r4, #O_DATA]
        irq_back r2
```

**Do not look into the lens. Nothing limits the time here**: after 2 or 3 the lamp stays on until a
call with 1. If the projector stays on, hold the top left button, or switch the camera off.

*Seen*, with a change every 2 s: the two pins change together, the screen and the projection
alternate, and the fan starts and stops with the lamp each time.

## turn: rotate an image

Rotates or mirrors a small image with the rotation engine, to check what each of its modes does.
[turn.s](../../tools/ram/examples/turn.s), [display](soc/display.md#rotation-engine)

The argument is the value of the engine's control register, +0x10: `0x12800` + mode, 0 to 6. The
image has 32 x 16 pixels, each one different: pixel n is `0x100` + n. In the code, `r4` is the
address of the engine, `0xC0240000`, `r7` that of the image, `0x700000`, and `r8` that of the
result, `0x704000`; this memory must be free:

```asm
        orr     r0, r7, #0x20000000     @ the SDRAM's own address
        str     r0, [r4]                @ source
        str     r0, [r4, #SOURCE2]      @ the same, as the stock firmware does
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TARGET]       @ destination
        mov     r0, #W
        str     r0, [r4, #WIDTH]
        mov     r0, #H
        str     r0, [r4, #HEIGHT]
        mov     r0, r6
        str     r0, [r4, #MODE]         @ 0x12800 + mode
        ldr     r0, [r4, #MODE]         @ as it reads back, for the results
        str     r0, [r5, #20]
        ldr     r10, =R_TIMERD_UPCOUNT
        ldr     r9, [r10]               @ the time at the start
        mov     r0, #1
        str     r0, [r4, #START]        @ start
```

The program then polls bit 0 of +0x18. The results give the address of the image and of its rotated
copy, and the time in units of 256 cycles; the caller compares the pixels. The CPU writes the image
and reads the result through `0xA0000000`, so no [cache](soc/clocks-power.md#cache) line is stale.
Interrupts are disabled meanwhile, for less than 1 ms.

[The table of the modes](soc/display.md#rotation-engine) has the result: all seven were as described
there, each pixel compared.

## scaler: formats, interpolation, time

Rotates and scales images of known pixels in RAM, with the rotation engine and `SCALER0`.
[scaler.rs](../../sdk/test-apps/src/bin/scaler.rs), an app of the H92 SDK;
[scaler](soc/scaler.md), [display](soc/display.md#rotation-engine)

The scaler's input is 160 x 240 pixels, three bands of 80 lines. In 16-bit words, the first is
`0xF800`, the second `0x07E0`, and in the third `0x1234` and `0xA55A` take turns. The output is
240 x 320 pixels in RGB565, with the ratios `0xAAAA` and `0xC000`. The registers are set as in the
stock firmware's driver; only the input format changes. On the camera, the pixels 120 of the lines 50
and 160, then 120 and 121 of line 270, were:

| Input format, in +0x0 | Time | Pixels |
|---|---|---|
| `0x40` | 611 µs | `4FE3 8815 0280 0DA6` |
| `0x10040` | 610 µs | `4FE3 8815 0220 3D20` |
| `0x20040` | 610 µs | `A019 3FE1 03AE 0471` |
| `0x30040` | 612 µs | `A019 3FE1 61E0 7AC0` |
| `0x60040` | 772 µs | `A000 3FFF 3FFF 041E` |
| `0x0` | Never ends | None written |

The first two bands give the place of the luma: a byte `0xF8` as luma and `0x00` as chroma, or the
other way round. The third gives the order of Cb and Cr, and the interpolation. The emulator, with
the orders and factors of [the scaler's page](soc/scaler.md#pixel-formats), gives the same pixels.

For the rotation engine, the program moves source and destination, compares all pixels, then changes
the first pixel of all lines, or of all columns, 0.5 ms after a start: the pixels that come out
unchanged had been read by then. On the camera these were 160 of 160 lines, and 96 of 240 columns.

The last part, the position of the image in the output's line, has not run on the camera.

## refresh: the panel's refresh rate

Measures the panel's refresh rate, or checks what a frame transfer does when it is started while
another is in progress. [refresh.s](../../tools/ram/examples/refresh.s),
[display](soc/display.md#timing)

| Argument | What it does |
|---|---|
| 1 | Times 25 rising edges of the screen's TE signal, by the flag of external line 0: 24 periods. The rate is 24 / time from the first edge to the last |
| 2 | Starts a transfer, starts another 5 ms later, and records for 60 ms each time that the end-of-frame flag is set; then sends one more frame as usual |

For 1, the program polls `R_INT_KECON`, whose bits 8:6 are the flags of the three external lines,
and clears that of line 0 after each edge. A 1 written to a flag clears it, so the register cannot
simply be written back as it was read:

```asm
ack:    irq_off r2                      @ the flag of line 0 and no other
        ldr     r0, [r4]
        and     r0, r0, #0x3f           @ 0 in the three flags leaves them
        orr     r0, r0, #LINE0          @ 1 in this one clears it
        str     r0, [r4]
        irq_back r2
        bx      lr
```

The stock firmware's handlers would clear the flags that the program polls, so it masks their
interrupts in the interrupt controller: `0x26`, external line 0, and for 2 also `0x3B`, end of
frame. The flags are set all the same. The stock firmware shows no new frame meanwhile.

*Seen*:

- The rate was 49.76 Hz in one run and 48.84 Hz in another: it [is not
  fixed](soc/display.md#timing).
- `IOC12` was at 1 just after all 25 edges, `IOC13` after none, though it rose 24 times. So line 0
  follows `IOC12`.
- **The second start is ignored**: the end-of-frame flag was set once, 16.03 ms after the first.

## lines: the external interrupt lines

Which pin feeds external interrupt lines 1 and 2, and which edge do their edge bits select?
[lines.s](../../tools/ram/examples/lines.s), [interrupts](soc/interrupts.md#external-lines)

The program enables both lines for 0.25 s, polls their flags, and records which edge of `IOC12` or
`IOC13`, the TE signals of the screen and of the projector, comes with each flag. The argument is 1
to set the edge bits of the two lines to 1, 2 to set them to 0. `r4` is the address of
`R_INT_KECON`: bits 2:0 enable the lines, bits 5:3 select the edge, bits 8:6 are the flags:

```asm
        ldr     r0, [sp, #OLD]          @ bits 5:0 of R_INT_KECON as found
        bic     r0, r0, #0x30           @ lines 1 and 2: falling edge
        cmp     r6, #1
        orreq   r0, r0, #0x30           @ argument 1: rising edge
        str     r0, [r4]                @ the edges first
        orr     r0, r0, #6
        str     r0, [r4]                @ then the lines
        orr     r0, r0, #FLAGS
        str     r0, [r4]                @ clear the flags that this may have set
```

The results count, for each line, its flags and those that came with each of the four edges. *Seen*:

| Argument | Flags of line 1 | Flags of line 2 |
|---|---|---|
| 1 | 13, each with one of the 13 rising edges of `IOC13` | None |
| 2 | 12, each with one of the 12 falling edges of `IOC13` | None |

So **line 1 follows `IOC13`**, and an edge bit of 1 selects the rising edge.

Interrupts `0x15` and `0x16`, those of the two lines, stay masked, and `0x26` is masked meanwhile:
the stock firmware's handler for it would clear the flags of the other lines too.

## handler: an interrupt at each projector refresh

Installs an interrupt handler of its own beside the stock firmware: for 0.25 s, a routine is called
at each rising edge of `IOC13`, the projector's TE signal. The argument is 1.
[handler.s](../../tools/ram/examples/handler.s), [interrupts](soc/interrupts.md#external-lines)

The stock firmware has one handler for the three external lines, at `0x1B520`. It clears their flags
and calls a callback for each line, whose address it reads from RAM. Line 1 has neither a callback
nor an entry in the table of handlers, so the program writes both, then enables the line and its
interrupt. `rise` is the callback, `r4` the address of `R_INT_KECON`; interrupts are disabled:

```asm
        ldr     r0, =ROUTINE            @ 0xBCA10: line 1's callback
        adr     r1, rise
        str     r1, [r0]
        ldr     r0, =HANDLER            @ 0xBCA70: IRQ 0x16's handler
        ldr     r1, =STOCK_HANDLER      @ 0x1B520
        str     r1, [r0]
        ldr     r0, [r4]
        and     r0, r0, #0x3f           @ 0 for a flag leaves it
        orr     r0, r0, #LINE1          @ enable line 1, rising edge
        str     r0, [r4]
        orr     r0, r0, #FLAG1          @ an old edge does not count
        str     r0, [r4]
        ldr     r0, [r4, #IRQMASK_LOW]
        bic     r0, r0, #LINE1_IRQ      @ unmask IRQ 0x16
        str     r0, [r4, #IRQMASK_LOW]
```

Both places must hold 0 before. At the end the program disables the interrupt and the line first,
then sets the two places back to 0.

**The callback may change `r0` to `r3` only**, and runs in IRQ mode. It counts its calls, and
disables the line after 100, so that a signal of much too high a frequency cannot take all the CPU
time.

The results count the calls, the calls with `IOC13` at 1, and the rising edges that the program saw
by polling. *Seen*: 13 calls for 13 edges, then 12 for 12, each time with the pin at 1.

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

Four tests of the timers and of the interrupt controller, on parts that the stock firmware does not
use: timers F, G and H, and the time bases A and B.
[timers.s](../../tools/ram/examples/timers.s), [timers](soc/timers.md),
[interrupts](soc/interrupts.md)

| Argument | Question | What it does |
|---|---|---|
| `0x100` + a x `0x10` + b | What does source B do? | Runs timer F for 62.5 ms with source A = a, 1 or 5, and source B = b, 0 to 15. Gives its counts, and how often and how long it paused |
| `0x200`, `0x201`, `0x202` | How many bits does the count have? | Runs timer F at 4096 Hz from a preload of `0xFFF0`, `0x1FFF0` or `0xFFFFFFF0`. Gives the first and the highest count, and that after the overflow |
| `0x300` + b x `0x10` + s | What rate has a time base? | Runs time base A (b = 0) or B (b = 1) with setting s, 0 to 3, for 0.26 s. Counts how often its flag, bit 15, is set, and clears it each time by writing 1 |
| `0x400` to `0x403` | Which of several pending interrupts is served first? | Makes the interrupts of timers F, G and H pending, and reads `R_INT_IRQNUM` (+0x28); then removes one after the other, and reads it after each. Bit 0 of the argument reverses the order in which they are raised, bit 1 that in which they are removed |

`0x500` is [panel](#panel-counting-the-projectors-refreshes).

*Seen*:

- Source B gates the count: [its table](soc/timers.md).
- The count has 16 bits: it overflowed after 16 counts with each of the three preloads.
- Time base B runs at 7.999, 15.998, 31.996 and 63.993 Hz, and writing 1 clears its flag at once.
  Time base A runs on the camera already, so its rate is not measured.
- [The highest number is served first](soc/interrupts.md), in the four orders tried.

The start of the last test, with `r10` the address of the interrupt controller. The CPU's interrupts
are disabled, so the three are unmasked in the controller but never reach the CPU:

```asm
3:      ldr     r12, [r7, #UPCOUNT]     @ from here to irq_back no interrupt reaches the CPU
        ldr     r0, [r10, #IRQNUM]      @ the number before the test
        str     r0, [r5, #4]
        ldr     r11, =TIMER_IRQS        @ the bits of IRQs 0x1C, 0x18 and 0x17
        ldr     r0, [r10, #IRQMASK_LOW]
        bic     r0, r0, r11             @ unmask the three
        str     r0, [r10, #IRQMASK_LOW]
```

They are stopped, cleared and masked again before the CPU's interrupts are enabled. The test
completed in all four orders, and the camera ran on normally (*seen*).

## panel: counting the projector's refreshes

Which signal does source B 7 of the timers carry? It turned out to be the projector's TE signal, so
a timer can count that panel's refreshes. [timers.s](../../tools/ram/examples/timers.s), argument
`0x500`, [timers](soc/timers.md)

Timer F runs for 0.25 s with source B 7 and source A 5, which counts the rising edges of source B:
its control register (+0x0) is `0xA075`, of which bit 15 clears the overflow flag. Meanwhile the
program polls the count and the two TE signals, `IOC12` (screen) and `IOC13` (projector). `r7` is
the address of timer D, `r4` that of timer F, `r10` that of `R_IOC_I_DATA`:

```asm
refresh_look:
        irq_off r2                      @ the count before the pins: they then show its edge
        ldr     r0, [r7, #UPCOUNT]      @ the time, from timer D
        ldr     r3, [r4, #UPCOUNT]      @ the count of timer F
        ldr     lr, [r10]               @ the pins
        irq_back r2
```

For each of the four edges, rising or falling, of the two pins, the results tell how many counts
came less than 4 units, 7 µs, after it. The phase between the two panels' refreshes drifts, so eight
runs rule out an edge that is close by coincidence. *Seen*: 99 counts, **all just after a falling
edge of `IOC13`**, none just after another edge.

## extrtc: the power unit's registers

Reads the 8-bit registers of the [power unit](soc/clocks-power.md#power-unit), which are not in the
address space: a program reaches them one at a time through the window `EXT_RTC`, `0xC0050000`.
[extrtc.s](../../tools/ram/examples/extrtc.s)

| Argument | What it reads |
|---|---|
| `0x10000` | The six registers of the window itself |
| `0x20000` + c x `0x100` + r | c registers of the power unit, 1 to 8, from number r on, each twice. Gives also the longest access |
| `0x30000` | The words at `0xC0150004`, `0xC0150008` and `0xC015000C`, from which the BootROM copies some of the registers |

One access, a read or a write, with `r4` the address of the window, `r5` the number of the register,
and `r6` the value to write + `0x100`, or 0 for a read:

```asm
ours:   ldr     r2, [r4, #ADDR]         @ the index and the value found, to restore
        ldr     r12, [r4, #WR_DATA]
        str     r5, [r4, #ADDR]         @ the index of the register
        tst     r6, #0x100              @ ne: a write; eq: a read
        andne   r0, r6, #0xff
        strne   r0, [r4, #WR_DATA]      @ write: the value
        ldrne   r0, [r4, #REQ]
        orrne   r0, r0, #1              @ write: set bit 0
        moveq   r0, #2                  @ read
        str     r0, [r4, #REQ]          @ start the access
        bl      done                    @ poll bit 0 of R_EXT_RTC_READY
        bne     late
        ldr     r0, [r4, #RD_DATA]      @ the value read
        and     r5, r0, #0xff
        ldr     r0, [r4, #ADDR]         @ does the index read back?
        str     r0, [r10, #BACK]
        str     r2, [r4, #ADDR]         @ the old index
```

The stock firmware uses the window as well, in several steps and with interrupts enabled (*read*).
So the program makes each access atomic, with interrupts disabled, and only while the semaphore of
the stock firmware's tasks is free and no access is in progress. Afterwards it writes the old number
back and has that register read again, so that a preempted task finds the window as it left it. This
requires that `R_EXT_RTC_ADDR` (+0x4) can be read, which the results show. Interrupts are disabled
for 6 ms at most, and only if the unit is that slow: an access took 5 µs (*seen*).

With these arguments the program writes no register of the unit: only `R_EXT_RTC_ADDR`, and
`R_EXT_RTC_REQ` (+0xC) = 2, to read. To see what survives a power-off, compare a run before it with
one after it. Registers that are the same afterwards may have been written again, by the stock
firmware at each start or by the BootROM after a loss.

## alarmflags: the alarm's flag

How is the flag of the power unit's alarm cleared, and does an alarm time already past trigger it?
[extrtc.s](../../tools/ram/examples/extrtc.s), [power unit](soc/clocks-power.md#power-unit)

| Argument | What it does |
|---|---|
| `0x40000` | Sets the alarm 0.25 s ahead, polls its flag, bit 1 of `R_EXTRTC_INT_STATUS` (`0x40`), for 0.4 s at most, then tries to clear it |
| `0x40001` | The same with the alarm 2 s in the past |
| `0x40002` | Restores what one of these two could not, after status 4 |

Once the flag is set, the program writes 1 to it, then 0 if that has not cleared it. `r0` holds what
the register reads, and `RINGS` is bit 1; `put` writes a register of the unit and `rd` reads one,
through [the window](#extrtc-the-power-units-registers), and both return with Z clear if it failed:

```asm
        orr     r1, r0, #RINGS          @ a 1; the other bits as they are
        mov     r0, #INT_STATUS
        bl      put                     @ write r1 to the register r0
        bne     undo
        mov     r0, #INT_STATUS
        bl      rd                      @ read it back
        bne     undo
        strb    r0, [r5, #7]
        tst     r0, #RINGS
        beq     rung                    @ the 1 has cleared it
        bic     r1, r0, #RINGS          @ a 0; the other bits as they are
        mov     r0, #INT_STATUS
        bl      put
```

*Seen*: **writing 0 clears the flag, writing 1 leaves it**. An alarm 2 s in the past does not
trigger. One set 0.25 s ahead came after 0.03, 0.09 and 0.11 s, and once
not within 0.4 s: [the alarm is not exact](soc/clocks-power.md#power-unit).

IRQ `0x23` is masked meanwhile, and only bit 1 of `R_EXTRTC_INT_ENABLE` (`0x50`) is set: the stock
firmware sets bit 2 as well for the alarm that is to switch the camera on (*read*), and [needs
to](soc/clocks-power.md#switching-off-and-on-again). The program does
nothing if an alarm is set already. The alarm, the enable bits and the mask are restored; if that
fails, the IRQ stays masked until a call with `0x40002` succeeds.

The camera stayed on each time that the alarm came (*seen*), with only bit 1 enabled; with bit 2 set
as well this was not tried. Do not press its buttons during the test: the stock firmware's code for
the alarm does not take the semaphore, so it could access the unit at the same time.

## wake: an alarm left on

Does the power unit's alarm switch the camera on? Sets the alarm ahead, enables it, and **leaves it
set** when the program returns, for a camera that is then switched off.
[extrtc.s](../../tools/ram/examples/extrtc.s), [switching
off](soc/clocks-power.md#switching-off-and-on-again)

The argument is `0x60000` + the number of seconds, 1 to 3600: `0x6005A` for 90 s. `0x60000` alone
disables the alarm again; so does a start of the stock firmware (*read*). The program writes the
counter's value plus 128 per second to `R_EXTRTC_ALARM0` to `4`, then enables the alarm:

```asm
        mov     r0, #INT_ENABLE
        mov     r1, #RINGS              @ bit 1: the alarm
        bl      put                     @ write r1 to the register r0
```

Then eject the camera's disk and pull the cable: the stock firmware switches off, and sets bit 2 of
`R_EXTRTC_INT_ENABLE` (`0x50`) as well (*run*). Bit 1 alone would not do: [the alarm powers the chip
on](soc/clocks-power.md#switching-off-and-on-again) only with both. Nothing lit up at the alarm's
time (*seen*): the stock firmware, finding the power button not held, switches off again before it
lights anything (*run*). To see the start, the flash must hold a program that stays on.

## pllen: bit 15 of R_SYSTEM_PLLEN

Can bit 15 of `R_SYSTEM_PLLEN` (`0xD000005C`), whose role is not known, be written, and does
clearing it change anything? The argument is `0x50000`.
[extrtc.s](../../tools/ram/examples/extrtc.s), [CPU clock](soc/clocks-power.md#cpu-clock)

The program clears the bit, reads the register back twice, and restores the old value, `r6`. It runs
this code twice: first `r9` is the old value itself, a write that the stock firmware also makes
while it runs, so that the code is in the cache the second time, when bit 15 of `r9` is 0. `r4` is
`0xD0000000`, and the macro `powered` polls `R_SYSTEM_POWER_STATE` (+0x3C):

```asm
        str     r9, [r4, #PLLEN]        @ its own value, then with bit 15 = 0
        ldr     r1, [r4, #PLLEN]        @ read back at once
        powered r12                     @ until R_SYSTEM_POWER_STATE is not 0
        ldr     r2, [r4, #PLLEN]        @ and again
        str     r6, [r4, #PLLEN]        @ the old value
```

*Seen*: the register read `0x171D` at once, so **bit 15 is a read/write bit**, and nothing else
changed; it read `0x971D` again after the old value was written. Interrupts are disabled meanwhile,
and the program does nothing if the register is not `0x971D`.

**Stay beside the camera**: if the bit controls the PLL that the CPU clock comes from, the camera
can hang before the old value is restored. The watchdog should then restart it, if it still has a
clock (*inferred*); if not, unplug USB and switch the camera off. Neither happened.

## tear: a moving bar

When must a frame be sent to avoid tearing? Moves a white bar up and down at 300 pixels per second,
and starts each frame transfer at a moment that the argument selects; whoever watches the screen or
the projection sees whether the bar is broken. [tear.s](../../tools/ram/examples/tear.s),
[display](soc/display.md#timing)

Bits 7:0 of the argument say what to do, bits 23:8 hold a number n:

| Bits 7:0 | What it does |
|---|---|
| 1 | Clears the two framebuffers, puts the bar at the top, and draws n white squares, 0 to 9, at the bottom, to tell one run from another |
| 2 | Moves the bar for 1.4 s; each transfer starts at an edge of the screen's TE signal, or n x 256 cycles after it, n up to 2000 |
| 3 | The same without synchronisation: each transfer starts when the one before is complete |
| 4 | Sends the stock firmware's frame again |
| 5 | As 2, at the rising edges of the projector's TE signal |

Call it with 1 first, and with 4 at the end. The two framebuffers are at `0x700000` and `0x740000`,
which must be free: one is drawn while the other is sent. For 2, once the frame is drawn and the
transfer before is complete, with `r4` the address of `R_INT_KECON` and `r7` that of timer D:

```asm
1:      bl      limit                   @ ne when the time is over
        bne     late
        ldr     r0, [r4]
        tst     r0, #LINE0              @ the flag of line 0: an edge of IOC12
        beq     1b
        ldr     r1, [r7, #UPCOUNT]      @ the time of the edge
        push    {r1}
        bl      ack                     @ clear the flag
        pop     {r1}
later:  ldr     r2, [sp, #LATER]        @ the delay, 0 for none
2:      ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r1
        lsl     r0, r0, #16
        cmp     r2, r0, lsr #16
        bhi     2b
now:    ldr     r0, [r9, #WHICH]        @ the framebuffer just drawn, 0 or 1
        ldr     r1, =BUFFER
        add     r0, r1, r0, lsl #18     @ they are 0x40000 apart
        bl      start                   @ send it
```

*Seen*: **there is no tearing on the panel whose TE signal the transfers are synchronised with**,
the screen or the projector. The other shows tearing, and so do both without synchronisation: [the
table](soc/display.md#timing). A frame takes 0.88 ms to draw, as only the bar changes.

The stock firmware's interrupts `0x26` (external line 0) and `0x3B` (end of frame) are masked during
each call, so it sends no frame of its own.

## tone: a sound

Plays a triangle wave of 440 Hz for 0.5 s through the loudspeaker, more softly than a button's sound
at the lowest volume. The argument is 1. [tone.s](../../tools/ram/examples/tone.s),
[audio](soc/audio.md#output)

The sound output takes one sample at every second overflow of timer 4, so for 16000 samples per
second the timer overflows 32000 times: its preload is `0x10000` - 72000000 / 32000, as it counts
the CPU clock / 2. This code starts the timer and the output; `r7` is the address of timer 4's
control register, `r4` that of `R_DAC_CHA_CTRL`:

```asm
        ldr     r0, =RATE               @ 0xF736: 32000 overflows per second
        str     r0, [r7, #PRELOAD]
        ldr     r0, =0x2060             @ run, source B 6 (always on), source A 0 (clock / 2)
        str     r0, [r7]                @ start timer 4
        ldr     r0, [r4]
        orr     r0, r0, #0xf            @ bits 3:0 = 0xF and bit 6 = 0, as the stock
        bic     r0, r0, #0x40           @ firmware does for each sound
        str     r0, [r4]
```

DMA then feeds the output, from buffers of 400 samples; the next one must be started within 1 ms of
the end of one, as the output's FIFO holds 16 samples. The program allocates the DMA channel with
the stock firmware's own driver, as that firmware's tasks share the channels. The CPU writes the
samples through the cache, with no cache maintenance.

*Seen*: the tone is audible, and the output takes 16000.1 samples per second. The program does
nothing while another sound plays. The volume, the timer and the output are restored at the end.

## sprite: a small image into a larger one

Copies an image of 32 x 16 pixels into one of 48 x 18 with DMA channel 3, as for a sprite, at the
position (8, 1). [sprite.s](../../tools/ram/examples/sprite.s), [dma](soc/dma.md#copy-a-sprite)

| Argument | What it does |
|---|---|
| 1 | Copies the whole rectangle |
| 2 | Copies all but the pixels of the transparent colour, a third of them here |
| 3 | Fills the rectangle with one pixel of the source |

Beyond a [normal copy](#dma-a-copy-and-the-cache), the channel needs the strides of both images and
the transparent colour. `r4` is the address of the channel's control register, `r9` what
`R_DMA3_MISC` (+0x18) held, `r6` the argument:

```asm
        mov     r0, #W                          @ stride of the source, in pixels
        str     r0, [r4, #SPRITE_SIZE]
        mov     r0, #TW                         @ stride of the destination, in pixels
        str     r0, [r4, #LINE_LEN]
        ldr     r0, =KEY                        @ the transparent colour, 0xF81F
        str     r0, [r4, #TRANSPARENT]
        bic     r0, r9, #0xff0                  @ no time limit
        bic     r0, r0, #1 << 12
        cmp     r6, #2
        orreq   r0, r0, #1 << 12                @ transparent colour on
        str     r0, [r4, #MISC]
```

The count is then in pixels, and the control register `0x1109`: single halfwords; for the fill,
bit 7 too, which keeps the source address fixed. Interrupts are disabled meanwhile, for less than 1
ms.

The results give the address of the larger image, whose pixels the caller compares, and the time.
*Seen*: all three are correct, and take 10752 to 13568 cycles for the 512 pixels.

## invalidate: see what DMA wrote

Which cache commands let the CPU see what DMA wrote? Reads the source and the destination, so that
both are in the cache, copies one to the other with DMA channel 3, gives a command, and counts the
stale words in a normal read. [invalidate.s](../../tools/ram/examples/invalidate.s),
[cache](soc/clocks-power.md#cache)

The argument is the number of words x `0x100`, 1 to 4096, plus the command:

| Command | What it invalidates |
|---|---|
| 0 | Nothing |
| 1 | Each line of the destination, in the four ways |
| 2 | The range of addresses |
| 3 | The four ways, whole |

For 2, with `r10` the address of the cache's registers, `0xFF000000`, and `r8` that of the
destination, from 0; the write buffer has been drained before:

```asm
range:  ldr     r0, words                       @ the size
        lsl     r0, r0, #2                      @ in bytes
        str     r0, [r10, #INVALID_RANGE_SIZE]
        orr     r0, r8, #GO                     @ the address, and bit 31: start
        orr     r0, r0, #1                      @ invalidate
        str     r0, [r10, #INVALID_RANGE_ADDR]
```

*Seen*:

| Words | Stale without a command | Stale after any of the three |
|---|---|---|
| 64 | 64 | 0 |
| 1024 | 996 | 0 |
| 4096 | 3728 | 0 |

The range is [the fastest](soc/clocks-power.md#cache). The copy starts right after the last write of
its source, and is correct: that direction needs no command, as the cache writes through.

The copy goes from `0x700000` to `0x708000`; this memory must be free. The program does nothing if
the cache is in write-back mode, where an invalidated line could hold the only copy of its data.

## cache: how it works

Four tests of how the cache works. [cache.s](../../tools/ram/examples/cache.s),
[cache](soc/clocks-power.md#cache)

The cache has four ways, so a set holds four lines whose addresses differ by a multiple of `0x1000`;
a fifth replaces one of them. To see whether a line is still in the cache, the program writes
another value to the memory through `0xA0000000`, then reads the address normally: the old value
means that the line is there. Each test is made on 16 sets, or 16 lines, and each number of the
first two rows says for how many of them the answer is yes:

| Argument | What it does | Result (*seen*) |
|---|---|---|
| 0 | Reads lines A, B, C, D, A again, then a fifth, E. Are A, B, C, D still there? | 16 0 16 16: E replaced B in all sets, the [way after the last used one](soc/clocks-power.md#cache) |
| 1 | Does a write that misses bring its line in? Is a line cached at its address from 0 missing at `0x20000000`? Is it stale there after a write at the address from 0? Does it stay there when the range from 0 is invalidated? | 0 16 16 16: there is no write-allocate, and the two addresses use separate lines |
| 2 | Calls a routine that returns 1 and was read as data, after a write of a new one through `0xA0000000`; then after a normal write that makes it return 3; after one through `0xA0000000` that makes it return 4; after its line was invalidated. What does it return? | 1 3 3 4: the cache is unified for code and data. The CPU runs what it wrote normally, but stale code after a write that bypasses the cache |
| 3 | Reads the tags of a set in which only way 0 is valid, and how much the two counters rise for 16 reads | `0x807F8`, then `0x7FE` three times; `0x61` accesses and `0x61` hits, with those of the loop |

Arguments 4 to 6 are [further down](#the-cache-more-of-it). The code of 0, for one set: `r4` is line
A of the first set, `r7` the offset of this set, `r12` is `0x1000`:

```asm
1:      add     r0, r4, r7                      @ line A of this set
        ldr     r1, [r0]                        @ A
        ldr     r1, [r0, r12]!                  @ B
        ldr     r1, [r0, r12]!                  @ C
        ldr     r1, [r0, r12]!                  @ D
        ldr     r1, [r4, r7]                    @ A again: a hit
        ldr     r1, [r0, r12]!                  @ E: which line does it replace?
```

The program uses sets that its own code is not in, with interrupts disabled, and restores the
memory. It does nothing if `R_CACHE_CTRL` is not 3, the stock firmware's setting; so do the other
programs for the cache, below.

## replace: which way a line fill replaces

When does a line fill not replace the way after the last used one, and what counts as a use of a
way? This is what `cache`, argument 0, leaves open. [replace.s](../../tools/ram/examples/replace.s),
[cache](soc/clocks-power.md#cache)

The method is the same: lines A, B, C and D fill a set, then E, or E and F, come in. For 0 to 2 the
result is in how many of 16 sets A, B, C and D are still there at the end, in this order:

| Argument | Question | What it does | Result (*seen*) |
|---|---|---|---|
| 0 | Is an invalid way filled first? | Reads A to D, A again, invalidates C, reads E | 16 16 0 16: **yes**, E took the way of C. Otherwise E would have replaced B |
| 1 | Is a write that hits a use of the way? | Reads A to D, writes A, reads E | 16 0 16 16: **yes**, E replaced B, the line after A |
| 2 | Is a line fill a use of the way? | Reads A to D, A again, E, which replaces B, then F | 16 0 16 16: **no**, F replaced E. Otherwise it would have replaced C |
| 3 | Do the CPU's prefetches of the next two instructions allocate lines? | Runs a return that is the last word of its line, then one that is the first. In how many of 8 cases is the next line in the cache? | 8 0: **yes**; after the first word, the next two are still in the same line |

Arguments 4 and 5 are [further down](#the-cache-more-of-it). The code of 0 to 2, for one set: `r0`
is line A, also at `r4` + `r7`, `r12` is `0x1000`, and `r10` the address of the cache's registers:

```asm
        ldr     r1, [r0]                        @ A
        ldr     r1, [r0, r12]!                  @ B
        ldr     r1, [r0, r12]!                  @ C
        mov     r3, r0                          @ its address
        ldr     r1, [r0, r12]!                  @ D
        cmp     r6, #1                          @ the argument
        ldrne   r1, [r4, r7]                    @ 0 and 2: read A again
        moveq   r1, #1
        streq   r1, [r4, r7]                    @ 1: write A
        bhs     2f                              @ 1 and 2: C stays valid
        mov     r1, #16
        str     r1, [r10, #INVALID_RANGE_SIZE]
        orr     r1, r3, #GO
        orr     r1, r1, #1
        str     r1, [r10, #INVALID_RANGE_ADDR]  @ 0: invalidate C
2:      ldr     r1, [r0, r12]!                  @ E
        cmp     r6, #2
        ldreq   r1, [r0, r12]                   @ 2: F
```

## cost of an access

How many CPU cycles does an access take? Times 64 accesses of the same kind, in a loop that runs
from the cache. [cost.s](../../tools/ram/examples/cost.s), [cache](soc/clocks-power.md#cache)

| Argument | Access |
|---|---|
| 0 | None: the loop alone |
| 1, 2, 3 | Read that hits, that misses, through `0xA0000000` |
| 4, 5, 6 | Write that hits, that misses, through `0xA0000000` |
| 7, 8, 9 | Read of the on-chip RAM, of `R_CACHE_CTRL`, of a timer's register |
| 10 | None, but a multiplication by `0x12345678` |

Arguments from 11 on are [below](#the-cache-more-of-it). The loop, where `\access` is the
instruction under test; the step in `r8` is 16 where each access goes to a new line, otherwise 0:

```asm
1:      \access                                 @ the access under test
        add     r3, r3, r8                      @ its address, and the step
        subs    r2, r2, #1                      @ 64 iterations
        bne     1b
```

The results are the cycles of the loop, timed twice in a row. One access costs (cycles - cycles of
argument 0) / 64. For argument 2 only the first time counts, as the second loop finds the lines in
the cache.

[The table of the costs](soc/clocks-power.md#cache) has the results. Timer F must be stopped before,
and interrupts are disabled meanwhile.

## The cache: more of it

Further arguments of the three programs above, and those of
[modes.s](../../tools/ram/examples/modes.s), which tries what the stock firmware never uses: write
back, the flash through the cache, and the lockdown command. The names are those by which other
pages refer to these tests. The head of each program says what every result means.

| Name | Program, argument | Question | Result on the camera |
|---|---|---|---|
| `single` | [replace.s](../../tools/ram/examples/replace.s), 4 and 5 | Is the line fill of a fetch a use of the way? As argument 2 of `replace`, on 8 sets, with E brought in by a prefetch: of one of its words (4), or of two (5) | For 4, 8 0 8 8: no, F replaced E. For 5, 8 0 0 8: the fetch of the second word, which hits, is one, and F replaced C |
| `tags` | [cache.s](../../tools/ram/examples/cache.s), 4 and 5 | What do the tags of invalid lines hold? Read by code in the program's page (4), and in another (5) | The program's page, `0x7FE`, both times: in 1007 tags of 1007, and in 1008 of 1008. It is not the page of the code that reads |
| `counters` | cache.s, 6 | Do the two counters, of accesses and of hits, count writes, and uncached accesses? | They count writes, as a hit only if they hit. They do not count uncached accesses, nor accesses to registers |
| `cost2` | [cost.s](../../tools/ram/examples/cost.s), 11 to 14 | What do writes to the on-chip RAM and to registers cost, and a read at `0xD0000000`? | A write to the on-chip RAM takes 7 cycles, one to a timer's register 6, one to `R_CACHE_CFG` 2; the read takes 7 |
| `buffer` | cost.s, `0x100` + n and `0x200` + n | How many consecutive writes does the write buffer take before the CPU waits? n writes, 0 to 64, each to another line, through the cache (`0x100`) or through `0xA0000000` (`0x200`) | 11 consecutive writes cost 2 cycles each, those after them about 5. Uncached writes cost 8 each |
| `window` | cost.s, 15 | What does a read of the flash through `0xB0000000` cost, 16 bytes further each time? | It takes 607 and 619 cycles; the cost [depends on the distance](#readahead2-how-far-and-how-far-apart) |
| `sram` | cost.s, 16 | What does a fetch from the on-chip RAM cost? | It takes 6 cycles: 414 for 64 instructions and the return, against 78 from the cache |
| `writeback` | modes.s, 0 | Does [write-back mode](soc/clocks-power.md#write-back-and-lockdown) work? | Yes: a write that hits stays in the cache until the line is written back. A write that misses goes to the memory |
| `flashcache` | modes.s, 1 | Is the flash at `0x30000000` cached, and what does a line fill from it cost? | Yes; 867 cycles for each of 16 new lines, with the loop. The second read of a word took 560 cycles in all three runs, the first 466 or 468: it [waits for the line fill](#readahead-the-flash-after-a-first-word) |
| `lock` | modes.s, 2 | What does the lockdown command do, and what unlocks a line? | The line is filled and stays; the invalidate command on its range unlocks it |

`single` ran once, `window`, `sram`, `writeback`, `flashcache` and `lock` three times, the others
twice, each time with the same result to within some cycles. What follows
from them is on the page of the [cache](soc/clocks-power.md#cache).

In `counters`, a loop of 16 iterations without an access gives 88 accesses, and one with a counted
access 16 more. But this first loop gives 87 hits, not 88, because of a miss of the measuring code
itself. So the increase in hits from it to another loop is 1 too high.

**In write-back mode an invalidate command alone loses the data written**, and the mode must be left
in the [right order](soc/clocks-power.md#write-back-and-lockdown): `writeback` does it, with
interrupts disabled.

## readahead: the flash after a first word

Why does a second read of the same word of the flash, just after the first, [take longer than
it](soc/clocks-power.md#cache)? Two causes are possible, or both: the CPU gets its word before the
line fill ends, and the flash controller reads further than requested.
[readahead.s](../../tools/ram/examples/readahead.s), [flash
controller](soc/spi-flash.md#the-window)

| Argument | What it times |
|---|---|
| k x `0x10000` + n | **Two reads**, with a wait of 4 x (n + 1) cycles between them, n up to 1000. Through the cache, at `0x30000000`, the second is of the same word (k = 0), of the last one of the line (1), or of the first one of the next line (2); through `0xB0000000`, of the next word (3), or of one `0x10000` further (4) |
| `0x50000` + m | **32 consecutive reads** through `0xB0000000`: the same word (m = 0), words upwards (1), downwards (2), 16 bytes apart (3), `0x1C710` bytes apart (4) |

The code of the two reads, the macro `timed_pair` in
[window.inc](../../tools/ram/examples/window.inc). `r7` and `r9` are the addresses, `r12` is n, and
`r4` + `UPCOUNT` the count of timer F, which counts the CPU clock / 2:

```asm
        ldr     r0, [r4, #UPCOUNT]
        ldr     r1, [r7]                @ the first read
        ldr     r1, [r4, #UPCOUNT]      @ its end
1:      subs    r12, r12, #1            @ the wait, 4 cycles per iteration
        bpl     1b
        ldr     r2, [r4, #UPCOUNT]      @ the end of the wait
        ldr     r3, [r9]                @ the second read
        ldr     r3, [r4, #UPCOUNT]      @ its end
```

The results are the cycles of the first read, from its end to the second, and of the second. A read
timed so includes some 9 cycles of the measurement. Before each measurement the flash is not read
for 5120 cycles, and the first word is in a line that the cache does not have. The program only
reads the flash, and does nothing while the stock firmware uses it.

*Seen*, in cycles, with waits from 4 to 1988 in steps of 32; two runs gave the same:

| Second read | First read, wait and second read together, while the second has to wait | Second read alone, once the wait is long enough |
|---|---|---|
| The same word, or the last one of the line | 1044 to 1048 | 10, a hit, from a wait of about 590 on |
| The first word of the next line | 1234 to 1238 | 16 to 18, from 750 on |
| Uncached, the next word | 658 to 662 | 16, from 202 on |
| Uncached, `0x10000` further | | 466 to 502, whatever the wait |

A constant sum in the second column means that the second read ends at a fixed time after the start
of the first, whenever it was made: it waits for something that the first one started.

32 consecutive reads, in cycles for each: the same word 22.1, upwards 221.5, downwards and far apart
474.6, 16 bytes apart 618.5. **Both causes apply** (*inferred*); the consequences are on the page of
the [cache](soc/clocks-power.md#cache).

## readahead2: how far, and how far apart

How far does the flash controller read ahead by itself, and why do words 16 bytes apart cost more
than far ones? All reads are through `0xB0000000`, uncached.
[readahead2.s](../../tools/ram/examples/readahead2.s) shares its checks and its timing with
`readahead`, in [window.inc](../../tools/ram/examples/window.inc).

Bits 23:22 of the argument select the test; the head of the source gives the other fields, for the
wait, the distance and the first address:

| Bits 23:22 | Test |
|---|---|
| 0 | **A.** One read, a wait, then one read at a distance: what does the second cost? Some 16 cycles mean that the controller had read the word already |
| 1, 2 | **B.** One read, a wait, then 24 consecutive reads: the time of each, 1 to 12 or 13 to 24 |
| 3 | **C.** 32 consecutive reads at a fixed distance: the time of all. Also `CTRL`, `CMD` and `PARA` of the controller, which hold the command it reads with |

The loop of B: `r7` is the address, `r8` the distance in bytes, `r9` a table for the times, read
from timer F at half the CPU clock:

```asm
2:      ldr     r1, [r7], r8            @ read, then go d words further
        ldr     r1, [r4, #UPCOUNT]      @ the time at its end
        strh    r1, [r9], #2
        subs    r3, r3, #1              @ 24 reads
        bne     2b
```

Before each measurement the flash is not read for 5120 cycles. *Seen*, in cycles; two runs gave the
same:

- **A**, with waits of up to 5000 cycles, distances from 4 words before to 67 after, and a first
  word at `0x0`, `0x4`, `0x8`, `0xC` or `0xFC` of 256 bytes. After 1606 cycles or more, words 0 to
  7, counted from the first one read, cost 16 each, all others 466 to 470, for each of the five
  starts. After a wait of 10, words 1 to 7 cost 182, 374, 566, 758, 950, 1142 and 1334: 192 more for
  each. The others cost 466 to 506 after any wait.
- **B**, in order: 192 for each word, 474 for every 8th; after a wait of 5000, 22 for the first
  seven. 16 bytes apart: alternately 768 and 480. 32 bytes apart, or downwards: 480 each.
- **C**, each read: upwards 221.5, 402.6, 537.6, 618.6, 714.6, 810.6 and 900.9 for distances of 4 to
  28 bytes, in steps of 4; 474.6 from 32 bytes on, and downwards at every distance. `CTRL` =
  `0x2001`, `CMD` = `0x3`, `PARA` = `0x4000`.

So the controller [reads 8 words at a time](soc/spi-flash.md#the-window), from the one requested on,
and does not skip those between: a word 16 bytes further waits for the three before it.

**Sources.** Stock firmware: its copy of the time in RAM, `0xCCB50`.
