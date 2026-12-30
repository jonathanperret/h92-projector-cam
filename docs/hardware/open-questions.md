# Open questions

What this reference cannot answer, and the test **on the camera** that would settle it. An answer
goes to its page, marked *seen*, and into the emulator, in the same piece of work
([the rules](README.md#two-rules-for-this-reference)).

*Word*: read registers with [gpmem.py](../../tools/gpmem.py), on the camera in disk mode. *RAM*: a
program of ours in RAM ([run_ram.py](../../tools/run_ram.py)). *Bench*: a meter, an oscilloscope or
the owner's hands. None needs the flash to be written. The USB broker passes few
writes, so a test that writes a register needs a program in RAM. **Reading a register can change
it** (queues, flags): look at its page first. What is missing beside these questions, whole parts of
peripherals included: [coverage.md](coverage.md).

## First, because others depend on them

| Question | What is known | Test |
|---|---|---|
| How long does the watchdog leave, for each period? | [clocks-power](soc/clocks-power.md#watchdog): it is on, period 5 | RAM: with interrupts off, loop without feeding it and time the restart; then again with bit 15 clear |

## For apps

What a game needs first ([coverage](coverage.md#what-an-app-needs)). Of the questions below, those on
external line 0 and on a start during a picture count too.

| Question | What is known | Test |
|---|---|---|
| Which pairs of buttons can be told apart when held together? | [keys](camera/keys.md): five share one ADC input, so a pair gives one value, not known | Word or RAM: record the ADC while the owner holds each of the ten pairs, and each button with the power button |
| Does our own code get sound out? | [audio](soc/audio.md): *read*, *run* | RAM: a tone of 440 Hz for half a second, at a low volume, with the DMA; the owner listens, or an oscilloscope on the loudspeaker |
| Can the DMA copy a sprite with a transparent colour? | [dma](soc/dma.md): *SDK* | RAM: a small copy with +0x10, +0x14 and bit 12 of +0x18 set |

## Chip

| Question | What is known | Test |
|---|---|---|
| Must the write buffer be emptied before DMA? Does forgetting its lines make the cache see what DMA wrote? | [clocks-power](soc/clocks-power.md#cache) | RAM: [the dma example](examples.md#dma-a-copy-and-the-cache), started right after the last write; then with `R_CACHE_INVALID_LINE` before the normal read |
| Does code copied to other addresses through the cache run right at once? | [clocks-power](soc/clocks-power.md#cache): it writes through, so it should (*inferred*) | [run_app.py](../../tools/run_app.py) with a small app, several times |
| What replaces the BootROM by the SDRAM at address 0? | a *guess* | RAM: read `0xD0200000` to `+0x3FC` and `0xC0000100` to `+0x17C`; then look in the BootROM for the write |
| Does our own code get sound from the microphone? Are the samples signed, what does the gain do, does the DMA go on to the second buffer by itself? | [audio](soc/audio.md#microphone): *read* | RAM: the app `check` of the [SDK](../../sdk/README.md) |
| Do interrupts of the free timers 5 to 7 reach our own code? Do several bytes in one I2C transfer, and a repeated start, work? | [timers](soc/timers.md), [i2c](soc/i2c.md): *read* and *run*; the repeated start is untried | RAM: the app `check` of the [SDK](../../sdk/README.md); then a read of three registers at once, and a start without a stop before it |
| What does timer source B do? Does the count go beyond 16 bits? | [timers](soc/timers.md) | RAM: a free timer (5 to 7) against timer 3, for each value of source B; then a preload of `0xFFF0`, to see whether it overflows at `0x10000` |
| Do the time bases work as described? | *read* | RAM: start one with its interrupt off, watch bit 15 |
| Which IRQ wins when several wait? | the emulator: the lowest | RAM: mask all, raise two timers' flags, read `0xD0100028` |
| Source of IRQ `0x27` | [interrupts](soc/interrupts.md) | RAM: mask all, read the pending number while each part is used |
| Are +0x8, +0xC and +0x10 of a port what the *SDK* says? What does each attribute give? | [gpio](soc/gpio.md) | RAM and bench: on a pin that goes nowhere (to be found first), the eight settings, with a meter and a 10 kΩ resistor to each supply |
| Which pins are the startup straps? | `IOA0` to `IOA7`, *inferred* | Bench: one data line of the screen pulled high through a resistor at power-up; look for `1b3f:8006` |
| Which bits of `R_RTC_CTRL` run the real-time clock? Does writing the time start a new second? | the stock firmware sets 15 and 9; the emulator needs 15 only, and keeps the second, both *guesses* ([clocks-power](soc/clocks-power.md#real-time-clock)) | RAM: with the time saved, clear one bit at a time and watch the seconds; write the seconds and time the next change against timer 3; then put the time back |
| Does our own code read and set the clock of the power unit? Are its six bytes held together while they are read? | [clocks-power](soc/clocks-power.md#power-unit): *read* and *run* | RAM: the app `check` of the [SDK](../../sdk/README.md) reads it only; then the example `clock`, which can set it |
| How do the bits of `R_EXTRTC_INT_STATUS` clear, and does an alarm already past ring? | a 0 clears, a 1 leaves it; it does not ring: *guesses* | RAM: with IRQ `0x23` masked, set an alarm 2 s ahead, write 1 then 0 to the bit; then an alarm 2 s ago |
| Is the codec's description right? Does it add the end marker? | [jpeg](soc/jpeg.md): *read*, and a *guess* | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs), which decompresses a file and compresses on `CODEC1`; then RAM: compress a small picture on `CODEC1`, look at the last bytes, and decompress it again |
| How do the scalers interpolate? Does Cb come before Cr in packed 4:2:0? | [scaler](soc/scaler.md): *guesses* | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs) for RGB565 as input, and for the colours of 4:2:0; then RAM: scale a small picture of known pixels on `SCALER1`, in each format and with both outputs |
| Does the alarm switch the camera on? Does it keep to its weekdays, and ring again the next day? | the code says no to all three ([clocks-power](soc/clocks-power.md#switching-off-and-on-again), [emulator](../../emulator/README.md#date-and-time)) | Owner: in Tool, Alarm clock, set an alarm two minutes ahead for today, switch off, wait; then one for another weekday, camera on; then leave it on until the same time the next day |
| Does the power key restart a camera that was switched off on its charger, when the charger came while it was on? | yes when it was off as the charger came (*seen*, [clocks-power](soc/clocks-power.md#switching-off-and-on-again)); in the other case the emulator says no: another task still feeds the watchdog every 0.3 s, so it depends on the period | Owner: camera on, plug in the charger, switch off, press the key for a second |
| Do all the registers of the power unit survive a power-off? | its time does, and starts from 0 when the battery has been unplugged (*seen*, [clocks-power](soc/clocks-power.md#power-unit)) | RAM: read the signature after a power-off, and after the battery was unplugged |
| What do bits 1, 2 and 5 of `0xD0000068` mean? | a second power key (*SDK*), the charger (*inferred*), unknown; `0x24` with USB in, `0x25` with the power button held too | USB off: a program that keeps the reading in RAM |
| What is bit 15 of `R_SYSTEM_PLLEN`? | set on the camera, not in the emulator | Code first: who writes it. RAM: write it 0 and read it back, without a change of the other bits |
| Must the image converter's pictures start at a multiple of some number of bytes? | [display](soc/display.md#image-converter): all those tried start at a multiple of 64, and the SDK insists on it | RAM: [turn](examples.md#turn-a-picture-turned) with source and target moved by 2, 4, 8, 16 and 32 bytes |
| What do `0xC0150000`'s words mean? | [memory-map](soc/memory-map.md#peripherals): two are not 0 | Code first: what the BootROM does with them |
| How many pictures a second does the sensor give, and what do the image processor's other registers do? | [camera-input](soc/camera-input.md#exposure-and-white-balance): 25 *inferred* from the exposure table, 30 a *guess* of the emulator | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs) counts the pictures; or RAM, with the sensor on: count bit 4 of `0xD0800164` |
| Is a new address of a scaler that follows the camera used from the next picture on, when it is written after the end of one? For how long after? | the stock firmware does so for the first output (*run*) ([scaler](soc/scaler.md)); the SDK for both | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs): it counts the pixels that were not written, and compares a photo with a live picture |
| Do the image processor and `SCALER1` give the whole picture, 1280 x 720? | the stock firmware takes 960 x 720 at most | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs), or the key Right in its [viewfinder](../../sdk/h92/examples/viewfinder.rs) |
| Which colour is each sum of the white balance's measurements, and do red and blue stand where we think in its gains? | [camera-input](soc/camera-input.md#exposure-and-white-balance): *inferred* | RAM, with the sensor on: a red sheet, then a blue one, before the lens, and read +0x468 to +0x480; then one gain doubled at a time, as the SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs) does |

## Camera

| Question | What is known | Test |
|---|---|---|
| Is external line 0 the panel's tearing-effect output, and at what rate? | the emulator: 60 Hz, a *guess* | RAM: count its flag in `0xD0100020` for a second |
| Which parts of the panel's set-up are needed, and in which state is it at power-on? | [screen](camera/screen.md#the-panel): asleep, off and not inverted, a *guess* | RAM: `0x01`, then the stock table with one command less at a time, and a picture after each |
| Does the panel take a command while a picture is being sent? Is it black after `0x28`? | the emulator: no, and yes, both *guesses* | RAM: `0x21` 5 ms after a start, then `0x2C` and a picture; `0x28` for a second, with the light on |
| Does mode `0xC` of `R_TFT2_CTRL` send pictures without end, and set bit 19 for each? How is it stopped? | *SDK* (name); the emulator: yes, and by any other write, *guesses* | RAM: start it, count bit 19 of `R_PPU_IRQ_STATUS` for a second, then write `0x20D4` |
| Does the controller send commands itself, in modes `0x8` and `0xA`? | [display](soc/display.md): *read*, untried | RAM: `0x21` and `0x2C` that way |
| What does a start do while a picture is being sent? | the emulator ignores it, a *guess* | RAM: start twice, 5 ms apart, and time bit 19 of `R_PPU_IRQ_STATUS` |
| Is the pad `TX` the chip's serial output, at 115200 bauds? | [uart](soc/uart.md) | Bench: oscilloscope on the pad at power-up |
| Which bits awaken the image sensor? | [board](camera/board.md#image-sensor): `0x2900`, `0x4800` and `0x19` in three registers, together (*seen*) | RAM, after a restart without opening Camera: the same with one bit less at a time; a restart after each success |
| Which voltage does each battery step stand for? | [keys](camera/keys.md#battery) | Bench: meter on the battery while the ADC is read, at several charges |
| What is the button behind the `Reset` hole wired to? | [board](camera/board.md#connectors): it switches the camera off with USB plugged in, and the clock runs on (*seen*) | Bench: follow its traces |
| Which circuit is each converter on the board? | markings only | Bench: follow the traces, measure the outputs |
