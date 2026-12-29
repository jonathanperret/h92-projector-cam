# Open questions

What this reference cannot answer, and the test **on the camera** that would settle it. An answer
goes to its page, marked *seen*, and into the emulator, in the same piece of work
([the rules](README.md#two-rules-for-this-reference)).

*Word*: read registers with [gpmem.py](../../tools/gpmem.py), on the camera in disk mode. *RAM*: a
program of ours in RAM ([run_ram.py](../../tools/run_ram.py)). *Bench*: a meter, an oscilloscope or
the owner's hands. None but the one marked needs the flash to be written. The USB broker passes few
writes, so a test that writes a register needs a program in RAM. **Reading a register can change
it** (queues, flags): look at its page first.

## First, because others depend on them

| Question | What is known | Test |
|---|---|---|
| Which button gives which code, and which value? | [keys](camera/keys.md) | RAM: return the ADC's result while the owner holds each button; twenty readings each |
| Do `IOC5`, `IOC6`, `IOC7` drive the backlight, the projector and an indicator light? | [board](camera/board.md#pins): `lcd`, `power`, `led`; what the firmware does with them fits | Owner: hold each button for 2 s in the home menu; which one starts the projector? Then the meter on `IOC6` (pin 53), projector off and on |
| What turns on the fan? | Perhaps `IOC6`: no other pin changes with the projector | Owner: does the fan start with the projector, or run always? Bench: follow the trace from the connector. Before any test of the lamp |
| Is the projector's panel on the screen's bus? | *inferred*: the firmware drives one panel ([screen](camera/screen.md#the-projector)) | Owner: does the projection show the screen's picture, does the screen stay lit, and is there text the right way round on the wall? Bench: compare the two connectors contact by contact with a meter; the same signals but one mean a shared bus and two chip selects |
| How long does the watchdog leave, for each period? | [clocks-power](soc/clocks-power.md#watchdog) | Word: read `0xD0000028`. RAM: with interrupts off, loop without feeding it and time the restart; then again with bit 15 clear |

## Chip

| Question | What is known | Test |
|---|---|---|
| Is the CPU at 144 MHz? | *run* | Word: read `0xD000005C`. RAM: count a loop against timer 3 |
| How many cycles does an instruction take, with and without the cache? | the emulator takes 2 | RAM: the same loop, cache on, off, and through `0xA0000000` |
| Must the cache be written back before DMA? | *inferred* | RAM: write, start a memory DMA, compare, with and without writing back |
| What replaces the BootROM by the SDRAM at address 0? | a *guess* | RAM: read `0xD0200000` to `+3FC` and `0xC0000100` to `+17C`; then look in the BootROM for the write |
| Are timer sources 2 and 3 at the *SDK*'s rates? What does source B do? Are the counters 16 or 32 bits wide? | [timers](soc/timers.md) | RAM: a free timer (5 to 7) against timer 3, for each value |
| Does starting a timer load its preload? | a *guess* | RAM: set the count and the preload apart, start, read at once |
| Do the time bases work as described? | *read* | RAM: start one with its interrupt off, watch bit 15 |
| Which IRQ wins when several wait? | the emulator: the lowest | RAM: mask all, raise two timers' flags, read `0xD0100028` |
| Sources of IRQs `0x27` and `0x2F` | [interrupts](soc/interrupts.md) | RAM: mask all, read the pending number while each part is used |
| Can the flash controller take its data from the on-chip RAM? | [bootrom.md](../bootrom.md#writing-the-flash) | The trial described there; **it writes the flash, so only with the owner's go-ahead** |
| Do DMA channels 4 to 7 exist? | code for them; the data sheet says four | RAM: a small copy in memory on channel 4 |
| Are +8, +C and +10 of a port what the *SDK* says? What does each attribute give? | [gpio](soc/gpio.md) | RAM and bench: on a pin that goes nowhere (to be found first), the eight settings, with a meter and a 10 kΩ resistor to each supply |
| Which pins are the startup straps? | `IOA0` to `IOA7`, *inferred* | Bench: one data line of the screen pulled high through a resistor at power-up; look for `1b3f:8006` |
| Layout of the real-time clock and its control bits | [clocks-power](soc/clocks-power.md#real-time-clock) | Word: read `0xC0040000`, `+4`, `+8`, twice, 70 s apart |
| Do the power unit's registers survive a power-off? Without the battery? | *inferred* | RAM: read the signature after each |
| What do bits 1 and 2 of `0xD0000068` mean? | power inputs, *inferred* | Word: read it with the power button held and not. USB off: a program that keeps the reading in RAM |
| What are `0xC0150000`'s words? | the BootROM reads three | Word: read +4, +8, +C |
| What are `0xD0800000` and `0xD0F00000`? | written by the firmware | Code first: the routines that write them. Then the camera, with the sensor on |
| Does the image converter turn the picture, and what are its modes? | *inferred* | RAM: a small picture converted in each of the modes 0 to 6 |

## Camera

| Question | What is known | Test |
|---|---|---|
| Is external line 0 the panel's tearing-effect output, and at what rate? | the emulator: 60 Hz, a *guess* | RAM: count its flag in `0xD0100020` for a second |
| How long does a picture take to send? | 91 a second with our drawing included | RAM: time bit 0 of `0xD05002C0` with no drawing |
| Is the pad `TX` the chip's serial output, at 115200 bauds? | [uart](soc/uart.md) | Bench: oscilloscope on the pad at power-up |
| Which sensor is it? | perhaps H63P, I2C `80` | RAM: read its registers over I2C; then compare with a data sheet |
| Flash ID | the data sheet's | RAM: command `9F` through the firmware's routine |
| Which voltage does each battery step stand for? | [keys](camera/keys.md#battery) | Bench: meter on the battery while the ADC is read, at several charges |
| Which circuit is each converter on the board? | markings only | Bench: follow the traces, measure the outputs |
