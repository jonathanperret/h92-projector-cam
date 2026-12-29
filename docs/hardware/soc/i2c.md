# I2C

`0xC00B0000` (*read*, *run*; the roles are *inferred* from the order of the writes. The *SDK* has an
I2C controller there, with `R_I2C_ICCR` at 0 and `R_I2C_ICSR` at 4).

| Offset | Meaning |
|---|---|
| 0 | Control; 3:0 low part of the clock setting, 5 interrupt, 7 acknowledge |
| 4 | Status: `F0` while sending, `D0` to stop |
| 14 | Clock setting, `CF` |
| 18 | Bit 7: queue on; read back as state |
| 20 | Address of the device, 8 bits |
| 24 | Queue: bytes to send |

The stock firmware sends pairs, a register and its value (`12 40`, `48 85`…), to the device `80`:
probably the [image sensor](../camera/board.md#image-sensor).

**In the emulator**: not modelled; nothing answers.

**Sources.** Firmware: `0x1BBCC` to `0x1C6E8`.
