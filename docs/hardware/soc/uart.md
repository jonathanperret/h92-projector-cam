# Serial port

`0xC0070000`, a UART (*read*). In the *Generalplus SDK* this address is the second port,
`P_UART1_BASE`; the names are the members of its `UART_SFR`. The stock firmware uses no port at
`0xC0060000`, the *Generalplus SDK*'s `UART0`.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `DATA` | Byte to send, or byte received |
| 0x4 | `RX_STATUS` | Receive errors; 1 = error. Bit 0: framing. Bit 1: parity. Bit 2: break. Bit 3: overrun (*Generalplus SDK*) |
| 0x8 | `CTRL` | Control. Bit 4: 1 enables the FIFOs. Bits 6:5: number of data bits; 3 = eight. Bit 12: 1 enables the UART, 0 disables it. Bits 14 and 15: interrupt enables, transmit and receive; 1 enables, 0 disables (*Generalplus SDK*). The BootROM clears bits 15:14, then sets `0x1060` |
| 0xC | `BAUD_RATE` | Baud rate divisor: clock / baud rate |
| 0x10 | `STATUS` | Status. Bit 5: 1 = the transmitter is full, 0 = it accepts a byte. From the *Generalplus SDK* only, 1 meaning that the condition holds, bit 3: busy; bit 4: receiver empty; bit 6: receiver full; bit 7: transmitter empty |
| 0x14 | `FIFO` | Levels of the FIFOs (*Generalplus SDK*) |

**To send a byte**: poll `STATUS` (+0x10) until bit 5 is 0, then write the byte to `DATA` (+0x0).

The BootROM sends its messages at 115200 baud. The board has a pad marked `TX` beside the chip;
nobody has connected to it. The stock firmware discards its own messages.

**Its transmit output overrides the screen's data line `IOA7`** (*seen*). With bit 12 of `CTRL`
(+0x8) set, the transmit line, 1 when idle, is on `IOA7`, whatever `R_IOA_O_DATA` (`0xC0000004`)
says, with `R_FUNPOS0` (`0xC0000108`) = `0x1000200` and `R_FUNPOS1` (`0xC000010C`) = `0x408000`. The
panel then receives wrong commands and shows no image. With `CTRL` = 0 the line is released at once.
The UART stays enabled when a program is replaced without a reset. So **the UART must be disabled
while the screen is in use**. Whether other values of `R_FUNPOS1` route the output to another pin is
not known. The BootROM's routine that enables the UART first writes 0 or 2 to bits 19:18 of
`R_FUNPOS1`, by a bit of `0xC015000C` (*read*), so those may select the pin (*inferred*); they were
0 above. In a normal boot it leaves the UART disabled (*run*).

**Sources.** BootROM: `0x2DA` (disable), `0x2E2` (enable), `0x30C`, `0x34A`.
