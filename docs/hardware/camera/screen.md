# Screen and projector

## The panel

The firmware's settings name its controller, NV3030A (*read*). It is 240 x 320, mounted turned a
quarter, so the picture as held is 320 x 240. At start the firmware sets it up through the pins
themselves ([board](board.md#pins)), then hands it to the
[display controller](../soc/display.md) (*read*, *run*).

## Frame buffer

| | | Known |
|---|---|---|
| Size | 240 x 320 pixels of 16 bits, 153600 bytes | *seen* |
| Pixel | RGB565, little endian: `0xF800` red, `0x07E0` green, `0x001F` blue | *seen* |
| Place of the pixel (x, y) of the screen as held | x * 240 + 239 − y | *seen* |
| Address | In `0xD0500000+0x1E0` | *seen* |

## To draw

With the stock firmware having set up the panel, from code run in RAM (*seen*):

1. Wait until bit 0 of `0xD0500000+0x2C0` is 0.
2. Read the frame buffer's address in +0x1E0, and write the pixels there.
3. Set bit 0 of +0x2C0.

[screen.s](../../../tools/ram/screen.s) does this, through the firmware's own routine for step 3, at
91 frames per second. The picture stays until the next one. The set-up of the panel without the
stock firmware is not written up yet.

## The projector

The board has a connector for a second panel, for a lamp and for a fan (*seen*). Light goes from the
lamp, on a heat sink, through a panel and a lens
([photo](../../../photos/teardown-05-tray-off-optics.jpg)): so the projector shows a panel of its
own (*inferred*). Not known: its controller, its resolution, how the firmware chooses between the
two panels, and what turns on the lamp and the fan.

**In the emulator**: the main screen only, and not from the frame buffer
([display](../soc/display.md)).

**Sources.** Firmware: `0xB219C` (name of the panel), `0x63EF8`, `0x15F4C`, `0x76FFC`.
