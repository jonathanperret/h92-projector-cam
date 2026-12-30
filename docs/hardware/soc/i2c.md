# I2C

`0xC00B0000`, an I2C master (*read*, *run*). The names are the *Generalplus SDK*'s, whose driver
works byte by byte. The stock firmware has the same routines, and also uses a FIFO which the
*Generalplus SDK* does not know.

The stock firmware's code also knows a second port, at `0xC00C0000`, on interrupt line `0x0E`
(*read*). Whether this chip has it is not known.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_I2C_ICCR` | Control. Bits 3:0: high part of the clock divider. Bit 4: interrupt flag, 1 when a byte is complete; write 1 to clear. Bit 5: interrupt enable: 1 enables it, 0 disables it. Bit 7: response to a received byte: 1 = ACK, 0 = NACK |
| 0x4 | `R_I2C_ICSR` | Mode and status. Bit 0: 1 = no ACK received, 0 = ACK received. Bit 4: 1 enables the peripheral. Bit 5: write 1 for a START, 0 for a STOP; it reads 1 while the bus is busy. Bits 7:6: mode; 2: master receive; 3: master transmit |
| 0x8 | `R_I2C_IAR` | Not used by the stock firmware |
| 0xC | `R_I2C_IDSR` | Data byte to send, or received. The first byte of a transfer is the device's address; its bit 0 is 1 to read, 0 to write |
| 0x10 | `R_I2C_IDEBCLK` | Debounce time (*inferred* from the name) |
| 0x14 | `R_I2C_TXCLKLSB` | Low 8 bits of the clock divider; the stock firmware sets `0xCF` |
| 0x18 | `R_I2C_MISC` | Mode of the pins and of the transfer. Bit 0: 1 connects the pins to the I2C. Bit 1: 1 ignores the acknowledge (both *Generalplus SDK*). Bit 7: 1 selects FIFO mode, 0 byte mode; it reads back as the status |
| 0x20 | | In FIFO mode, the address of the device, 8 bits |
| 0x24 | | In FIFO mode, the bytes to send |

The clock divider is (CPU clock / (rate * 2000)) - 1, 12 bits at most, for a rate in kHz (*read*).

**To switch from FIFO mode to byte mode** (*read*, *seen*): with bit 5 of `R_I2C_ICSR` (+0x4) at 0
and no transfer in progress, clear bit 7 of `R_I2C_MISC` (+0x18) and bit 5 of `R_I2C_ICCR` (+0x0).
The stock firmware configures FIFO mode again by itself when it finds bit 7 clear. Its variable at
`0xBCA19`, one byte, has bit 6 set while a transfer is in progress.

**To write in byte mode** (*read*):

1. `R_I2C_IDSR` (+0xC) = the device's address; `R_I2C_ICSR` = `0xF0`: START.
2. When bit 4 of `R_I2C_ICCR` is set, write the next byte to `R_I2C_IDSR` and clear that bit;
   repeat.
3. `R_I2C_ICSR` = `0xD0`: STOP.

**To read in byte mode** (*read*):

1. Set bit 7 of `R_I2C_ICCR`; `R_I2C_ICSR` = `0x90`; `R_I2C_IDSR` = the device's address with bit 0
   set; set bit 5 of `R_I2C_ICSR`: START.
2. When bit 4 of `R_I2C_ICCR` is set, write 1 to it, with bit 7 set, or clear for the last byte
   (NACK).
3. When bit 4 is set again, the byte is in `R_I2C_IDSR`. Repeat from step 2.
4. `R_I2C_ICSR` = `0x90`: STOP.

In both directions the stock firmware polls bit 5 of `R_I2C_ICSR` until it is 0 before a START and
after a STOP, and gives bit 0 some time to fall after a byte. Between the number of a register and
its value it sends a STOP and a new START, never a repeated START.

The stock firmware sends pairs, a register and its value (`0x12 0x40`, `0x48 0x85`…), to the device
address `0x80`, the [image sensor](../camera/board.md#image-sensor). It reads each register back,
but ignores the value: no identification number is checked (*read*).

**Sources.** Stock firmware: `0x1BBCC` to `0x1C6E8`, of which `0x1BC28` to `0x1BD98` (read in byte
mode) and `0x1C574` (FIFO mode configured again), `0x1C6A0` (addresses of the two ports); `0x1C73C`
(read in byte mode); the sensor's pairs at `0xB1E22`, up to `0xFF 0xFF`.
