# Camera input

From the image sensor to the pictures in memory: the sensor's settings go over [I2C](i2c.md), its
pictures come over MIPI CSI, through an image processor, to a [scaler](scaler.md), which writes them
to memory. The *SDK* has none of these blocks at these addresses, so the names are ours.

## MIPI input

`MIPI`, `0xD0F00000` (*read*, `0x1CBE4` to `0x1CEE0`). Interrupt line `0x30`. The same routines
know a second input, on line `0x1B`.

| Offset | Meaning |
|---|---|
| 0x0 | Bit 0 on |
| 0x14 | Size of the picture: height + 2, and width. The stock firmware gives 1280 x 720 |
| 0x40 | Interrupt enable. The stock firmware only ever writes 0 |
| 0x80 | Flags, write 1 to clear; `0x3F` clears them all |
| 0xC0 | Flags waiting, read by the handler |

**The stock firmware does not use the interrupt** (*read*). It lets line `0x30` through, but the
routine that sets a bit of +0x40 (`0x1CD04`) and the one that gives the handler something to call
(`0x1CCDC`) have no caller, and no word in the image points to them. The enable register stays 0 and
the handler's pointer, `0xBCB34`, too (*run*, in Camera and Video). The frames are counted with the
image processor's flags, below.

## Image processor

`CDSP`, `0xD0800000`: over 600 registers and tables. Interrupt line `0x2C`. Those that we know:

| Offset | Meaning | Known |
|---|---|---|
| 0xDC, 0xE4, 0xE0, 0xE8 | Part of the picture to use: first column, first line, width, height | *read* (`0x5223C`); *run* |
| 0xD8 | Bit 0 that part starts right of the first column, 1 below the first line; 0 all is used | *read* (`0x521F8`); *run* |
| 0x178, 0x304, 0x30C | Width of that part; height and width that come out, bits 27:16 and 11:0, twice. Before an app is open they have those of the whole picture | *run* |
| 0x208 | Width that comes out; bit 12 too when an app is open | *run* |
| 0x11C to 0x12C | Colour matrix, 3 x 3, by rows; two numbers in each word, bits 9:0 and 21:12, signed, 64 stands for 1 | *read* (`0x52014`); *run* |
| 0x158 | Interrupt enable, bits of +0x164 | *read* |
| 0x164 | Flags, write 1 to clear: 4 counts pictures; 1, 2 and 7 measurements of the picture are ready; 3 an error | *read* (`0x50898`, `0x31EA0`, `0x34840`) |
| 0x248 | 0 a flag of +0x164 is up, 1 one of +0x67C | *read* |
| 0x67C, 0x680 | Second group of flags, and its enable: 0 is counted too | *read* (`0x34890`) |

The normal matrix, at `0xA52D8`, has the rows 91, −25, −2; −11, 91, −16; 0, −62, 125 (*read*). The
Camera app's colour effects are other matrices, listed at `0x2EDD8`; its other effects are drawn by
the CPU (*run*).

## Pictures in the stock firmware

- **Preview** (*run*): the image processor takes the middle of the picture, 960 x 720 (+0xDC and
  +0xE4 its place, +0xE0 and +0xE8 its size, +0xD8 on), and `SCALER1` takes its output (`+0xC8` =
  `0x2181`) and makes it smaller. In Camera the frame is packed 4:2:0, 480 pixels wide, and
  `SCALER0`, from memory, gives the RGB565 picture on the screen. In Video it is RGB565, 320 x 240,
  at once.
- **Photo** (*run*): the frame, 1152 x 864 after enlargement, or up to 8000 x 6000 from 640 x 480,
  goes through the JPEG codec in strips of 32 lines. Each strip is compressed on its own; the
  stock firmware writes a restart marker over the last byte of its end marker (*read*, `0x7BF10`). A
  thumbnail follows the picture in the file.
- **Video** (*run*): 960 x 720 at 30 pictures a second, which the codec enlarges to 1440 x 1080 for
  "1080P". The scaler's second output gives strips of 32 lines, used in turn, and the codec
  compresses each before its buffer is needed again. The file is an AVI with Motion JPEG and 16-bit
  sound, 16000 samples a second. Video records only with 400 MiB free on the card (*read*,
  `0x21A8C`).

**In the emulator**: pictures of a test scene, a file or the computer's camera, 30 a second, a
*guess*. All flags of a picture come together at its end, a *guess*. Of the image processor's work
only the colour matrix is modelled, and MIPI raises no interrupt; the pictures are taken to be right
with the normal one.

## The start, in order

The stock firmware does this on its way to the home menu, not when Camera opens; an app only changes
the part of the picture taken and the scalers (*run*).
[camera_writes.py](../../../tools/camera_writes.py) takes the 500 or so writes from a run in the
emulator and makes [a table for the SDK](../../../sdk/h92/src/sensor/stock.rs) of them; with
`--print` it lists them with their places in the stock firmware. It tells the bits that the code
sets from those it keeps from a read, by running again with other values read.

1. Clocks: `R_SYSTEM_CLK_CTRL0` = `0x7FFF`, bit 11 of `0xD00000E0`, bit 3 of `0xD000001C`, `0x11` in
   bits 4:0 of `R_SYSTEM_MIPI_CTRL`.
2. The image processor: reset (+0x17C = 1, 0), its output addresses to "none", interrupts off.
   MIPI off.
3. The sensor's clock and input ([board](../camera/board.md#image-sensor)).
4. The image processor's settings and tables. +0x0 opens a page of tables (`0xE0E`, `0x202`,
   `0x101`, `0x1D1D`, `0x1C1C`, `0x1919`, `0x1A1A`), whose words are then at +0x800, for the last
   two at +0xC00 too; 0 closes it.
5. Two buffers of `0x400` bytes for measurements, at +0x418 and +0x41C; interrupts on; MIPI on.
6. 20 ms later, the sensor's own settings over [I2C](i2c.md); then the exposure; then 2 in bits 5:4
   of +0x228.
7. After the first pictures, noise, edges and colour for the exposure (`0x2F9E0`): +0xEC, +0x10C,
   +0x160, +0x184 to +0x190, +0x28C, +0x290, +0x2F0.

## Exposure and white balance

All *read* in the tasks `0x303A0` to `0x30590` and `0x30100` to `0x30990`, and *run* but for the
light, which the emulator's scene does not change.

**Measurements of the brightness.** The image processor fills the buffers at +0x418 and +0x41C in
turn: the one to read is the first if bit 15 of +0x408 is set, else the second (`0x52B8C`).
Each has 64 groups of four words, for 8 x 8 windows; the first word is the sum of the
luminance. The mean of all of them is compared with a target.

**The sensor's exposure** is in lines, registers `0x01` (low) and `0x02` (high), and its gain in
register `0x00`: bits 6:4 how many times it is doubled, 3:0 sixteenths added to 1. They change
together: the registers `0xC0` to `0xC5` take pairs of a register and a value, and `0x80` in
`0x1F` makes the sensor use them.

The table at `0xA5354`, for mains of 50 Hz (`0xA5F78`: 60 Hz), has steps of about 3.5 %, each of
three words: lines, gain times 16, and 64. First the lines grow to 188; then they are 188, 376, 564
and 752, and the gain fills the steps between, up to 12.5. So 188 lines are 10 ms, a period of the
light of a lamp on 50 Hz, and a picture of about 750 lines 40 ms: **25 pictures a second**
(*inferred*).

**White balance.** Gains, bits 8:0, 64 stands for 1: +0xC0 red (at first `0xE6`), +0xC4 and +0xCC
green (64), +0xC8 blue (`0xD2`); +0xD4 all colours. The measurements are of three groups of pixels,
by brightness: how many at +0x468, +0x484 and +0x4A0, each followed by three sums of 64 bits, low
word first, of red, green and blue; the order of the colours is *inferred*. The limits between the
groups are at +0x1A4 to +0x1BC.

**Sources.** Stock firmware: `0x1CBE4` to `0x1CEE0`, `0x50898`, `0x52014`, `0x31EA0` to `0x32384`,
`0x34840`, `0x34890`, `0x79124`, `0x7A348`, `0x7BC80`.
