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
| Is there tearing on the screen, and in the projection, when pictures start on the refresh? | [display](soc/display.md#timing), [screen](camera/screen.md#the-projector) | RAM: [tear.py](../../tools/tear.py), a horizontal bar that moves up and down, sent on each refresh, without waiting, and 3 ms late. The panel's lines are vertical on the screen as held, so a tear would be a vertical break in the bar; the owner looks |

## Chip

| Question | What is known | Test |
|---|---|---|
| Does code copied to other addresses through the cache run right at once? | [clocks-power](soc/clocks-power.md#cache): it writes through, so it should (*inferred*) | [run_app.py](../../tools/run_app.py) with a small app, several times |
| Does our first stage work, and how long does it take? How fast is the flash read through its window by the processor? | [boot](../../sdk/boot/src/main.rs): *run* only; the emulator does not model the flash's speed | RAM: `sdk/image.py rehearse`, then [run_app.py](../../tools/run_app.py): the stock firmware must start, with the projector's key held too. No sound may be heard ([why](soc/audio.md#output)). Time from the start to the picture, against a normal start |
| Does the BootROM's USB mode work when a program calls it, with the SDRAM at 0? | *run*: yes, with the watchdog off | RAM: the same with a CRC that is wrong; look for `1b3f:8006`, then `write_flash.py` without `--write` |
| Does a line fill take an invalid way first, or the way after the last used one even then? Do writes that hit, line fills and the fetches of the two instructions ahead count as a use? | [clocks-power](soc/clocks-power.md#cache): not determined; the others *inferred* from what stays in the cache | RAM: [replace](examples.md#replace-which-way-a-line-fill-replaces), written and run in the emulator. Argument 0: 16 16 0 16 an invalid way first, 16 0 0 16 the way after; 1: 16 0 16 16 writes count; 2: 16 0 0 16 line fills count; 3: 8 0 fetches ahead count |
| Why do the tags of invalid lines read `0x7FE`? Do the two counters count writes, and accesses past the cache? | [clocks-power](soc/clocks-power.md#cache): `0x7FE` is the page of the program that asked | RAM: read the tags of a whole way, twice, with the program at another page; the counters around 16 writes, then 16 reads through `0xA0000000` |
| What do writes to registers and to the internal RAM cost, reads of the other peripherals (`0xD0000000`), a fetch from the internal RAM, a line fill from the flash? How many writes does the write buffer take? | [clocks-power](soc/clocks-power.md#cache): reads of a timer and of the internal RAM, 8 cycles | RAM: [cost](examples.md#cost-of-an-access) with these accesses; stores with nothing between them. Then give the emulator the ARM7TDMI's cycles for each instruction, instead of 2 |
| Is the flash at `0x30000000` cached? What does the lockdown command do? | *guesses* | RAM: the time of a second read of the same word, against the first; then lock a line, read ten others of its set, and see if it is still there |
| Does write back work as described? | bit 2 of `R_CACHE_CTRL`: *SDK* | RAM, with interrupts off and all put back: set it, write a word, read it through `0xA0000000` before and after the command 2 on its range |
| What replaces the BootROM by the SDRAM at address 0? | a *guess* | RAM: read `0xD0200000` to `+0x3FC` and `0xC0000100` to `+0x17C`; then look in the BootROM for the write |
| Does our own code get sound from the microphone? Are the samples signed, what does the gain do, does the DMA go on to the second buffer by itself? | [audio](soc/audio.md#microphone): *read* | RAM: the app `check` of the [SDK](../../sdk/README.md) |
| Do interrupts of the free timers 5 to 7 reach our own code? Do several bytes in one I2C transfer, and a repeated start, work? | [timers](soc/timers.md), [i2c](soc/i2c.md): *read* and *run*; the repeated start is untried | RAM: the app `check` of the [SDK](../../sdk/README.md); then a read of three registers at once, and a start without a stop before it |
| What does timer source B do? Does the count go beyond 16 bits? | [timers](soc/timers.md) | RAM: a free timer (5 to 7) against timer 3, for each value of source B; then a preload of `0xFFF0`, to see whether it overflows at `0x10000` |
| Do the time bases work as described? | *read* | RAM: start one with its interrupt off, watch bit 15 |
| Does the board have the card's other three data wires, on `IOC13` to `IOC15`? | the stock firmware uses one ([sd](soc/sd.md)); `IOC13` is perhaps an output of the screen | Bench first: continuity from the socket's contacts 1, 8 and 9 to the chip's pins 19 to 21. Not by trying: the card would drive `IOC13` too |
| Does our card driver work after the stock firmware, and at 36 MHz? | [sd](soc/sd.md): it follows the stock firmware, *run* only | RAM: an app that reads the first MiB twice, compares, and prints clock and speed |
| Does our flash driver read the ID and the unique number, and does the window at `0xB0000000` still work after it? | [spi-flash](soc/spi-flash.md): it follows the stock firmware, *run* only | RAM: the app [flash](../../sdk/test-apps/src/bin/flash.rs), which only reads; compare with the numbers on [its page](camera/flash.md) |
| Does one app start another, and does it come back? | *Run* only: [exec.rs](../../sdk/h92/src/exec.rs) switches the cache off, copies the program to address 0, forgets the cache's lines and jumps | RAM: the [launcher](../../sdk/README.md#the-launcher) with two apps on a card; each ended by returning, by a panic, by the power key |
| Does the SDK's `Writer` erase and program the flash from an app? Is the window right just after, with and without forgetting the cache? | [spi-flash](soc/spi-flash.md): the steps were *seen* to work from the BootROM and in disk mode; the driver is *run* only | RAM, **with the owner's go-ahead for this write**: [flash-write-test](../../sdk/flash-write-test/src/main.rs) uses the blank sector `0x7FC000` alone, asks for OK first, and leaves it blank |
| What does the window at `0xB0000000` read while the chip erases? | the emulator: `0xFF`, a *guess* | RAM, in the same trial: read a word of the window during the erase |
| Which IRQ wins when several wait? | the emulator: the lowest | RAM: mask all, raise two timers' flags, read `0xD0100028` |
| Source of IRQ `0x27` | [interrupts](soc/interrupts.md) | RAM: mask all, read the pending number while each part is used |
| Are +0x8, +0xC and +0x10 of a port what the *SDK* says? What does each attribute give? | [gpio](soc/gpio.md) | RAM and bench: on a pin that goes nowhere (to be found first), the eight settings, with a meter and a 10 kΩ resistor to each supply |
| Which pins are the startup straps? | `IOA0` to `IOA7`, *inferred* | Bench: one data line of the screen pulled high through a resistor at power-up; look for `1b3f:8006` |
| Which bits of `R_RTC_CTRL` run the real-time clock? Does writing the time start a new second? | the stock firmware sets 15 and 9; the emulator needs 15 only, and keeps the second, both *guesses* ([clocks-power](soc/clocks-power.md#real-time-clock)) | RAM: with the time saved, clear one bit at a time and watch the seconds; write the seconds and time the next change against timer 3; then put the time back |
| Does our own code read and set the clock of the power unit? Are its six bytes held together while they are read? | [clocks-power](soc/clocks-power.md#power-unit): *read* and *run* | RAM: the app `check` of the [SDK](../../sdk/README.md) reads it only; then the example `clock`, which can set it |
| How do the bits of `R_EXTRTC_INT_STATUS` clear, and does an alarm already past ring? | a 0 clears, a 1 leaves it; it does not ring: *guesses* | RAM: with IRQ `0x23` masked, set an alarm 2 s ahead, write 1 then 0 to the bit; then an alarm 2 s ago |
| Is the codec's description right? Does it add the end marker? | [jpeg](soc/jpeg.md): *read*, and a *guess* | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs), which decompresses a file and compresses on `CODEC1`; then RAM: compress a small picture on `CODEC1`, look at the last bytes, and decompress it again |
| How do the scalers interpolate? Does Cb come before Cr in packed 4:2:0? | [scaler](soc/scaler.md): *guesses* | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs) for RGB565 as input, and for the colours of 4:2:0; then RAM: scale a small picture of known pixels on `SCALER1`, in each format and with both outputs |
| Does the alarm switch the camera on? Does it keep to its weekdays, and ring again the next day? | the stock firmware's code says no to all three ([notes](../notes/firmware.md#switching-off-and-on), [emulator](../../emulator/README.md#date-and-time)) | Owner: in Tool, Alarm clock, set an alarm two minutes ahead for today, switch off, wait; then one for another weekday, camera on; then leave it on until the same time the next day |
| Does the power key restart a camera that was switched off on its charger, when the charger came while it was on? | yes when it was off as the charger came (*seen*, [notes](../notes/firmware.md#switching-off-and-on)); in the other case the emulator says no: another task still feeds the watchdog every 0.3 s, so it depends on the period | Owner: camera on, plug in the charger, switch off, press the key for a second |
| Do all the registers of the power unit survive a power-off? | its time does, and starts from 0 when the battery has been unplugged (*seen*, [clocks-power](soc/clocks-power.md#power-unit)) | RAM: read the signature after a power-off, and after the battery was unplugged |
| What do bits 1, 2 and 5 of `0xD0000068` mean? | a second power key (*SDK*), the charger (*inferred*), unknown; `0x24` with USB in, `0x25` with the power button held too | USB off: a program that keeps the reading in RAM |
| What is bit 15 of `R_SYSTEM_PLLEN`? | set on the camera, not in the emulator | Code first: who writes it. RAM: write it 0 and read it back, without a change of the other bits |
| Must the image converter's pictures start at a multiple of some number of bytes? | [display](soc/display.md#image-converter): all those tried start at a multiple of 64, and the SDK insists on it | RAM: [turn](examples.md#turn-a-picture-turned) with source and target moved by 2, 4, 8, 16 and 32 bytes |
| What do `0xC0150000`'s words mean? | [memory-map](soc/memory-map.md#peripherals): two are not 0 | Code first: what the BootROM does with them |
| How many pictures a second does the sensor give, and what do the image processor's other registers do? | [camera-input](soc/camera-input.md#exposure-and-white-balance): 25 *inferred* from the exposure table, 30 a *guess* of the emulator | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs) counts the pictures; or RAM, with the sensor on: count bit 4 of `0xD0800164` |
| Can the image sensor, the codec, the microphone and the card work at once, and how many 960 x 720 pictures a second does a video then get? | [camera-input](soc/camera-input.md), [jpeg](soc/jpeg.md): 30 *run* in the emulator, whose codec and card may be faster than the camera's | RAM: [our firmware](../../sdk/firmware/README.md) records a minute on the card. It prints the length and the sound samples lost; `ffprobe` tells the rate. Then its album plays the file: does it keep up? |
| Is there a floating-point co-processor, and which instructions does it take? | [overview](soc/overview.md): only the *data sheet* names one. The stock firmware has no code for it (*read*: what looks like co-processor instructions is scattered data), and the compiler settings of a project in the *SDK*, for the GPL327xx, say `-fpu None` | RAM: the SDK's [float_unit](../../sdk/h92/examples/float_unit.rs) reads the identity register of a VFP (`mrc p10, 7, r0, c0, c0, 0`) and the status of an FPA (`mrc p1, 1, r0, c0, c0, 0`), and shows the values or "undefined", which means that nothing answers |
| Is a new address of a scaler that follows the camera used from the next picture on, when it is written after the end of one? For how long after? | the stock firmware does so for the first output (*run*) ([scaler](soc/scaler.md)); the SDK for both | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs): it counts the pixels that were not written, and compares a photo with a live picture |
| Do the image processor and `SCALER1` give the whole picture, 1280 x 720? | the stock firmware takes 960 x 720 at most | The SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs), or the key Right in its [viewfinder](../../sdk/h92/examples/viewfinder.rs) |
| Which colour is each sum of the white balance's measurements, and do red and blue stand where we think in its gains? | [camera-input](soc/camera-input.md#exposure-and-white-balance): *inferred* | RAM, with the sensor on: a red sheet, then a blue one, before the lens, and read +0x468 to +0x480; then one gain doubled at a time, as the SDK's [check_pictures](../../sdk/h92/examples/check_pictures.rs) does |
| Do endpoints 8 to 11 work, and do they take data while endpoints 1 and 2 are in use? | [usb](soc/usb.md#endpoints): code that nothing calls; the queues of 8 and 9 answer | RAM: the SDK's `usb_serial` example, which receives on 9 and sends on 1; type into the port and look for the echo |
| Which requests does the USB controller answer without the program, and does the program see their set-up packets too? | [usb](soc/usb.md#what-the-controller-answers-by-itself): *inferred* from what the two programs leave out | RAM: a program that keeps every set-up packet and every flag of `rSTANDARD_REQ_IF`, read back over the serial port |
| What tells `SET_CONFIGURATION` 0 from 1? | bit 6 of `rUDC_STATUS` (*SDK*); neither program looks | The same program: select configuration 0 from the computer, read the register |
| Does a bulk pipe switch itself off after each packet? | *SDK* (name of a bit) | RAM: receive on endpoint 9, leave the packet for 100 ms while the computer sends more, count what is lost |
| Does the USB stall of endpoint 0 end by itself, and does `rUDC_STALL_CTRL` read back? | *inferred*; the emulator: yes, and it reads 0 (*guess*) | RAM: refuse a request, read the register, then ask for a descriptor |
| Does the computer see the disconnection when a program takes over from the stock firmware? | [usb](soc/usb.md#start-connect-disconnect): *read* | RAM: start any app of the SDK with the disk mounted; the disk must go, and the computer's log tell of it |
| Does the stock firmware start from a copy made in RAM by a program, without a reset of the chip? | *run*: [usb](soc/usb.md#restart-with-a-computer-on-the-cable). The emulator's peripherals may be more patient with a second start than the real ones | RAM: the `usb_serial` example; `stty -f /dev/cu.usbmodem... 1200` on the computer; the disk must come back, not the webcam ([why](soc/usb.md#webcam-or-disk)) |

## Camera

| Question | What is known | Test |
|---|---|---|
| Which parts of the panel's set-up are needed, and in which state is it at power-on? | [screen](camera/screen.md#the-panel): asleep, off and not inverted, a *guess* | RAM: `0x01`, then the stock table with one command less at a time, and a picture after each |
| Does the panel take a command while a picture is being sent? Is it black after `0x28`? | the emulator: no, and yes, both *guesses* | RAM: `0x21` 5 ms after a start, then `0x2C` and a picture; `0x28` for a second, with the light on |
| Does mode `0xC` of `R_TFT2_CTRL` send pictures without end, and set bit 19 for each? How is it stopped? | *SDK* (name); the emulator: yes, and by any other write, *guesses* | RAM: start it, count bit 19 of `R_PPU_IRQ_STATUS` for a second, then write `0x20D4` |
| Does the controller send commands itself, in modes `0x8` and `0xA`? | [display](soc/display.md): *read*, untried | RAM: `0x21` and `0x2C` that way |
| Is the pad `TX` the chip's serial output, at 115200 bauds? | [uart](soc/uart.md) | Bench: oscilloscope on the pad at power-up |
| Does the Frequency setting change anything? | the stock firmware's code says no ([notes](../notes/firmware.md#the-frequency-setting)) | Owner: in Video, film a lamp that flickers with the mains, once with each choice, and compare the bands |
| Which bits awaken the image sensor? | [board](camera/board.md#image-sensor): `0x2900`, `0x4800` and `0x19` in three registers, together (*seen*) | RAM, after a restart without opening Camera: the same with one bit less at a time; a restart after each success |
| Which voltage does each battery step stand for? | [keys](camera/keys.md#battery) | Bench: meter on the battery while the ADC is read, at several charges |
| What is the button behind the `Reset` hole wired to? | [board](camera/board.md#connectors): it switches the camera off with USB plugged in, and the clock runs on (*seen*) | Bench: follow its traces |
| Which circuit is each converter on the board? | markings only | Bench: follow the traces, measure the outputs |
