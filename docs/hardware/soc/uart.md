# Serial port

`0xC0070000` (*read*). In the *Generalplus SDK* this address is the second port, `P_UART1_BASE`; the
names are the members of its `UART_SFR`. The stock firmware uses no port at `0xC0060000`, the
*Generalplus SDK*'s `UART0`.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `DATA` | Data |
| 0x4 | `RX_STATUS` | Errors of reception: 0 frame, 1 parity, 2 break, 3 overrun (*Generalplus SDK*) |
| 0x8 | `CTRL` | 15, 14 interrupts of reception and sending; 12 on; 6:5 = 3 eight bits; 4 queue on (*Generalplus SDK*). The BootROM clears 15:14, then sets `0x1060` |
| 0xC | `BAUD_RATE` | Divisor: clock / rate |
| 0x10 | `STATUS` | 5 transmitter full; 7 transmitter empty, 6 receiver full, 4 receiver empty, 3 busy (*Generalplus SDK*) |
| 0x14 | `FIFO` | Levels of the queues (*Generalplus SDK*) |

**To send a byte**: wait until bit 5 of +0x10 is 0, write it to +0x0.

The BootROM sends its messages at 115200 bauds. The board has a pad marked `TX` beside the chip;
nobody has connected to it. The stock firmware discards its own messages.

**It holds the screen's data line `IOA7`** (*seen*). With bit 12 of `CTRL` at 1 the port's output, 1
at rest, is on `IOA7`, whatever `R_IOA_O_DATA` says, with `R_FUNPOS0` = `0x1000200` and `R_FUNPOS1`
= `0x408000`. The panel then gets wrong commands and shows no picture. With `CTRL` at 0 the line is
free at once. The port stays on when a program is replaced without a reset. So **a program that uses
the screen keeps the port off**. Whether other values of `R_FUNPOS1` put the output elsewhere is not
known. The BootROM's routine that switches the port on puts 0 or 2 in its bits 19:18 first, by a bit
of `0xC015000C` (*read*, `0x2E2`), so those may choose the pin (*inferred*); they were 0 above. In a
normal start it leaves the port off (*run*).

**In the emulator**: output only, printed whether the port is on or not. While bit 12 of `CTRL` is 1
the port holds `IOA7` at 1: commands and pictures reach the [panel](../camera/screen.md) with bit 7
of each byte set, and `R_IOA_I_DATA` shows it. A program that takes another's place finds the port
as it was; a reset switches it off. *Guesses*: `R_FUNPOS0` and `R_FUNPOS1` make no difference, and
the short times at 0 while a byte is sent are left out.

**Sources.** BootROM: `0x2DA` (off), `0x2E2`, `0x30C`, `0x34A`.
