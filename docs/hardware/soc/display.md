# Display

## Display controller

`0xD0500000`. It reads a picture in RAM and sends it to the panel on an 8-bit bus. In the *SDK* the
block also holds the picture processor (sprites and text layers, `PPU`) and **two** screen
controllers, `TFT` from +140 and `TFT2` from +2C0; our firmware uses the second.

| Offset | Meaning | Known |
|---|---|---|
| 188 | Interrupt enable; bit 19 picture sent | *read* |
| 18C | Interrupt status; write 1 to clear | *read* |
| 1E0 | Address of the picture | *seen*: our program drew there |
| 1FC | Picture processor on and off | *SDK* (`R_PPU_ENABLE`) |
| 2C0 | Bit 0 start, 1 while busy; 7:4 what is sent: `8` a command, `A` its data, `B` a read, `D` a picture | bit 0 *seen*; the rest *read* |
| 2C4, 2C8, 2CC | Vertical period, sync width, start: `EF`, 2, 1 | *read*, *SDK* |
| 2D4, 2D8, 2DC | Horizontal period, sync width, start: `13F`, 2, 1 | *read*, *SDK* |
| 2EC | The command or its data | *read* |
| 2F0 | The value read, 16 bits | *read* |
| 2F4, 2F8, 2FC | Scaling: ratios, start, source size | *read*; roles *inferred*; the *SDK* has other names |
| 380 | Written by the firmware to pass the time | *read* |

**To send a picture**: wait until bit 0 of +2C0 is 0; write the address to +1E0; set bit 0 of +2C0.
*Seen* to work with the panel set up by the stock firmware. A program of ours sent 91 frames per
second so.

The firmware clears bit 31 of the address first (*read*), which turns an address at `0xA0000000`
into the same one at `0x20000000` ([memory map](memory-map.md)).

## Timing

The firmware starts a picture on each edge of external interrupt line 0, probably the panel's
tearing-effect output (*inferred*). It has three frame buffers.

## Image converter

`0xC0240000` (*read*, *run*). In the stock firmware, the last stage before the display.

| Offset | Meaning |
|---|---|
| 0, 4 | Source, destination |
| 8, C | Width, height, 12 bits |
| 10 | Mode: 2:0 a number from 0 to 6; 5:4 and 13:12 pixel format; 9 interrupt enable |
| 14 | Bit 0 start, 1 while busy |
| 18 | Bit 0 done; write 1 to clear |
| 20 | Written with the source; role unknown |

The source is the screen upright, 320 x 240, and the frame buffer holds it turned, so this is
probably the data sheet's rotation engine, and the mode the angle (*inferred*). Interrupt `0x40`.

**In the emulator**: the picture shown is the *source* of the image converter; nothing is written to
its destination, so a program that draws straight into the frame buffer shows nothing there. A
picture takes 1/100 s and the panel refreshes 60 times a second, both *guesses*.

**Sources.** Firmware: `0x15F4C`, `0x16114` to `0x1626C`, `0x778D0`, `0x63E18` to `0x64004`,
`0x77890`, `0x77924`, `0x77960`; converter `0x137A0` to `0x13AB8`.
