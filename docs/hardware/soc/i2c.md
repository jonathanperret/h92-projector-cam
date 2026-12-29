# I2C

`0xC00B0000` (*read*, *run*). The names are the *SDK*'s, whose driver works byte by byte. The
stock firmware has the same routines, and also a queue which the *SDK* does not know.

| Offset | Name | Meaning |
|---|---|---|
| 0 | `R_I2C_ICCR` | 3:0 high part of the clock setting; 4 byte done, its interrupt flag; 5 interrupt enable; 7 acknowledge |
| 4 | `R_I2C_ICSR` | 7:6 = 3 master sends, 2 master receives; 5 start, or stop when written 0; read: bus busy; 4 on; 0 no acknowledge received |
| 8 | `R_I2C_IAR` | Not used by our code |
| C | `R_I2C_IDSR` | The byte sent or received; the first one is the device's address, bit 0 set to read |
| 10 | `R_I2C_IDEBCLK` | Debounce time (*inferred* from the name) |
| 14 | `R_I2C_TXCLKLSB` | Clock setting, low 8 bits; the firmware sets `CF` |
| 18 | `R_I2C_MISC` | 0 pins to the I2C, 1 ignore the acknowledge (*SDK*); 7 queue on, read back as state |
| 20 | | Queue: address of the device, 8 bits |
| 24 | | Queue: bytes to send |

The clock setting is (CPU clock / (rate * 2000)) - 1, 12 bits at most, for a rate in kHz (*read*).

**To write, byte by byte** (*read*): address in +C, then `F0` in +4 to start; when bit 4 of +0 is
set, the next byte in +C, and clear that bit; at the end, `D0` in +4 to stop.

The stock firmware sends pairs, a register and its value (`12 40`, `48 85`…), to the device `80`:
probably the [image sensor](../camera/board.md#image-sensor).

**In the emulator**: not modelled; nothing answers.

**Sources.** Firmware: `0x1BBCC` to `0x1C6E8`.
