# Camera input

From the image sensor to the frames in memory: the sensor is configured over [I2C](i2c.md), its
frames come over MIPI CSI, through an image processor, to a [scaler](scaler.md), which writes them
to memory. The *Generalplus SDK* has none of these peripherals at these addresses, so the names are
made up here.

## MIPI input

`MIPI`, `0xD0F00000` (*read*). Interrupt line `0x30`. The stock firmware's code also handles a second
MIPI input, on line `0x1B`.

| Offset | Meaning |
|---|---|
| 0x0 | Bit 0: 1 enables the MIPI input, 0 disables it |
| 0x14 | Frame size: height + 2, and width. The stock firmware gives 1280 x 720 |
| 0x40 | Interrupt enable: 1 in a bit enables its interrupt, 0 disables it. The stock firmware only ever writes 0 |
| 0x80 | Interrupt flags: write 1 to a bit to clear it; `0x3F` clears them all |
| 0xC0 | Pending flags, read by the handler |

**The stock firmware does not use the interrupt** (*read*). It enables line `0x30` in the interrupt
controller, but its routines that set a bit of +0x40 and that register a callback have no caller,
and no word in the image points to them. The enable register stays 0, and so does the callback's
pointer (*run*, in Camera and Video). The frames are counted with the image processor's flags,
below.

## Image processor

`CDSP`, `0xD0800000`: over 600 registers and tables. Interrupt line `0x2C`. Those known:

| Offset | Meaning | Known |
|---|---|---|
| 0xDC, 0xE4, 0xE0, 0xE8 | Crop window of the input: first column, first line, width, height | *read*; *run* |
| 0xD8 | Enables the crop. Bit 0: set if the window starts right of the first column. Bit 1: set if it starts below the first line. 0 in the whole register: no crop | *read*; *run* |
| 0x178, 0x304, 0x30C | +0x178: width of the crop window. +0x304 and +0x30C: output size, the same in both: height in bits 27:16, width in bits 11:0. Before an app is open they have those of the whole frame | *run* |
| 0x208 | Output width; bit 12 is also set when an app is open | *run* |
| 0x11C to 0x12C | Colour correction matrix, 3 x 3, in row order; two signed coefficients in each word, bits 9:0 and 21:12, 64 = 1.0 | *read*; *run* |
| 0x158 | Interrupt enable: 1 in a bit enables its interrupt, 0 disables it. Same bits as the flags in +0x164 | *read* |
| 0x164 | Interrupt flags: a bit reads 1 when its event has occurred; write 1 to it to clear it. Bits 1, 2 and 7: image statistics are ready. Bit 3: an error. Bit 4: the stock firmware counts frames with it | *read* |
| 0x248 | Bit 0: a flag of +0x164 is set. Bit 1: a flag of +0x67C is set | *read* |
| 0x67C, 0x680 | +0x67C: second group of interrupt flags; the stock firmware counts bit 0 too. +0x680: their interrupt enable, 1 enables, 0 disables | *read* |

The stock firmware's normal matrix has the rows 91, −25, −2; −11, 91, −16; 0, −62, 125 (*read*). The
Camera app's colour effects are other matrices; its other effects are drawn by the CPU (*run*).

## From the image processor to the screen

As the stock firmware does it (*run*): the image processor crops the centre of the frame, 960 x
720 (+0xDC and +0xE4 position, +0xE0 and +0xE8 size, +0xD8 enable), and `SCALER1` takes its output
(+0xC8 = `0x2181`) and downscales it. In Camera the frame is packed 4:2:0, 480 pixels wide, and
`SCALER0`, from memory, produces the RGB565 image for the screen. In Video `SCALER1` outputs RGB565,
320 x 240, directly.

Photos and videos go on from there to the [JPEG codec](jpeg.md), in slices of 32 lines. Their sizes
and files are the stock firmware's own choice: [notes](../../notes/firmware.md#photos-and-videos).

## Initialisation sequence

The stock firmware runs it before the home menu, not when Camera opens; an app only changes the crop
window and the scalers (*run*). It makes some 500 writes.

1. Clocks: `R_SYSTEM_CLK_CTRL0` = `0x7FFF`, bit 11 of `0xD00000E0`, bit 3 of `0xD000001C`, `0x11` in
   bits 4:0 of `R_SYSTEM_MIPI_CTRL`.
2. The image processor: reset (+0x17C = 1, 0), its output addresses to "none", interrupts disabled.
   MIPI disabled.
3. The sensor's clock and input ([board](../camera/board.md#image-sensor)).
4. The image processor's settings and tables. +0x0 selects a page of tables (`0xE0E`, `0x202`,
   `0x101`, `0x1D1D`, `0x1C1C`, `0x1919`, `0x1A1A`), which is then mapped at +0x800, for the last
   two at +0xC00 too; 0 deselects it.
5. Two buffers of `0x400` bytes for statistics, at +0x418 and +0x41C; interrupts enabled; MIPI
   enabled.
6. 20 ms later, the sensor's own settings over [I2C](i2c.md); then the exposure; then 2 in bits 5:4
   of +0x228.
7. After the first frames, noise reduction, edge enhancement and colour for the exposure: +0xEC,
   +0x10C, +0x160, +0x184 to +0x190, +0x28C, +0x290, +0x2F0.

## Exposure and white balance

All *read* in the tasks of the stock firmware, and *run* but for changes of the light.

**Luminance statistics.** The image processor fills the buffers at +0x418 and +0x41C alternately:
the one to read is the first if bit 15 of +0x408 is set, else the second. Each has 64 entries of
four words, for 8 x 8 windows; the first word is the sum of the luminance. The stock firmware
compares the mean of all windows with a target.

**The sensor's exposure** is in lines, registers `0x01` (low) and `0x02` (high), and its gain in
register `0x00`: (1 + bits 3:0 / 16) x 2^n, n being bits 6:4. Exposure and gain change
together: the registers `0xC0` to `0xC5` take pairs of a register and a value, and `0x80` in
`0x1F` makes the sensor use them.

The stock firmware's table for 50 Hz mains (it has another for 60 Hz) has steps of about 3.5 %, each
of three words: lines, gain times 16, and 64. The lines first increase to 188; then they are 188,
376, 564 and 752, and the gain covers the steps between, up to 12.5. So 188 lines are 10 ms, the
flicker period of a lamp on 50 Hz mains, and a frame of about 750 lines 40 ms: **25 frames per
second** (*inferred*).

**White balance.** Gains, bits 8:0, 64 = 1.0: +0xC0 red (at first `0xE6`), +0xC4 and +0xCC
green (64), +0xC8 blue (`0xD2`); +0xD4 all colours. The statistics cover three classes of pixels,
by luminance: the pixel count at +0x468, +0x484 and +0x4A0, each followed by three 64-bit sums, low
word first, of red, green and blue; the order of the colours is *inferred*. The thresholds between
the classes are at +0x1A4 to +0x1BC.

**Sources.** Stock firmware:

- MIPI input `0x1CBE4` to `0x1CEE0`: enable of an interrupt `0x1CD04`, callback `0x1CCDC`, its
  pointer `0xBCB34`.
- Image processor: crop window `0x5223C`, crop enable `0x521F8`, colour matrix `0x52014`, normal
  matrix `0xA52D8`, list of the effects' matrices `0x2EDD8`; flags `0x50898`, `0x31EA0` to
  `0x32384`, `0x34840`, second group `0x34890`; settings for the exposure `0x2F9E0`.
- Exposure and white balance: tasks `0x303A0` to `0x30590` and `0x30100` to `0x30990`, choice of the
  statistics buffer `0x52B8C`, exposure tables `0xA5354` (50 Hz) and `0xA5F78` (60 Hz).
- Others: `0x79124`, `0x7A348`, `0x7BC80`.
