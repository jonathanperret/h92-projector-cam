# Serial port

`0xC0070000` (*read*).

| Offset | Meaning |
|---|---|
| 0 | Data |
| 8 | Control; the BootROM clears bits 15:14, then sets `1060` |
| C | Divisor: clock / rate |
| 10 | Flags; bit 5 = transmitter full |

**To send a byte**: wait until bit 5 of +10 is 0, write it to +0.

The BootROM sends its messages at 115200 bauds. The board has a pad marked `TX` beside the chip;
nobody has connected to it. The stock firmware discards its own messages.

**In the emulator**: output only.

**Sources.** BootROM: `0x30C`, `0x34A`.
