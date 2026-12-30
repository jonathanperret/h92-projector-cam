# I2C

`0xC00B0000` (*read*, *run*). The names are the *Generalplus SDK*'s, whose driver works byte by
byte. The stock firmware has the same routines, and also a queue which the *Generalplus SDK* does
not know.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_I2C_ICCR` | 3:0 high part of the clock setting; 4 byte done, its interrupt flag; 5 interrupt enable; 7 acknowledge |
| 0x4 | `R_I2C_ICSR` | 7:6 = 3 master sends, 2 master receives; 5 start, or stop when written 0; read: bus busy; 4 on; 0 no acknowledge received |
| 0x8 | `R_I2C_IAR` | Not used by the stock firmware |
| 0xC | `R_I2C_IDSR` | The byte sent or received; the first one is the device's address, bit 0 set to read |
| 0x10 | `R_I2C_IDEBCLK` | Debounce time (*inferred* from the name) |
| 0x14 | `R_I2C_TXCLKLSB` | Clock setting, low 8 bits; the stock firmware sets `0xCF` |
| 0x18 | `R_I2C_MISC` | 0 pins to the I2C, 1 ignore the acknowledge (*Generalplus SDK*); 7 queue on, read back as state |
| 0x20 | | Queue: address of the device, 8 bits |
| 0x24 | | Queue: bytes to send |

The clock setting is (CPU clock / (rate * 2000)) - 1, 12 bits at most, for a rate in kHz (*read*).

**From the queue to byte by byte** (*read*, *seen*): with bit 5 of +0x4 at 0 and no transfer under
way, clear bit 7 of +0x18 and bit 5 of +0x0. The stock firmware sets the queue up again by itself
when it finds bit 7 clear (`0x1C574`). Its byte `0xBCA19` has bit 6 set while a transfer is under
way.

**To write, byte by byte** (*read*): address in +0xC, then `0xF0` in +0x4 to start; when bit 4 of
+0x0 is set, the next byte in +0xC, and clear that bit; at the end, `0xD0` in +0x4 to stop.

**To read, byte by byte** (*read*, `0x1BC28` to `0x1BD98`, `0x1C73C`): bit 7 of +0x0 on, `0x90` in
+0x4, the address with bit 0 set in +0xC, then bit 5 of +0x4 to start. When bit 4 of +0x0 is set,
write it 1, with bit 7 on, or off for the last byte; when it is set again the byte is in +0xC. At
the end, `0x90` in +0x4 to stop. In both directions the stock firmware waits until bit 5 of +0x4 is
0 before a start and after a stop, and gives bit 0 of +0x4 some time to fall after a byte. Between
the number of a register and its value it makes a stop and a new start, never a repeated start.

The stock firmware sends pairs, a register and its value (`0x12 0x40`, `0x48 0x85`…), to the device
`0x80`, the [image sensor](../camera/board.md#image-sensor). The pairs are at `0xB1E22`, up to
`0xFF 0xFF`. It reads each register back, but does nothing with the answer: no identification number
is checked (*read*).

**In the emulator**: a sensor at `0x80` keeps what is written and gives it back; it has the camera's
identification registers, and answers once [awakened](../camera/board.md#image-sensor). Transfers take no
time, a *guess*. Interrupt line `0x28`.

**Sources.** Stock firmware: `0x1BBCC` to `0x1C6E8`.
