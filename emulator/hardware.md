# How the emulator models the hardware

For each page of the [hardware reference](../docs/hardware/README.md), what the emulator does and
leaves out. *Seen*, *read*, *run* and *inferred* mean
[what they mean there](../docs/hardware/README.md#how-far-to-trust-it). A *guess* is a value that
the emulator needs, with nothing behind it.

## [The board](../docs/hardware/camera/board.md)

Buttons, battery, card, flash, screen, projector and [sensor](../docs/hardware/soc/camera-input.md).
The fan is not modelled.

## [Screen and projector](../docs/hardware/camera/screen.md)

The projector shows the screen's picture while `IOC6` is 1. The picture comes from the frame buffer
([display](../docs/hardware/soc/display.md)). The panel takes commands through the pins, if `IOA0`
to `IOA7` and `IOB1` to `IOB3` are plain outputs and `R_TFT2_CTRL` is 0: `0x01`, `0x10`, `0x11`,
`0x20`, `0x21`, `0x28`, `0x29`, `0x2A`, `0x2B`, `0x2C`, `0x36` and `0x3A`, with the meanings of the
NV3030B's data sheet. Pictures get into its memory only after `0x2C`, with 16 bits a pixel, the
whole window and `0x36` at 0. It shows them once it is awake and on, else it is black: a program
that leaves the set-up out shows nothing. While the [serial port](../docs/hardware/soc/uart.md) is
on, commands and pictures get there with bit 7 of each byte at 1.

The set-up table sent again changes nothing there, so the inverted colours described
[there](../docs/hardware/camera/screen.md#the-panel) do not come: send `0x20` after a set-up.

*Guesses*: the panel's state at power-on (asleep, off, colours not inverted), and that `0x01` and a
reset of the chip bring that state back; black while it is off; that a command sent during a picture
is lost. The other commands (voltages, gamma curves, `0xB1`) and the waits after `0x11` and `0x29`
do nothing there, so a set-up without them works there and may fail on the camera.

## [Buttons and battery](../docs/hardware/camera/keys.md)

Modelled. A button reads the value of that page, at once, and two together the value of the formula;
the battery reads 512 unless told otherwise.

## [The flash chip](../docs/hardware/camera/flash.md)

Modelled, with the numbers of one real chip; erase and write take no time unless a test sets
`timed`; then they take the usual times of that page, the chip refuses commands meanwhile, and the
window reads `0xFF` (a *guess*).

## [Start: BootROM and image header](../docs/hardware/soc/boot.md)

The BootROM runs from its reset vector, its USB download mode too, with the enumeration skipped. The
straps read 0.

## [Clocks, watchdog, SDRAM, real-time clock, power](../docs/hardware/soc/clocks-power.md)

Without both bits the pictures are blank (a *guess* for one bit alone).

The clock is modelled, with 2 cycles for each instruction (a *guess*); +0x3C reads 2 and bit 15 of
+0x5C stays as written, 1 at reset (*inferred*). The real-time clock and the power unit keep the
time and raise their interrupts; the alarm of the first is not modelled, that of the second is.
*Guesses*: bit 15 of `R_RTC_CTRL` alone runs the real-time clock; both clocks change second
together; neither is ever busy; writing register `0x15` loads the counter, and reading `0x30` holds
the other five bytes; a 0 clears a bit of `0x40` and a 1 leaves it; an alarm already past does not
ring. **The alarm rings at the exact count, unlike the camera's**, whose rule is not known. The
other registers of the power unit are a memory, zeros without a battery, so four read otherwise than
on the camera (*seen*): `0x03` 0 for 2, `0x60` `0x0F` for `0x1F`, `0x66` `0xC7` for `0xFF`, `0x69` 0
for `0xC0`. They and the counter outlive a power-off. The camera goes off when bit 0 of +0x64 is
cleared and neither the power key nor a charger supplies it (*inferred*). An alarm switches it on if
bits 1 and 2 of `0x50` are set (*guess*). The watchdog is modelled, its lock too, with a period that
doubles at each step from 0.5 s for 2 (a *guess* but for the 0.5 s).

The cache is modelled for its contents: DMA, codecs, scalers, microphone and USB write the memory
only, so what was *seen* around DMA happens there too, and `h92emu` lists at its end the
instructions that read stale data. Its line fills replace as described
[there](../docs/hardware/soc/clocks-power.md#cache), an invalidated way keeps the page of the code
that gave the command, and write back and lockdown do what was *seen*. *Guesses*: the command on a
line leaves the same in the tags as the others; that and the one on a way take locked lines too; of
several invalid ways the lowest is filled. The two counters and the write buffer are not modelled.

For the [costs of an access](../docs/hardware/soc/clocks-power.md#cache), the table's last column is
added to the 2 cycles of the instruction: 17.6 for a line fill, 16.2 for a read or a fetch through
`0xA0000000`, 6 for a write there, 5 for each access to the internal RAM. The window on the flash is
not modelled as slow: a read costs nothing more, a line fill what one from the SDRAM does. All
peripherals below `0xD0000000` cost what the timer's register does, 5 for a read and 4 for a write;
those from there on 4 for both (*guesses*, but for the registers in the table). So a load still
takes 1 cycle too few, this multiplication 3 too few, and a branch 1 too few. Without a write
buffer, more than 11 writes in a row through the cache take less time than on the camera.

**Rules for the way that a line fill replaces**, tried in the emulator with the same programs and
with [invalidate](../docs/hardware/examples.md#invalidate-see-what-dma-wrote):

| Rule | replace, argument 2 | Stale words of 4096 | Of 1024 |
|---|---|---|---|
| **Camera** (*seen*) | 16 0 16 16 | 3728 | 996 |
| **The way after the last used one**; hits are uses, and the line fill of a branch to the last word of a line | The same | 3728 | 992 to 1024 |
| The same, but the line fill of every fetch is a use; against `single` | The same | 3728 | 992 to 1024 |
| The same, but no line fill is a use | The same | 3752 | 996 to 1024 |
| The same, but every line fill is a use | 16 0 0 16 | 3728 | 992 to 1024 |
| The way without a use for longest, or a tree that pairs ways 0 and 2; only if their order starts anew at an invalidation or a line fill of an invalid way | The same | 3728 | 1024 |
| The lowest way without a recent use | The same | 1384 to 2728 | 1024 |
| The way after the last used one of all sets | The same | 876 to 980 | 1012 to 1024 |

The range for 1024 words depends on what other code left in the cache before, which on the camera is
not known: 996 is within it, but not predicted.

## [Interrupts](../docs/hardware/soc/interrupts.md)

Lines 0 and 1 follow `IOC12` and `IOC13`, each with the edge asked for, with the interrupt masked
too; line 2 never gets an edge. *Guesses*: the edge bit of line 0 works like that of line 1, and a
flag comes also while its line's enable bit is 0.

Modelled, but for FIQ, `0x1B`, `0x27`, `0x2F` and `0x30`. The highest number wins, on all lines.
That everything is masked at reset is a *guess*.

## [Memory map](../docs/hardware/soc/memory-map.md)

The on-chip RAM has 64 KiB, a *guess*; the camera has 4. The SDRAM replaces the BootROM at address 0
at the write that starts the SDRAM controller, a *guess*.

*Yes*, *part*, *no* (a write is kept and read back), or *stub* (only what ends a wait):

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

The registers keep what is written, and nothing is connected to the pins but the flash's chip select
(`IOD0`), the [panel](../docs/hardware/camera/screen.md)'s eight data and three control pins, the
screen's light and the projector (`IOC5`, `IOC6`, [board](../docs/hardware/camera/board.md#pins)),
the two [refreshes](../docs/hardware/soc/display.md#timing) (`IOC12`, `IOC13`) and the
[serial port](../docs/hardware/soc/uart.md)'s output (`IOA7`). The input level of a plain output is
the one it is set to, but 0 for `IOB0`, as on the camera
([seen](../docs/hardware/camera/screen.md#the-panel)); that of a pin that nothing drives is 0, a
*guess*. The straps read 0.

## [Timers](../docs/hardware/soc/timers.md)

The timers are modelled with sources A 0 to 5 and all of source B but 7, with which they stand
still; the time bases too, with their interrupts, but for setting 0 of A and `R_TIMEBASE_RESET`. The
slow clocks and the time bases come from one divider that never stops (*inferred*), and A runs from
reset (*inferred*). *Guesses*: a time base that runs is a square wave as source B, each wave is at 0
in the first half of its period, and the count at a start with source A 5 comes 64 cycles later.

## [DMA](../docs/hardware/soc/dma.md)

Channels 0 to 3; a transfer is done at once, but for sound; copies of a sprite are not modelled yet,
and come out as plain ones. For the next buffer of a channel that is on, the stock firmware writes
source, target and count, in this order (*read*, `0x1AECC`); that the count starts it is a *guess*.

## [ADC](../docs/hardware/soc/adc.md)

Modelled, for input 0; conversions take no time.

## [Serial port](../docs/hardware/soc/uart.md)

Output only, printed whether the port is on or not. While bit 12 of `CTRL` is 1 the port holds
`IOA7` at 1: commands and pictures reach the [panel](../docs/hardware/camera/screen.md) with bit 7
of each byte set, and `R_IOA_I_DATA` shows it. A program that takes another's place finds the port
as it was; a reset switches it off. *Guesses*: `R_FUNPOS0` and `R_FUNPOS1` make no difference, and
the short times at 0 while a byte is sent are left out.

## [I2C](../docs/hardware/soc/i2c.md)

A sensor at `0x80` keeps what is written and gives it back; it has the camera's identification
registers, and answers once [awakened](../docs/hardware/camera/board.md#image-sensor). Transfers
take no time, a *guess*. Interrupt line `0x28`.

## [Flash controller](../docs/hardware/soc/spi-flash.md)

Both are modelled; reads through the window and transactions take no time, the chip's own work
[can](../docs/hardware/camera/flash.md). With +0x30 in the on-chip RAM it writes zeros, as the
camera does.

## [Memory card](../docs/hardware/soc/sd.md)

Modelled, with an SDHC card; commands take no time, but for one that nothing answers: 48 clocks of
the card for the command, and the 64 that the SD specification gives a card to begin its answer. The
emulator lets that time pass without running the polling loop. The command of a write takes 300
clocks (a *guess*), with bit 0 at 0: data that the DMA gives before that, after a read, come to the
card as described there.

## [USB](../docs/hardware/soc/usb.md)

Control, bulk and interrupt pipes, their DMA, and a computer that enumerates the device and does
transfers. The disk and the webcam of the stock firmware enumerate, and so does the BootROM's disk,
with the identifiers, sizes and strings *seen* on the camera, the jumbled serial number
`eEGENARPLUL-SSMC` included. The computer refuses packet sizes that USB does not allow at the speed
of the bus. It sends 512 bytes each 12 microseconds at high speed, as *seen*; on endpoint 0 the next
packet, or a refused one, comes after 1 (*guess*). Isochronous video, suspend by an idle bus and the
transceiver's registers are not modelled.

## [Display](../docs/hardware/soc/display.md)

The converter does the seven modes for RGB565 and any size; with another format it writes nothing.
It takes the times of that page, in proportion to the pixels; those of modes 2, 4, 5 and 6 are
*guesses*, 2.66 ms where width and height are exchanged and 1.94 ms elsewhere. The camera was faster
for a small picture: 1792 to 2048 cycles for 32 x 16 pixels, up to 2554 there. The picture is
written whole at the end, and nothing at all without bit 11 (*guesses*). The picture shown is read
from the frame buffer at +0x1E0, whole, when it is started in mode `0xD`, or in `0xC`, which sends
one after the other until the register is written again. A picture takes 16.04 ms, as on the camera.
It gets to the panel only if [the panel is set up](../docs/hardware/camera/screen.md#the-panel) and
these are as the stock firmware leaves them: `R_TFT2_V_PERIOD` `0xEF`, `R_TFT2_H_PERIOD` `0x13F`,
`R_TFT2_LINE_RGB_ORDER` 0 and bit 13 of `R_TFT2_CTRL` 1. The registers of the sync widths and
starts, which the stock firmware also writes, are not looked at, nor the speed: a program that
leaves them out works there and may fail on the camera. Modes `0x8` and `0xA` do nothing.

With `R_PPU_ENABLE` at 0, as at power-on (a *guess*), zeros are sent, and bit 19 of
`R_PPU_IRQ_STATUS` comes as usual. Any other value sends the picture: one that is not the stock
firmware's `0x1000080` may not do so on the camera.

The screen refreshes 47.9 times a second and the projector's panel 45.1 times, two of the rates seen
on the camera, where they move; [command `0xB1`](../docs/hardware/camera/screen.md#the-panel) does
not change them. `IOC12` and `IOC13` are at 1 for 1.9 ms after each refresh, also with panels that
are not set up, a *guess*. Tearing is not modelled. A start during a picture is ignored, the random
numbers have 15 bits, and an address without a register gives the value read just before, all as on
the camera.

*Guesses*: the picture is read whole at the start; mode `0xC` sets bit 19 after each picture; a
write does not change the value that an address without a register gives.

## [Sound](../docs/hardware/soc/audio.md)

The sound samples are taken at timer 4's pace and played, the louder the higher the volume register,
in proportion (a *guess*); the output's other registers are not modelled. The microphone gives a
tone of 1000 Hz at the right pace. Without its samples the stock firmware waits 5 s at the end of a
video, and stays in a half-stopped state (*run*).

Checked there (*run*): an MP3 file with a tone of 440 Hz plays at 440 Hz, and its 12 s last 11.8 s;
a button's sound is 3286 samples, 0.2 s; the microphone's tone is 1000 Hz in the AVI file, and when
Album plays it.

## [Camera input](../docs/hardware/soc/camera-input.md)

Pictures of a test scene, a file or the computer's camera, 30 a second, a *guess*. All flags of a
picture come together at its end, a *guess*. Of the image processor's work only the colour matrix is
modelled, and MIPI raises no interrupt; the pictures are taken to be right with the normal one.

## [JPEG codecs](../docs/hardware/soc/jpeg.md)

Both directions are modelled; the stock firmware takes photos and videos with it. Not modelled:
compressing pixels given in parts, and bits 1:0 of `R_JPG_RESET`. *Guesses*: one pixel per CPU clock
cycle; a stop is immediate; a picture is enlarged by taking the nearest pixel; the block adds the
end marker, `0xFFD9`, and counts it: the stock firmware adds none (*read*, `0x6728`), and its photos
come out right (*run*).

## [Picture scalers](../docs/hardware/soc/scaler.md)

Modelled. *Guesses*: linear interpolation; one output pixel per CPU clock cycle; colours use the
full range, as in JPEG files; a buffer filled in part at the end of a picture counts as full; the
first addresses are taken at the start. From memory the scaler waits at each full buffer, and is
charged only the time of the lines up to there; from the image processor it does not.
