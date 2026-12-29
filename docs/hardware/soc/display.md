# Display

## Display controller

`0xD0500000`. It reads a picture in RAM and sends it to the panel on an 8-bit bus. The
*SDK* has the block, `PPU`: a picture processor (sprites and text layers) and **two** screen
controllers, `TFT` from +140 and `TFT2` from +2C0. Our firmware uses the second.

| Offset | Name | Meaning | Known |
|---|---|---|---|
| 188 | `R_PPU_IRQ_EN` | Interrupt enable; bit 19 picture sent | *read* |
| 18C | `R_PPU_IRQ_STATUS` | Interrupt status; write 1 to clear | *read* |
| 1E0 | `R_TV_FBI_ADDR` | Address of the picture. The *SDK* gives this one to the TV output, and `R_TFT_FBI_ADDR`, +33C, to the screen; here it serves the screen | *seen*: our program drew there |
| 1FC | `R_PPU_ENABLE` | Picture processor on and off | *SDK* |
| 2C0 | `R_TFT2_CTRL` | 0 start, 1 while busy; 3:1 speed; 7:4 mode, below; 8 and 9 polarity of the sync signals (*SDK*) | bit 0 *seen*; the rest *read* |
| 2C4, 2C8 | `R_TFT2_V_PERIOD`, `R_TFT2_VS_WIDTH` | Vertical period and sync width: `EF`, 2 | *read*, *SDK* |
| 2CC, 2D0 | `R_TFT2_V_START`, `R_TFT2_V_END` | Vertical start, 1, and end | *read*, *SDK* |
| 2D4, 2D8 | `R_TFT2_H_PERIOD`, `R_TFT2_HS_WIDTH` | Horizontal period and sync width: `13F`, 2 | *read*, *SDK* |
| 2DC, 2E0 | `R_TFT2_H_START`, `R_TFT2_H_END` | Horizontal start, 1, and end | *read*, *SDK* |
| 2E4 | `R_TFT2_LINE_RGB_ORDER` | Order of the colours; the firmware has a routine for bit 7 | *read*, *SDK* |
| 2EC | | The command or its data. `R_TFT_MEM_BUFF_WR` in the first controller, at the same distance | *read* |
| 2F0 | | The value read, 16 bits. There, `R_TFT_MEM_BUFF_RD` | *read* |
| 2F4, 2F8, 2FC | | Scaling: ratios, start, source size. The *SDK* has `R_TFT2_VS_START`, `R_TFT2_VS_END`, `R_TFT2_HS_START` there: **not the same use** | *read*; roles *inferred* |
| 380 | `R_RANDOM0` | Written by the firmware to pass the time | *read* |

| Mode, 7:4 of +2C0 | Name | What is sent |
|---|---|---|
| 8 | `TFT_MODE_MEM_CMD_WR` | A command |
| A | `TFT_MODE_MEM_DATA_WR` | Its data |
| B | `TFT_MODE_MEM_DATA_RD` | A read |
| C | `TFT_MODE_MEM_CONTI` | Pictures without end (*SDK*) |
| D | `TFT_MODE_MEM_ONCE` | One picture |

**To send a picture**: wait until bit 0 of +2C0 is 0; write the address to +1E0; set bit 0 of +2C0.
*Seen* to work with the panel set up by the stock firmware. A program of ours sent 91 frames per
second so.

The firmware clears bit 31 of the address first (*read*), which turns an address at `0xA0000000`
into the same one at `0x20000000` ([memory map](memory-map.md)).

## Timing

The firmware starts a picture on each edge of external interrupt line 0, probably the panel's
tearing-effect output (*inferred*). It has three frame buffers.

## Image converter

`0xC0240000` (*read*, *run*); the *SDK* has nothing there, so the names are ours. In the stock
firmware, the last stage before the display.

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
