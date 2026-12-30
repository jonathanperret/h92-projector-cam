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

What a game needs first ([coverage](coverage.md#what-an-app-needs)).

| Question | What is known | Test |
|---|---|---|
| Do the values of the keys move with the battery? | [keys](camera/keys.md#two-keys-at-once): measured on USB only | RAM: each key held once with the battery low, [key_pairs.py](../../tools/key_pairs.py) for the pairs |
| Which pin feeds external line 2? | It stayed silent while `IOC12` and `IOC13` changed ([interrupts](soc/interrupts.md#external-lines)) | No safe test known: drive no pin whose use is unknown |
| Why did the screen go dim, and both refresh rates fall by some 4 Hz for several minutes, after `0xB1` with small values? | [screen](camera/screen.md#the-panel). It was not the light: `IOC5` was at 1, and with the light off the picture cannot be seen at all. A log of 5 minutes without any command did not show it again | With the owner there: the supply voltage of the panels on an oscilloscope, during the same commands |

## Chip

| Question | What is known | Test |
|---|---|---|
| Is the line fill of a fetch a use of the way, when that of a read is not? | [clocks-power](soc/clocks-power.md#cache): *inferred* from 24 of 4096 words | RAM: [single](examples.md#the-cache-what-is-still-open), written, not yet run: 8 0 0 8 it is; 8 0 8 8 it is not |
| Why do the tags of invalid lines read `0x7FE`? Do the two counters count writes, and accesses past the cache? | [clocks-power](soc/clocks-power.md#cache): `0x7FE` is the page of the program that asked | RAM: [tags and counters](examples.md#the-cache-what-is-still-open), written, not yet run |
| What do writes to registers and to the internal RAM cost, reads of the other peripherals (`0xD0000000`), a fetch from the internal RAM, a line fill from the flash? How many writes does the write buffer take? | [clocks-power](soc/clocks-power.md#cache): reads of a timer and of the internal RAM, 8 cycles | RAM: [cost2, buffer, window](examples.md#the-cache-what-is-still-open), and with the owner there sram and flashcache; written, not yet run. Then give the emulator the ARM7TDMI's cycles for each instruction, instead of 2 |
| Is the flash at `0x30000000` cached? What does the lockdown command do? | *guesses* | RAM, with the owner there: [flashcache, then lock](examples.md#the-cache-what-is-still-open), written, not yet run. No code read the flash there with the CPU (the BootROM copies from it by DMA, the stock firmware uses commands), and nothing read says how a line is unlocked |
| Does write back work as described? | bit 2 of `R_CACHE_CTRL`: *SDK* | RAM, with the owner there: [writeback](examples.md#the-cache-what-is-still-open), written, not yet run. The stock firmware has code to turn it on and off (`0x1827C`, `0x181E8`) and never calls it on |
| What replaces the BootROM by the SDRAM at address 0? | a *guess*. No write is made for it openly: the BootROM prints `Remap = `, stops a DMA channel and a timer, and jumps (*read*, `0x3360`, `0x46BC`). So it may come with one of its writes to the SDRAM's controller (*inferred*) | In download mode, with the owner there: read address `0x20` again after each step of the SDRAM's set-up |
| What does timer source B do? Does the count go beyond 16 bits? | [timers](soc/timers.md) | RAM, written: [timers](examples.md#timers-source-b-width-time-bases-which-irq). A free timer (5 to 7) against timer 3, for each value of source B; then a preload of `0xFFF0`, to see whether it overflows at `0x10000` |
| Do the time bases work as described? | *read* | RAM, written: the same. Start one with its interrupt off, watch bit 15 |
| Which IRQ wins when several wait? | the emulator: the lowest | RAM, written, with the owner beside the camera: `examples.py --owner-there irqs`. With the CPU's interrupts off, raise two timers' flags, read `0xD0100028` |
| Which pins are the eight inputs of IRQ `0x27`? | [interrupts](soc/interrupts.md#lines): probably a key change | RAM: with `0x27` masked, enable them in `0xD0100024`, read `R_KEYCH` while the owner presses keys, and put it back |
| Are +0x8, +0xC and +0x10 of a port what the *SDK* says? What does each attribute give? | [gpio](soc/gpio.md) | RAM and bench: on a pin that goes nowhere (to be found first), the eight settings, with a meter and a 10 kΩ resistor to each supply |
| Which pins are the startup straps? | `IOA0` to `IOA7`, *inferred* | Bench: one data line of the screen pulled high through a resistor at power-up; look for `1b3f:8006` |
| Which bits of `R_RTC_CTRL` run the real-time clock? Does writing the time start a new second? | the stock firmware sets 15 and 9; the emulator needs 15 only, and keeps the second, both *guesses* ([clocks-power](soc/clocks-power.md#real-time-clock)) | RAM: [rtcbits](examples.md#rtcbits-what-runs-the-real-time-clock), not run yet |
| How do the bits of `R_EXTRTC_INT_STATUS` clear, and does an alarm already past ring? | a 0 clears, a 1 leaves it; it does not ring: *guesses*. The stock firmware's handler writes 0 (*read*, `0x13F80`) | RAM, written, with the owner beside the camera: [alarmflags](examples.md#alarmflags-the-alarms-flag). With IRQ `0x23` masked, an alarm 0.25 s ahead, 1 then 0 written to the bit; then an alarm 2 s ago. Nothing read shows that an alarm leaves a running camera on, and the stock firmware reaches the power unit in several steps, from places that share no lock (`0x13BF4`, `0x13E34`; `0x13F44` and `0x64684` take none, *read*) |
| Is the codec's description right? Does it add the end marker? | [jpeg](soc/jpeg.md): *read*, and a *guess* | RAM: compress a small picture on `CODEC1`, look at the last bytes, and decompress it again |
| How do the scalers interpolate? Does Cb come before Cr in packed 4:2:0? | [scaler](soc/scaler.md): *guesses* | RAM: scale a small picture of known pixels on `SCALER1`, in each format and with both outputs |
| Does the alarm switch the camera on? Does it keep to its weekdays, and ring again the next day? | the stock firmware's code says no to all three ([notes](../notes/firmware.md#switching-off-and-on), [emulator](../../emulator/README.md#date-and-time)) | Owner: in Tool, Alarm clock, set an alarm two minutes ahead for today, switch off, wait; then one for another weekday, camera on; then leave it on until the same time the next day |
| Does the power key restart a camera that was switched off on its charger, when the charger came while it was on? | yes when it was off as the charger came (*seen*, [notes](../notes/firmware.md#switching-off-and-on)); in the other case the emulator says no: another task still feeds the watchdog every 0.3 s, so it depends on the period | Owner: camera on, plug in the charger, switch off, press the key for a second |
| Do all the registers of the power unit survive a power-off? | its time does, and starts from 0 when the battery has been unplugged (*seen*, [clocks-power](soc/clocks-power.md#power-unit)) | RAM, written: [extrtc](examples.md#extrtc-the-power-units-registers) with `--save`, then with `--compare` after a power-off, and, with the owner there, after the battery was unplugged. The signature alone does not tell: the BootROM writes it again when it is lost (*read*, `0x3860`) |
| What do bits 1, 2 and 5 of `0xD0000068` mean? | a second power key (*SDK*), the charger (*inferred*), unknown; `0x24` with USB in, `0x25` with the power button held too | USB off: a program that keeps the reading in RAM |
| What is bit 15 of `R_SYSTEM_PLLEN`? | set on the camera, not in the emulator. All writers found keep it, and none looks at it (*read*): so a status, or 1 at reset (*inferred*) | RAM, written, with the owner beside the camera, as this register sets the CPU's clock: [pllen](examples.md#pllen-bit-15-of-r_system_pllen). Write it 0 and read it back, without a change of the other bits |
| Which trimming does each bit of `0xC0150000` hold? | [memory-map](soc/memory-map.md#peripherals): where the BootROM copies them | RAM, written: [extrtc](examples.md#extrtc-the-power-units-registers). Read registers 8, 9, `0x63` and `0x64` of the power unit. If the copy was made, they end in `0x26`, 6, 0 and 1 |
| How many pictures a second does the sensor give, and what do the image processor's other registers do? | [camera-input](soc/camera-input.md): 30 is a *guess* | A video made by the camera; then RAM, with the sensor on: count bit 4 of `0xD0800164` |

## Camera

| Question | What is known | Test |
|---|---|---|
| Is the kept result of the flash chip's check 0, so that no sound is dropped? | `0xB39C4` and `0xB36C0` say that the check passes (*seen*), so it should be ([notes](../notes/firmware.md#what-a-failed-check-does), *inferred*) | Word: `0xB35BC`, with the stock firmware running |
| Is the pad `TX` the chip's serial output, at 115200 bauds? | [uart](soc/uart.md) | Bench: oscilloscope on the pad at power-up |
| Does the Frequency setting change anything? | the stock firmware's code says no ([notes](../notes/firmware.md#the-frequency-setting)) | Owner: in Video, film a lamp that flickers with the mains, once with each choice, and compare the bands |
| Which bits awaken the image sensor? | [board](camera/board.md#image-sensor): `0x2900`, `0x4800` and `0x19` in three registers, together (*seen*) | RAM, after a restart without opening Camera: the same with one bit less at a time; a restart after each success |
| Which voltage does each battery step stand for? | [keys](camera/keys.md#battery) | Bench: meter on the battery while the ADC is read, at several charges |
| What is the button behind the `Reset` hole wired to? | [board](camera/board.md#connectors): it switches the camera off with USB plugged in, and the clock runs on (*seen*) | Bench: follow its traces |
| Which circuit is each converter on the board? | markings only | Bench: follow the traces, measure the outputs |
