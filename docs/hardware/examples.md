# Examples

Small programs for the camera's chip, in ARM assembly. Each was run in the
[emulator](../../emulator/README.md) **and on the camera**, from the same file, but for those that
the table says have not. They run in RAM beside
the stock firmware, put back what they change, and end by themselves. None touches the flash.

The code below is the part that matters; the whole is in
[tools/ram/examples](../../tools/ram/examples), with what all of them share in
[example.inc](../../tools/ram/examples/example.inc). Register names are the *Generalplus SDK*'s
([about them](README.md#the-generalplus-sdk)).

## Results

Camera: stock firmware with the USB patch, disk mode, a card in.

| Example | In the emulator | On the camera |
|---|---|---|
| [clock](#clock-how-fast-is-the-cpu) | 144 MHz | 144 MHz, against three slow clocks: 32757, 8191 and 4096 Hz found |
| [timer](#timer-preload-and-count) | The same, corrected after the camera | A start loads the preload; writing the count has no effect; the preload keeps 32 bits |
| [loop](#loop-with-the-cache-and-without) | 4010 cycles with the cache, 68906 without: the second set by the camera | **4014 cycles with the cache, 68948 without** |
| [adc](#adc-buttons-and-battery) | 512, a guess | 508 to 521 with no button held, in forty readings; each key's value is in [keys](camera/keys.md) |
| [dma](#dma-a-copy-and-the-cache) | The same | Copy right; **all 64 words stale through the cache**. Channel 4 does not run |
| [rtc](#rtc-the-time-of-day) | Beside the stock firmware, switched on at 01:11:41: 01:11:43, then 01:11:48 after 5.0 s | 01:11:41, then 01:11:46 after 5.0 s |
| [rtcbits](#rtcbits-what-runs-the-real-time-clock) | The same | **Bit 15 alone runs the clock; a write keeps the second**: written 0.30 s after a new second, the next came 0.70 s later |
| [extrtc](#extrtc-the-power-units-registers) | The registers as the emulator has them, mostly plain memory; the words at `0xC0150000` are not modelled | **The trimming is where the BootROM copies it**: `0x26`, 6, 0, 1. An access takes 5 µs. After Reset and a restart every register was the same, and the counter had gone on |
| [alarmflags](#alarmflags-the-alarms-flag) | A 0 clears the flag, a 1 leaves it, an alarm already past does not ring; the alarm comes on time | **The same for the flag and the past alarm, but not on time**: set 0.25 s ahead, it came after 0.03, 0.09 and 0.11 s, and once not within 0.4 s |
| [wake](#wake-an-alarm-left-on) | The alarm starts the camera; the stock firmware switches it off again, with nothing lit | Nothing lit up: not decided |
| [pllen](#pllen-bit-15-of-r_system_pllen) | The same | **A plain bit**: `0x171D` read back at once, no visible effect, then `0x971D` again |
| [square](#square-draw-on-the-screen) | The same, corrected after the camera | The square blinks in the middle of the screen, inverting the USB logo behind it; a picture takes 16.0 ms to send |
| [turn](#turn-a-picture-turned) | The same, corrected after the camera; 1792 to 2560 cycles | All seven modes right, each pixel compared; 1792 to 2048 cycles for 32 x 16 pixels |
| [refresh](#refresh-the-panels-pace) | 47.9 Hz, one of the rates of the camera; a second start is ignored | **49.76 Hz** one time, 48.84 Hz another; a second start 4.98 ms after the first is ignored, the picture takes 16.03 ms |
| [lines](#lines-the-external-interrupt-lines) | The same, corrected after the camera | **Line 1 follows `IOC13`**, 13 flags for 13 rises, or 12 for 12 falls; line 0 follows `IOC12`; line 2 stays silent |
| [handler](#handler-an-interrupt-at-each-projector-refresh) | One interrupt for each rise, 11 or 12, the pin at 1 | **13 interrupts for 13 rises of `IOC13`**, then 12 for 12, each with the pin at 1 |
| [pace](#pace-the-panels-refresh-rate) | The bytes sent, all shown on the pins, and 47.9 and 45.1 Hz; the rates do not change | **Both panels obey**: 48.8 Hz down to 37.9; see the [warning](camera/screen.md#the-panel) |
| [timers](#timers-source-b-width-time-bases-which-irq) | The same, corrected after the camera | **Source B is a gate**: three square waves, time bases, constant values, the projector's refresh; **the count has 16 bits**; time base B at 8, 16, 32 and 64 Hz; **the highest IRQ wins** |
| [panel](#panel-counting-the-projectors-refreshes) | The same, corrected after the camera | **Source B 7 counts the falls of `IOC13`**, the projector's refresh: 99 of 99 |
| [tear](#tear-a-moving-bar) | The sequence only: tearing is not modelled | **The bar is whole on the panel whose refresh the pictures follow**, screen or projector, and broken otherwise |
| [tone](#tone-a-sound) | 8000 samples, each as computed, at 16000 a second | 16000.1 samples a second; everything put back. **The tone is heard**, softly |
| [sprite](#sprite-a-small-picture-into-a-larger-one) | Its sequence only: rectangles are not modelled yet | **Rectangle, transparent colour and fill all right**, each of 864 pixels compared; 10752 to 13568 cycles for 512 pixels |
| [invalidate](#invalidate-see-what-dma-wrote) | The same, but 1024 of 1024 | With nothing done, 64 words of 64 are stale, 996 of 1024, 3728 of 4096; **none after each of the three commands** |
| [cache](#cache-how-it-works) | The same, corrected after the camera, but for the counters | **No write-allocate; `0x20000000` is apart; code and data shared**; 16 0 16 16: the [way after the last used one](soc/clocks-power.md#cache) is replaced |
| [replace](#replace-which-way-a-line-fill-replaces) | The same, corrected after the camera | 16 16 0 16, 16 0 16 16, 16 0 16 16, 8 0, twice: **an invalid way first; a write that hits is a use of the way, the line fill of a read is not; fetches ahead bring lines in** |
| [cost](#cost-of-an-access) | The same less 1 cycle for each load and 3 for the multiplication; 6 a turn for the empty loop | **Read that hits 3 cycles, that misses 20.6, past the cache 19.4; write 2, past the cache 8; internal RAM and timer 8** |
| [single, tags, writeback, lock](#the-cache-more-of-it) | The same, corrected after the camera | **Only a hit is a use of the way, not a word fetched ahead; an invalid tag holds the page of the program that invalidated it; write back works, without write-allocate; a locked line stays until its range is invalidated** |
| [cost2, window, sram, flashcache](#the-cache-more-of-it) | The same costs, less 1 cycle for each load, but for the flash, which is not modelled as slow | **Internal RAM: write 7, fetch 6; a word of the flash every 16 bytes 610, a line of it 860**; a [second read](#readahead-the-flash-after-a-first-word) soon after the first takes 560 |
| [readahead](#readahead-the-flash-after-a-first-word) | The addresses and the waits, each checked; the flash is not modelled as slow | **The first word comes before the line fill ends, and the flash controller reads on by itself**: consecutive words upwards 221 cycles each, far apart 475, 16 bytes apart 618 |
| [readahead2](#readahead2-how-far-and-how-far-apart) | The addresses and the waits, each checked; the flash is not modelled as slow | **The flash controller reads 8 words at a time, from the one asked for on**, 192 cycles each, and a read of one of them waits for those before it |
| [counters, buffer](#the-cache-more-of-it) | Neither has a model | **Writes count, accesses past the cache do not; 11 writes in a row at 2 cycles, then 5 each** |
| [sensor](#sensor-which-image-sensor-is-it) | The same, corrected after the camera | Registers `0x09` to `0x0B`: `0x01`, `0x08`, `0x48`, a JX-H63P |
| [projector](#projector-lamp-and-fan) | `IOC6` at 1 for 0.2000 s, then 1.0000 s | The same times; **the lamp lights, the fan turns, and the USB logo is projected** |
| [backlight](#backlight-the-screens-light) | `IOC5` at 0, then at 1 again | The same, the pin reads as it is set; **the screen goes dark and comes back, the projection stays** |
| [alternate](#alternate-screen-and-projection-in-turn) | `IOC5` and `IOC6` change together | The same; **the screen and the projection take turns, and the fan starts and stops each time** |

## To run them

In the emulator: `cargo test --release --test examples -- --nocapture`, in
[emulator](../../emulator) ([the test](../../emulator/tests/examples.rs)).

On the camera, in disk mode with the USB patch and the broker running
([firmware.md](../notes/firmware.md#running-our-own-code-from-ram)), once it is
[your turn](../../tools/camqueue/README.md):

```sh
python3 tools/examples.py --look       # only reads
python3 tools/examples.py              # all of them; or name some: clock adc
python3 tools/examples.py sensor       # runs only when named
python3 tools/examples.py projector    # the same; lights the lamp: keep eyes away from the lens
python3 tools/examples.py backlight    # the same; the screen goes dark for 2 s, three times
python3 tools/examples.py alternate    # the same; lights the lamp: keep eyes away from the lens
python3 tools/examples.py tone         # the same; a soft sound for half a second
python3 tools/examples.py handler      # the same; an interrupt routine for a quarter of a second
python3 tools/examples.py pace         # the same; slows both panels for some seconds
python3 tools/examples.py rtcbits      # the same; stops the clock for some seconds, corrects it
python3 tools/examples.py timers       # the same; free timers and time bases, some seconds
python3 tools/examples.py --owner-there irqs        # stay beside the camera: could hang
python3 tools/examples.py extrtc       # the same; only reads; --save=FILE keeps what it read
python3 tools/examples.py --owner-there alarmflags  # the same: could go off
python3 tools/examples.py --owner-there pllen       # the same: could hang
python3 tools/examples.py cache cost   # the same; the first opens the cache's tags
python3 tools/examples.py replace      # the same
python3 tools/examples.py single tags counters cost2 buffer window  # more on the cache
python3 tools/examples.py sram writeback flashcache lock            # the same
python3 tools/examples.py readahead    # the same; only reads the flash, two words at a time
python3 tools/examples.py readahead2   # the same; how far the controller reads on
python3 tools/tear.py                  # tear: 3 rounds of 8 s to watch; --projector for its panel
python3 tools/ram/build.py             # after a change in a .s file
```

An example is a routine that gets its argument in `r6` and the address of its results, seven words,
in `r5`. [examples.py](../../tools/examples.py) loads it, calls it over USB, prints the results, and
puts the memory back.

## clock: how fast is the CPU?

Timer F counts the CPU clock / 256 while timer G counts a clock of known rate; the ratio gives the
speed. [clock.s](../../tools/ram/examples/clock.s), [timers](soc/timers.md)

```asm
        ldr     r0, =0x2061             @ run, source B 6 (always on), source A 1 (clock / 256)
        str     r0, [r4, #CTRL]
        bic     r0, r0, #15
        orr     r0, r0, r6
        str     r0, [r4, #G + CTRL]
```

Then it waits for a tick of G, notes F, waits for 1/128 s of G, and notes F again. Interrupts are
off meanwhile, 8 ms. On the camera:

| Source A of G | Ticks of G | CPU cycles | Rate, if the CPU is at 144 MHz |
|---|---|---|---|
| 2 | 256 | 1125376 | 32757 Hz |
| 3 | 64 | 1125120 | 8191 Hz |
| 4 | 32 | 1125120 | 4096 Hz |

`R_SYSTEM_PLLEN` was `0x971D`: 144 MHz by [the formula](soc/clocks-power.md#cpu-clock).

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

The count is then `0x8000`, not `0x1234`: **a start loads the preload**. With the timer stopped
again, `0x12345678` written to the count changes nothing, and `0x87654321` written to the preload
reads back whole.

## loop: with the cache and without

The same loop of two instructions, at its address and through `0xA0000000`.
[loop.s](../../tools/ram/examples/loop.s), [cache](soc/clocks-power.md#cache)

```asm
count:  subs    r0, r0, #1
        bne     count
        bx      lr
```

1000 turns take 4014 cycles with the cache, 4 a turn, and 68948 without, 69 a turn: **17 times
slower**.

## adc: buttons and battery

One reading of input 0, between two of the stock firmware's own.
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
step,
495. It was then plugged into USB. Run in a loop while the keys were pressed, it gave the
values of [each key](camera/keys.md).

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

What the cache does (`R_CACHE_CTRL` = 3, as the stock firmware sets it):

- **Source**: written through the cache just before, and DMA copied the new values, with no command
  to the cache. [invalidate](#invalidate-see-what-dma-wrote) shows it with a copy that starts at once.
- **Destination**: read before the copy, so it was in the cache, and **a normal read after the copy
  gave stale data**, all 64 words. Read what DMA wrote through `0xA0000000`, or invalidate its
  cache lines first.

On channel 4 the same program sees no end and nothing copied, as the data sheet's four channels say.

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

The seconds are read twice, so that a change between two reads is noticed.

The clock runs because the stock firmware started it: `R_RTC_CTRL` is then `0x8200` in the emulator,
and `R_RTC_BUSY` is 0. In the emulator without the stock firmware the example reads 0:00:00 every
time.

## rtcbits: what runs the real-time clock

Clears bit 15 of `R_RTC_CTRL`, then bit 9, for 1.3 s each, and looks whether the seconds go on; then
writes the seconds 0.3 s and 0.7 s after a new one, and times the next change with timer D.
[rtcbits.s](../../tools/ram/examples/rtcbits.s), [real-time clock](soc/clocks-power.md#real-time-clock)

```asm
        bicne   r0, r0, r9              @ the bit
        strne   r0, [r4, #CTRL]
```

The time is put back from the ticks since the first start, 0.1 to 0.6 s after a whole second, so the
error does not add up from one test to the next and stays under a second. The stock firmware counts
the time a second time, in RAM at `0xCCB50`, from the interrupt of each second: a stopped clock
stops this copy too, and both are corrected.

## square: draw on the screen

Inverts 64 x 64 pixels in the middle and sends the picture; a second call puts them back.
[square.s](../../tools/ram/examples/square.s), [screen](camera/screen.md), [display](soc/display.md)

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

The picture is sent when bit 19 of `R_PPU_IRQ_STATUS` rises: 2309120 cycles after the start, 16.04
ms, twice the same. **Bit 0 of `R_TFT2_CTRL` does not tell**: it was 0 again at the first look.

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

After a stop, a second start with address `0x81` reads the value. Nothing else is sent.

The sensor must be awakened first ([how](camera/board.md#image-sensor)). `examples.py` switches on
the clock, then the image processor's input, then MIPI, until it answers, and puts them back.
The program takes the I2C only while the stock firmware is not using it, and leaves it with the
queue off, as the stock firmware does after a read of its own. Do not run it with a live picture.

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

**Do not look into the lens.** The program ends the time itself, so the lamp goes off even if the
computer stops. Timer D gives the time; the stock firmware's ticks, then a number of turns, end it
if that timer stops. It refuses if the projector is on already. If the lamp stays on, press Reset.

While on, the pin's input register reads 1, and 0 after the end.

To project another picture, draw it first. [screen.py](../../tools/screen.py) leaves its last
picture, a text and colour bars, on the screen, and the projection shows it upright (*seen*):

```sh
python3 tools/screen.py 1 && python3 tools/examples.py projector
```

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

The computer waits 2 s between the two, and sets the pin to 1 at the end. If the screen stays dark,
press a key. It refuses if the screen is dark already.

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

**Do not look into the lens.** The computer waits 2 s between two changes, five rounds, and puts
back what it found. If the projector stays on, hold the top left key, or switch the camera off.

## turn: a picture turned

Turns a picture of 32 x 16 pixels, each one different, in the seven modes of the image converter.
[turn.s](../../tools/ram/examples/turn.s), [display](soc/display.md#image-converter)

```asm
        orr     r0, r7, #0x20000000     @ the SDRAM's own address
        str     r0, [r4]
        str     r0, [r4, #SOURCE2]
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TARGET]
```

The picture is written, and the result read, through `0xA0000000`, without the cache.

## refresh: the panel's pace

Times 24 refreshes of the panel, then starts a picture while another is on its way.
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

The stock firmware's handlers clear the flags that the program looks at, so it masks their two
interrupts meanwhile, in the interrupt controller. The flags still come. At each edge it also reads
`IOC12` and `IOC13`: the first was at 1 at all 25, the second at none, though it rose 24 times.

## lines: the external interrupt lines

Switches external lines 1 and 2 on for a quarter of a second, and notes which change of `IOC12` or
`IOC13` comes with each flag. Then the same with the other edge.
[lines.s](../../tools/ram/examples/lines.s), [interrupts](soc/interrupts.md#external-lines)

```asm
        str     r0, [r4]                @ the edges first
        orr     r0, r0, #6
        str     r0, [r4]                @ then the lines
        orr     r0, r0, #FLAGS
        str     r0, [r4]                @ what this may have caused is not counted
```

Interrupts `0x15` and `0x16` stay masked, and `0x26` is masked meanwhile: the stock firmware's
routine for it would clear the flags of the other lines too.

## handler: an interrupt at each projector refresh

Has a routine of its own called at each rise of `IOC13` for a quarter of a second, beside the stock
firmware. [handler.s](../../tools/ram/examples/handler.s),
[interrupts](soc/interrupts.md#external-lines)

```asm
        ldr     r0, =ROUTINE            @ 0xBCA10
        adr     r1, rise
        str     r1, [r0]
        ldr     r0, =HANDLER            @ 0xBCA70
        ldr     r1, =STOCK_HANDLER      @ 0x1B520
        str     r1, [r0]
```

The line and its interrupt are switched on after that, and off before the two places get their 0
back. The routine may change `r0` to `r3` only. It switches the line off after 100 calls, so that a
signal far too fast cannot take all the time.

## pace: the panels' refresh rate

Times the refreshes of both panels, and changes their rate with command `0xB1`.
[pace.s](../../tools/ram/examples/pace.s), [screen](camera/screen.md#the-panel)

```asm
bytes:  .byte   0xfd, 0, 0x06, DATA, 0x08, DATA
        .byte   0xb1, 0
h:      .byte   0x0f, DATA, 0x02, DATA, 0x04, DATA
        .byte   0xfd, 0, 0xfa, DATA, 0xfc, DATA
        .byte   0x2c, 0
```

All of it goes with interrupts off and between two pictures. The program reads the pins back during
each write strobe, and counts the bytes that they did not show.

## timers: source B, width, time bases, which IRQ

Four questions on parts that the stock firmware does not start: timers F, G, H and time bases A, B.
[timers.s](../../tools/ram/examples/timers.s), [timers](soc/timers.md),
[interrupts](soc/interrupts.md)

- What each value of source B does, with source A 1, then 5: the counts against timer D.
- Whether a preload of `0xFFF0`, `0x1FFF0` or `0xFFFFFFF0` overflows after 16 counts.
- How often bit 15 of a time base comes, and whether writing 1 clears it.
- Which number `R_INT_IRQNUM` gives when three timers' interrupts wait, then two, then one.

*Seen*: [the table of source B](soc/timers.md), a count of 16 bits, 7.999 to 63.993 Hz for time base
B, whose bit 15 a 1 clears at once, and the [highest number first](soc/interrupts.md), in the four
orders tried. Time base A runs on the camera, so its rate is not measured.

```asm
        ldr     r0, [r10, #IRQMASK_LOW] @ the CPU's interrupts are off
        bic     r0, r0, r11
        str     r0, [r10, #IRQMASK_LOW]
```

For the last, the three are unmasked in the controller only while the CPU's interrupts are off; they
are stopped, cleared and masked again before that ends. This part runs alone, as
`examples.py --owner-there irqs`, and `timers` runs the others: if reading the number did more than
it seems, the camera could hang.

## panel: counting the projector's refreshes

Has timer F count the rises of source B 7 for a quarter of a second, and looks at `IOC12` and
`IOC13` in the same turns: which edge comes just before each count?
[timers.s](../../tools/ram/examples/timers.s), argument `0x500`, [timers](soc/timers.md)

```asm
        ldr     r3, =0xa075             @ clear the flag, run, source B 7, source A 5
        str     r3, [r4]
        ldr     r3, [r4, #UPCOUNT]
```

The two panels' refreshes drift past each other, so over eight runs an edge that only happens to be
close falls out. *Seen*: 99 counts, all just after a fall of `IOC13`, none just after another edge.
Run it as `examples.py --owner-there panel`.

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
program makes each access whole with interrupts off, and only while the semaphore of the stock
firmware's tasks is free and no access is under way. After it, it writes the old number back and has
that register read again, so that a task stopped halfway finds the window as it left it. This
supposes that `R_EXT_RTC_ADDR` can be read, which the program checks and prints. Interrupts are off
for 6 ms at most, and only if the unit is that slow.

The program writes no register of the unit: only `R_EXT_RTC_ADDR`, and `R_EXT_RTC_REQ` with 2, to
read. `examples.py` compares registers 8, 9, `0x63` and `0x64` with what the BootROM makes of the
words. To see what a power-off leaves:

```sh
python3 tools/examples.py extrtc --save=before.json
python3 tools/examples.py extrtc --compare=before.json    # after it
```

Registers that are the same afterwards may have been written again: the comparison says which ones
the stock firmware writes at each start, and which the BootROM fills after a loss.

## alarmflags: the alarm's flag

Sets the alarm of the power unit 0.25 s ahead, then 2 s ago, and looks for bit 1 of
`R_EXTRTC_INT_STATUS` for 0.4 s; when it comes, writes 1 to it, then 0.
[extrtc.s](../../tools/ram/examples/extrtc.s), [power unit](soc/clocks-power.md#power-unit)

```asm
        orr     r1, r0, #RINGS          @ a 1; the other bits as they are
        mov     r0, #INT_STATUS
        bl      put
```

IRQ `0x23` is masked meanwhile, and only bit 1 of `R_EXTRTC_INT_ENABLE` is set: the stock firmware
sets bit 2 as well for the alarm that is to switch the camera on (*read*). It refuses if an alarm is
set. The alarm, the enable bits and the mask are put back; if that fails, the IRQ stays masked and
`examples.py` tries again.

**Stay beside the camera**, and leave its keys alone: nothing read shows that an alarm leaves a
running camera on, and the stock firmware's code for the alarm does not take the semaphore.

## wake: an alarm left on

Sets the alarm of the power unit 90 s ahead, enables it and leaves it on, for a camera that is then
switched off. [extrtc.s](../../tools/ram/examples/extrtc.s), argument `0x6005A`,
[switching off](soc/clocks-power.md#switching-off-and-on-again)

```asm
        mov     r0, #INT_ENABLE
        mov     r1, #RINGS
        bl      put
```

Run it as `examples.py --owner-there wake`, eject the camera's disk, and pull the cable: the stock
firmware then switches off, and sets bit 2 of `R_EXTRTC_INT_ENABLE` as well (*run*). In the emulator
the alarm starts the camera, and the stock firmware switches it off again before anything lights up.
On the camera nothing lit up either (*seen*), so whether it started is
[not known](open-questions.md#chip). `wakeoff` takes the alarm off again; so does a start of the stock
firmware (*read*).

## pllen: bit 15 of R_SYSTEM_PLLEN

Writes the register with bit 15 at 0 and the other bits as they are, reads it back twice, and writes
the old value. [extrtc.s](../../tools/ram/examples/extrtc.s),
[CPU clock](soc/clocks-power.md#cpu-clock)

```asm
        str     r9, [r4, #PLLEN]
        ldr     r1, [r4, #PLLEN]
        powered r12                     @ until R_SYSTEM_POWER_STATE is not 0
        ldr     r2, [r4, #PLLEN]
        str     r6, [r4, #PLLEN]
```

It first does the same with the bit as it is, which the stock firmware also does while it runs, so
that the code is in the cache the second time. Interrupts are off, and it refuses if the register is
not `0x971D`.

**Stay beside the camera**: if the bit switches the PLL that the CPU's clock comes from, the camera
can hang before the old value is back. The watchdog should then restart it, if it still has a clock
(*inferred*); if not, unplug USB and switch the camera off. Neither happened.

## tear: a moving bar

Moves a white bar up and down, sending the pictures at each refresh of the screen or of the
projector, without waiting, or late.
[tear.s](../../tools/ram/examples/tear.s), [display](soc/display.md#timing)

```asm
1:      bl      limit
        bne     late
        ldr     r0, [r4]
        tst     r0, #LINE0
        beq     1b
```

[tear.py](../../tools/tear.py) runs it: three rounds in an order that it does not tell, numbered by
the white squares at the bottom, to look at without knowing. The two pictures are at `0x700000` and
`0x740000`. A picture takes 0.88 ms to draw, as only the bar changes. The stock firmware's picture
is sent again at the end.

## tone: a sound

Plays 440 Hz for half a second, more softly than a key at the lowest volume.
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

It refuses while another sound plays. The DMA channel is asked from the stock firmware's driver, as
its tasks share the channels. The CPU writes the samples through the cache, with nothing done to it.
`examples.py` plays it only when it is named.

## sprite: a small picture into a larger one

Copies 32 x 16 pixels into a picture of 48 x 18, whole, then without the transparent colour, then
fills the same rectangle. [sprite.s](../../tools/ram/examples/sprite.s),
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

The copy also starts right after the last write of its source, and is right.

## cache: how it works

Which line a new one replaces, whether a write brings its line in,
whether 0 and `0x20000000` are two addresses to the cache, whether code and data share it, and what
its tags hold. [cache.s](../../tools/ram/examples/cache.s), [cache](soc/clocks-power.md#cache)

```asm
        ldr     r1, [r0]                        @ A
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!                  @ D
        ldr     r1, [r4, r7]                    @ A
        ldr     r1, [r0, r12]!                  @ the fifth
```

A line is still in the cache if a normal read gives stale data after a write through `0xA0000000`.
The program uses 16 sets that its own code is not in, with interrupts off, and puts the memory back.

## replace: which way a line fill replaces

What `cache` leaves open, on the same sets: whether an invalid way is
filled first, whether a write that hits and a line fill count as a use of the way, and whether the
CPU's fetches of the two instructions ahead bring lines in.
[replace.s](../../tools/ram/examples/replace.s), [cache](soc/clocks-power.md#cache)

```asm
        orr     r1, r3, #GO
        orr     r1, r1, #1
        str     r1, [r10, #INVALID_RANGE_ADDR]  @ C
2:      ldr     r1, [r0, r12]!                  @ E
```

## cost of an access

64 times the same access, in a loop that runs from the cache: reads
and writes that hit, that miss, and past the cache; internal RAM; registers.
[cost.s](../../tools/ram/examples/cost.s), [cache](soc/clocks-power.md#cache)

```asm
1:      \access
        add     r3, r3, r8
        subs    r2, r2, #1
        bne     1b
```

## The cache: more of it

More arguments of the three programs above, and [modes.s](../../tools/ram/examples/modes.s); each
has a name of its own in [examples.py](../../tools/examples.py). The head of each program says what
every value means.

| Name | Program, argument | What it asks | The camera's answer |
|---|---|---|---|
| `single` | [replace.s](../../tools/ram/examples/replace.s), 4 and 5 | Is the line fill of a fetch a use of the way? | 8 0 8 8: not when one word is fetched ahead; 8 0 0 8: the hit of a second word is |
| `tags` | [cache.s](../../tools/ram/examples/cache.s), 4 and 5 | What do the tags of invalid lines hold, read by code in two different pages? | The program's page, `0x7FE`, both times: 1007 of 1007, 1008 of 1008. Not that of the code that reads |
| `counters` | cache.s, 6 | Do the two counters count writes, and accesses past the cache? | Writes yes, as a hit only if they hit; past the cache and registers no |
| `cost2` | [cost.s](../../tools/ram/examples/cost.s), 11 to 14 | Writes to the internal RAM and to registers, a read at `0xD0000000` | 7 cycles; 6 for a timer's register, 2 for `R_CACHE_CFG`; 7 |
| `buffer` | cost.s, `0x100` + n and `0x200` + n | How many writes does the write buffer take? | 11 in a row cost 2 cycles each, those after them about 5; 8 each past the cache |
| `window` | cost.s, 15 | A read of the flash through `0xB0000000`, 16 bytes further each time | 607 and 619 cycles; [other orders](#readahead-the-flash-after-a-first-word) take less |
| `sram` | cost.s, 16 | A fetch from the internal RAM | 6 cycles: 414 for 64 instructions and the return, 78 from the cache |
| `writeback` | modes.s, 0 | Does write back work as described? | Yes; a write that misses goes to the memory |
| `flashcache` | modes.s, 1 | Is the flash at `0x30000000` cached, and what does a line fill from it cost? | Yes; 867 cycles for each of 16 new lines, with the loop. The second read of a word took 560 cycles in all three runs, the first 466 or 468: it [waits for the line fill](#readahead-the-flash-after-a-first-word) |
| `lock` | modes.s, 2 | What does the lockdown command do, and what unlocks a line? | The line comes in and stays; the invalidate command on its range unlocks it |

`single` ran once, `window`, `sram`, `writeback`, `flashcache` and `lock` three times, the others
twice, each time with the same result or within some cycles. The meaning of the numbers is on the
page of the [cache](soc/clocks-power.md#cache). In `counters`, the 87 hits of the first loop for 88
accesses are a miss of the measuring code itself, so each number of hits after it is 1 too high.

## readahead: the flash after a first word

Why does a second read of the same word of the flash, just after the first,
[take longer than it](soc/clocks-power.md#cache)? Two causes are possible, or both: the CPU gets its
word before the line fill ends, and the flash controller reads further than it was asked. [readahead.s](../../tools/ram/examples/readahead.s)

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
- **32 reads in a row** through `0xB0000000`: the same word, words upwards, downwards, 16 bytes
  apart, `0x1C710` bytes apart.

Each point has a line that the cache does not have, after 5120 cycles without a read of the flash.
Timer F counts, at half the CPU's clock.

On the camera, two runs with the same result (*seen*), in cycles:

| Second read | First, second and the wait together | Costs, once the wait is long enough |
|---|---|---|
| The same word, or the last one of the line | 1044 to 1048 | 10, a hit, from about 590 on |
| The first word of the next line | 1234 to 1238 | 16 to 18, from 750 on |
| Past the cache, the next word | 658 to 662 | 16, from 202 on |
| Past the cache, `0x10000` further | | 466 to 502, whatever the wait |

32 in a row: the same word 22.1 each, upwards 221.5, downwards and far apart 474.6, 16 bytes apart
618.5. **Both causes are true** (*inferred*); what follows from it is on the page of the
[cache](soc/clocks-power.md#cache).

## readahead2: how far, and how far apart

How far does the flash controller read on by itself, and why do words 16 bytes apart cost more than
far ones? All through `0xB0000000`, each point after 5120 cycles
without a read of the flash. [readahead2.s](../../tools/ram/examples/readahead2.s) shares its checks
and its timing with `readahead` in [window.inc](../../tools/ram/examples/window.inc).

- **A.** One word, a wait of up to 5000 cycles, then one word, from 4 words before to 67 after it:
  what the second costs. Some 16 cycles: the controller had it already. The first word is at `0x0`,
  `0x4`, `0x8`, `0xC` or `0xFC` of 256 bytes.
- **B.** One word, a wait, then 24 reads in a row, with the time of each.
- **C.** 32 reads in a row, 4 to 64 bytes apart in steps of 4, then 128, 256 and 1024, upwards and
  downwards. And `CTRL`, `CMD` and `PARA` of the controller, which tell what command it reads with.

On the camera, two runs with the same result (*seen*), in cycles:

- **A.** After 1606 cycles or more, words 0 to 7 cost 16 each, all others 466 to 470, for each of
  the five starts. After a wait of 10, words 1 to 7 cost 182, 374, 566, 758, 950, 1142 and 1334: 192
  more for each. The others cost 466 to 506 after any wait.
- **B.** In order: 192 for each word, 474 for every 8th; after a wait of 5000, 22 for the first
  seven. 16 bytes apart: 768 and 480 in turn. 32 bytes apart, or downwards: 480 each.
- **C.** Upwards 221.5, 402.6, 537.6, 618.6, 714.6, 810.6 and 900.9 for 4 to 28 bytes; 474.6 from 32
  bytes on, and downwards at every distance. `CTRL` = `0x2001`, `CMD` = `0x3`, `PARA` = `0x4000`.

So the controller [reads 8 words at a time](soc/spi-flash.md#the-window), and does not skip those
between.
