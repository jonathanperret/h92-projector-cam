# How the emulator models the hardware

For each page of the [hardware reference](../docs/hardware/README.md), what the emulator does and
leaves out. *Seen*, *read*, *run* and *inferred* mean [what they mean
there](../docs/hardware/README.md#how-far-to-trust-it). A *guess* is a value that the emulator
needs, with no evidence for it.

## [The board](../docs/hardware/camera/board.md)

The emulator models the buttons, battery, card, flash, screen, projector and
[sensor](../docs/hardware/soc/camera-input.md). The fan is not modelled.

## [Screen and projector](../docs/hardware/camera/screen.md)

The projector shows the same frame as the screen while `IOC6` is 1. The frame comes from the
framebuffer ([display](../docs/hardware/soc/display.md)). The panel accepts commands through the
pins, if `IOA0` to `IOA7` and `IOB1` to `IOB3` are GPIO outputs and `R_TFT2_CTRL` (`0xD05002C0`) is
0: `0x01`, `0x10`, `0x11`, `0x20`, `0x21`, `0x28`, `0x29`, `0x2A`, `0x2B`, `0x2C`, `0x36` and
`0x3A`, with the meanings of the NV3030B's datasheet. Frames are written to its memory only after
`0x2C`, with 16 bits per pixel, the full window and `0x36` at 0. It shows them once it is out of
sleep mode and on, else it is black: a program that omits the initialisation shows nothing. While
the [serial port](../docs/hardware/soc/uart.md) is enabled, commands and frames reach it with bit 7
of each byte at 1.

Sending the initialisation table again has no effect in the emulator, so the inverted colours
described [there](../docs/hardware/camera/screen.md#the-panel) do not occur: send `0x20` after an
initialisation.

*Guesses*: the panel's state at power-on (asleep, off, colours not inverted), and that `0x01` and a
reset of the chip restore that state; black while it is off; that a command sent during a frame
transfer is lost. The other commands (voltages, gamma curves, `0xB1`) and the delays after `0x11`
and `0x29` have no effect in the emulator, so an initialisation without them works there and may
fail on the camera.

## [Buttons and battery](../docs/hardware/camera/buttons.md)

Both are modelled. A button gives the value of that page, with no settling time, and two together
the value of the formula; the battery reads 512 unless told otherwise.

## [The flash chip](../docs/hardware/camera/flash.md)

The chip is modelled, with the IDs of one real chip; erase and program take no time unless a test
sets `timed`; then they take the typical times of that page, the chip ignores commands meanwhile,
and the window reads `0xFF` (a *guess*).

## [Start: BootROM and image header](../docs/hardware/soc/boot.md)

The BootROM runs from its reset vector, its USB download mode too, without the enumeration. The
straps read 0.

## [Clocks, watchdog, SDRAM, real-time clock, power](../docs/hardware/soc/clocks-power.md)

Unless both bits of [register 0x74](../docs/hardware/soc/clocks-power.md#register-0x74-the-screen)
are 1, the frames are blank (a *guess* for one bit alone).

The CPU clock is modelled, with 2 cycles per instruction (a *guess*); +0x3C reads 2 and bit 15 of
`R_SYSTEM_PLLEN` (+0x5C) reads as written, 1 at reset (*inferred*). The real-time clock and the
power unit count the time and raise their interrupts; the alarm of the first is not modelled, that
of the second is. *Guesses*: bit 15 of `R_RTC_CTRL` alone enables the real-time clock; the seconds
of both clocks change together; neither is ever busy; writing register `0x15` loads the counter, and
reading `0x30` latches the other five bytes; writing 0 clears a bit of `0x40` and 1 leaves it; an
alarm time already past does not trigger. **The alarm triggers at the exact count, unlike the
camera's**, whose rule is not known. The other registers of the power unit are plain storage, zeros
without a battery, so four read differently from the camera (*seen*): `0x03` 0 for 2, `0x60` `0x0F`
for `0x1F`, `0x66` `0xC7` for `0xFF`, `0x69` 0 for `0xC0`. They and the counter survive a power-off.
The camera goes off when bit 0 of +0x64 is cleared and neither the power button nor a charger
supplies it (*inferred*). An alarm switches it on if bits 1 and 2 of `0x50` are set, and then sets
both bits of `0x40`; with bit 1 alone it only sets its flag (*seen*). USB power does not switch it on
here, unlike the camera, where it did once (*seen*). The
watchdog is modelled, its lock too, with a timeout that doubles at each step from 0.5 s for 2 (a
*guess* but for the 0.5 s).

The cache is modelled for its contents: DMA, codecs, scalers, microphone and USB write the memory
only, so what was *seen* around DMA happens there too, and `h92emu` lists at its end the
instructions that read stale data. Its line fills replace as described
[there](../docs/hardware/soc/clocks-power.md#cache), an invalidated way keeps the page of the code
that issued the command, and write back and lockdown do what was *seen*. *Guesses*: the command on a
line leaves the same in the tags as the others; that and the one on a way invalidate locked lines
too; of several invalid ways the lowest is filled. The two counters and the write buffer are not
modelled.

For the [costs of an access](../docs/hardware/soc/clocks-power.md#cache), the table's last column is
added to the 2 cycles of the instruction: 17.6 for a line fill, 16.2 for a read or a fetch through
`0xA0000000`, 6 for a write there, 5 for each access to the on-chip RAM. The flash window has no
extra latency: a read costs nothing more, a line fill the same as one from the SDRAM. All
peripherals below `0xD0000000` cost the same as the timer's register, 5 for a read and 4 for a
write; those from there on 4 for both (*guesses*, but for the registers in the table). So a load
still takes 1 cycle too few, the multiplication of that table 3 too few, and a branch 1 too few.
Without a write buffer, more than 11 consecutive writes through the cache take less time than on the
camera.

**Rules for the way that a line fill replaces**, tried in the emulator with the same programs and
with [invalidate](../docs/hardware/examples.md#invalidate-see-what-dma-wrote):

| Rule | replace, argument 2 | Stale words of 4096 | Of 1024 |
|---|---|---|---|
| **Camera** (*seen*) | 16 0 16 16 | 3728 | 996 |
| **The way after the last used one**; hits are uses, and the line fill of a branch to the last word of a line | The same | 3728 | 992 to 1024 |
| The same, but the line fill of every fetch is a use; contradicted by `single` | The same | 3728 | 992 to 1024 |
| The same, but no line fill is a use | The same | 3752 | 996 to 1024 |
| The same, but every line fill is a use | 16 0 0 16 | 3728 | 992 to 1024 |
| The way without a use for longest, or a tree that pairs ways 0 and 2; only if their order is reset by an invalidation or a line fill of an invalid way | The same | 3728 | 1024 |
| The lowest way without a recent use | The same | 1384 to 2728 | 1024 |
| The way after the last used one of all sets | The same | 876 to 980 | 1012 to 1024 |

The range for 1024 words depends on what other code left in the cache before, which on the camera is
not known: 996 is within it, but not predicted.

## [Interrupts](../docs/hardware/soc/interrupts.md)

Lines 0 and 1 follow `IOC12` and `IOC13`, each with the selected edge, with the interrupt masked
too; line 2 never gets an edge. *Guesses*: the edge bit of line 0 works like that of line 1, and a
flag is set also while its line's enable bit is 0.

The controller is modelled, but for FIQ and the lines `0x1B`, `0x27`, `0x2F` and `0x30`. The highest
number has priority, on all lines. That everything is masked at reset is a *guess*.

## [Memory map](../docs/hardware/soc/memory-map.md)

The on-chip RAM has 64 KiB, a *guess*; the camera has 4. The SDRAM replaces the BootROM at address 0
at the write that starts the SDRAM controller, a *guess*.

The *Model* column says how much of each peripheral is modelled: *yes*, *part*, *no* (a write is
stored and read back), or *stub* (only what ends a polling loop):

| Base | Name | Model |
|---|---|---|
| `0xC0000000` | `GPIO` | part |
| `0xC0010000` | `SPIFC` | yes |
| `0xC0020000` | `TIMER` | yes |
| `0xC0030000` | `TIMEBASE` | part |
| `0xC0040000` | `RTC` | part |
| `0xC0050000` | `EXT_RTC` | yes |
| `0xC0070000` | `UART1` | part |
| `0xC0090000` | `SPI0` | part |
| `0xC00A0000` | `SPI1` | no |
| `0xC00B0000` | `I2C` | part |
| `0xC00D0000` | `ADC` | yes |
| `0xC00E0000` | `DAC` | part |
| `0xC0150000` | `FUSES` | no |
| `0xC0200000` | `MIC` | part |
| `0xC0240000` | `IMAGECONV` | part |
| `0xC0250000` | `SDC1` | no |
| `0xC0260000` | `SDC0` | yes |
| `0xD0000000` | `SYSTEM` | part |
| `0xD0100000` | `INT` | yes |
| `0xD0200000` | `MEM` | stub |
| `0xD0300000` | `DMA` | yes |
| `0xD0700000`, `0xD0400000` | `CODEC0`, `CODEC1` | part |
| `0xD0500000` | `PPU` | part |
| `0xD0800000` | `CDSP` | part |
| `0xD0F00000` | `MIPI` | part |
| `0xD1100000` | `USB` | part |
| `0xD1300000`, `0xD1400000` | `SCALER0`, `SCALER1` | part |

## [Pins](../docs/hardware/soc/gpio.md)

The registers store what is written, and nothing is connected to the pins but the flash's chip
select (`IOD0`), the [panel](../docs/hardware/camera/screen.md)'s eight data and three control pins,
the screen's backlight and the projector (`IOC5`, `IOC6`,
[board](../docs/hardware/camera/board.md#pins)), the two [TE
signals](../docs/hardware/soc/display.md#timing) (`IOC12`, `IOC13`) and the [serial
port](../docs/hardware/soc/uart.md)'s output (`IOA7`). The input level of a GPIO output is the one
it is set to, but 0 for `IOB0`, as on the camera
([seen](../docs/hardware/camera/screen.md#the-panel)); that of a floating pin is 0, a *guess*. The
straps read 0.

## [Timers](../docs/hardware/soc/timers.md)

The timers are modelled with sources A 0 to 5 and all of source B but 7, with which they do not
count; the time bases too, with their interrupts, but for setting 0 of A and `R_TIMEBASE_RESET`. The
slow clocks and the time bases come from one divider that never stops (*inferred*), and A is enabled
from reset (*inferred*). *Guesses*: an enabled time base is a square wave as source B, each wave is
at 0 in the first half of its period, and the count at a start with source A 5 comes 64 cycles
later.

## [DMA](../docs/hardware/soc/dma.md)

Channels 0 to 3 are modelled. A transfer completes at once, but for sound; sprite copies are not
modelled yet, and are done as plain ones. A channel stays enabled after a transfer with the card,
and writing its count then starts it at once, as
[on the camera](../docs/hardware/soc/dma.md#channel-left-enabled-after-a-transfer). A write to the
card on a channel left enabled by a read goes wrong in one of the ways listed there: see
[memory card](#memory-card).

## [ADC](../docs/hardware/soc/adc.md)

The ADC is modelled for input 0; conversions take no time.

## [Serial port](../docs/hardware/soc/uart.md)

Only transmission is modelled; what is sent is printed whether the port is enabled or not. While bit
12 of `CTRL` (+0x8) is 1 the port holds `IOA7` at 1: commands and frames reach the
[panel](../docs/hardware/camera/screen.md) with bit 7 of each byte set, and `R_IOA_I_DATA` shows it.
A program that replaces another without a reset finds the port as it was; a reset disables it.
*Guesses*: `R_FUNPOS0` and `R_FUNPOS1` have no effect, and the short low levels while a byte is sent
are not modelled.

## [I2C](../docs/hardware/soc/i2c.md)

A sensor at `0x80` stores what is written and reads it back; it has the camera's identification
registers, and answers once [woken up](../docs/hardware/camera/board.md#image-sensor). Transfers
take no time, a *guess*. The I2C raises interrupt line `0x28`.

## [Flash controller](../docs/hardware/soc/spi-flash.md)

Both controllers are modelled; reads through the window and transactions take no time, the chip's
own erase and program [can](../docs/hardware/camera/flash.md). With +0x30 in the on-chip RAM it
writes zeros, as the camera does.

## [Memory card](../docs/hardware/soc/sd.md)

The controller is modelled, with an SDHC card; commands take no time, but for one without a
response: 48 card clocks for the command, and the 64 that the SD specification allows a card to
begin its response. The emulator skips that time without running the polling loop. The command of a
write takes 112 card clocks, with bit 0 of the status at 1. Of the results of a write whose DMA
channel is still set for a read, only the first is modelled, 8 zero words and then the data one word
late, and it always occurs.

## [USB](../docs/hardware/soc/usb.md)

Control, bulk and interrupt endpoints are modelled, with their DMA, and a host that enumerates the
device and does transfers. The disk and the webcam of the stock firmware enumerate, and so does the
BootROM's disk, with the identifiers, sizes and strings *seen* on the camera, the scrambled serial
number `eEGENARPLUL-SSMC` included. The host rejects packet sizes that USB does not allow at the bus
speed. It sends 512 bytes every 12 microseconds at high speed, as *seen*; on endpoint 0 the next
packet, or a stalled one, comes after 1 (*guess*). Suspend by an idle bus and the
transceiver's registers are not modelled.

The stock webcam sends its JPEG frames on endpoint 5. The program's side is *read*; the packets are
*guesses*: their size follows the alternate setting of interface 1, and a header without data goes
when no full packet is ready. The times in the header are missing.

**Endpoint 7 differs from the camera**, which sends empty packets with the stock firmware's two
sequences (*seen*). In the emulator both send the data (*guess*), so a sound input that works here
does not work on the camera.

## [Display](../docs/hardware/soc/display.md)

The rotation engine does the seven modes for RGB565 and any size; with another format it writes
nothing. It takes the times of that page, in proportion to the number of pixels; those of modes 2,
4, 5 and 6 are *guesses*, 2.66 ms where width and height are exchanged and 1.94 ms elsewhere. The
camera was faster for a small image: 1792 to 2048 cycles for 32 x 16 pixels, up to 2554 in the
emulator. The whole image is written at the end, and nothing at all without bit 11 (*guesses*). The
frame sent is read from the framebuffer at `R_TV_FBI_ADDR` (+0x1E0), whole, when the transfer is
started in mode `0xD`, or in `0xC`, which sends frames continuously until the register is written
again. A frame takes 16.04 ms, as on the camera. It reaches the panel only if [the panel is
initialised](../docs/hardware/camera/screen.md#the-panel) and these are as the stock firmware leaves
them: `R_TFT2_V_PERIOD` `0xEF`, `R_TFT2_H_PERIOD` `0x13F`, `R_TFT2_LINE_RGB_ORDER` 0 and bit 13 of
`R_TFT2_CTRL` 1. The registers of the sync widths and starts, which the stock firmware also writes,
are ignored, and so is the speed: a program that omits them works in the emulator and may fail on
the camera. Modes `0x8` and `0xA` have no effect.

With `R_PPU_ENABLE` (+0x1FC) at 0, as at power-on (a *guess*), zeros are sent, and bit 19 of
`R_PPU_IRQ_STATUS` (+0x18C) is set as usual. Any other value sends the frame: one that is not the
stock firmware's `0x1000080` may not do so on the camera.

The screen refreshes at 47.9 Hz and the projector's panel at 45.1 Hz, two of the rates seen on the
camera, where they drift; [command `0xB1`](../docs/hardware/camera/screen.md#the-panel) does not
change them. `IOC12` and `IOC13` are at 1 for 1.9 ms after each refresh, also with panels that are
not initialised, a *guess*. Tearing is not modelled. A start during a frame transfer is ignored, the
random numbers have 15 bits, and an address without a register gives the value read just before, all
as on the camera.

*Guesses*: the whole frame is read at the start; mode `0xC` sets bit 19 after each frame; a write
does not change the value that an address without a register gives.

## [Sound](../docs/hardware/soc/audio.md)

The audio samples are consumed at timer 4's rate and played, with an amplitude proportional to the
volume register (a *guess*); the output's other registers are not modelled. The microphone gives a
tone of 1000 Hz at the correct sample rate. Without its samples the stock firmware waits 5 s at the
end of a video, and stays in an incompletely stopped state (*run*).

Checked there (*run*): an MP3 file with a tone of 440 Hz plays at 440 Hz, and its 12 s last 11.8 s;
a button's sound is 3286 samples, 0.2 s; the microphone's tone is 1000 Hz in the AVI file, and when
Album plays it.

## [Camera input](../docs/hardware/soc/camera-input.md)

The sensor gives frames of a test scene, a file or the computer's camera, 30 per second, a *guess*.
All flags of a frame are set together at its end, a *guess*. Of the image processor only the colour
matrix is modelled, and MIPI raises no interrupt; the input's colours are taken to be correct with
the normal matrix.

## [JPEG codecs](../docs/hardware/soc/jpeg.md)

Both directions are modelled; the stock firmware takes photos and videos with it. Not modelled:
encoding from slices, and bits 1:0 of `R_JPG_RESET`. *Guesses*: one pixel per CPU clock cycle; a
stop is immediate; images are upscaled with nearest-neighbour interpolation; the peripheral appends
the EOI marker, `0xFFD9`, and counts it: the stock firmware appends none (*read*), and its photos
are valid (*run*).

## [Scalers](../docs/hardware/soc/scaler.md)

The scalers are modelled. *Guesses*: they interpolate linearly; they output one pixel per CPU clock
cycle; colours use the full range, as in JPEG files; a buffer partly filled at the end of a frame
counts as full; the first addresses are latched at the start. With input from memory the scaler
pauses at each full buffer, and only the time of the lines up to there is counted; with input from
the image processor it does not pause.

**Sources.** Stock firmware: the DMA's next buffer `0x1AECC`; the end of a photo's data `0x6728`.
