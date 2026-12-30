# Flash controller

`0xC0010000` (*read*, *run*). It maps the flash into the address space, a read-only window at
`0xB0000000`, and at `0x30000000` through the [cache](clocks-power.md#cache), where the [cost of a
read](clocks-power.md#cache) is given: 227 CPU cycles per word for sequential reads, some 470 for a
random one (*seen*). It also sends commands. The names are the members of the *Generalplus SDK*'s
`SPIFC_SFR`; its bits agree with the stock firmware's code. The bits of `CTRL` from 2 to 8 and those
of `PARA` are *read* with the *Generalplus SDK*'s meaning.

The enhance byte (mode byte) is the one that some flash commands take after the address, to omit the
command in the next transaction. `CMD` bit 13 (`SPIFC_CMD_ONCE`): the stock firmware sets it with an
enhance byte other than `0xAA`.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `CTRL` | Control and status. Bit 0: 1 = the controller is ready. Bits 3:2, 5:4 and 7:6: bus width of the data, address and command phases. Bit 8: 1 for commands sent by the program, 0 for the memory-mapped window. Bit 10: 1 when the bytes to write are taken from memory, at the address in +0x30; 0 when they are written to `TX_WD`, or when there are none (*read*). Bit 13: 1 when the write is complete. Bit 14: 1 = there is no received data to read. Bit 15: 1 when the transaction is complete; write 1 to clear |
| 0x4 | `CMD` | Command. Bits 7:0: command byte. Bit 9: 1 = send the command byte only. Bit 13: described above. **Writing this register starts the transaction** |
| 0x8 | `PARA` | Parameters of the transaction. Bits 7:0: enhance byte. Bits 11:8: number of dummy cycles. Bit 12: 1 = send no address. Bit 13: 1 = send the address only. Bit 14: 1 = send no enhance byte |
| 0xC, 0x10 | `ADDRL`, `ADDRH` | Address in the flash: its low 16 bits, then its high 16 bits |
| 0x14 | `TX_WD` | Next byte to write to the flash: [how](../../notes/bootrom.md#writing-the-flash). *Seen* to work |
| 0x18 | `RX_RD` | Data read from the flash, 4 bytes at a time |
| 0x1C, 0x20 | `TX_BC`, `RX_BC` | Number of bytes to write (`TX_BC`) and to read (`RX_BC`) |
| 0x24 | `TIMING` | Timing setting; the stock firmware initialises it to `0x700` |
| 0x2C | `EXT_CTRL` | Extended control. Bit 0: 1 enables the controller. Bits 15:8: all 1 for an address above 16 MiB, else 0 |
| 0x30 | | Address in memory of the bytes to write. **It must not be in the on-chip RAM**: zeros were written then (*seen*). Not in the *Generalplus SDK*, whose driver writes `TX_WD` byte by byte |

**To send a command:**

1. Poll `CTRL` (+0x0) until bit 0 is 1; write 1 to bit 15 to clear it.
2. Write `ADDRL` (+0xC), `ADDRH` (+0x10), +0x30, `EXT_CTRL` (+0x2C), `TX_BC` (+0x1C), `RX_BC`
   (+0x20), `PARA` (+0x8), then `CTRL`, then `CMD` (+0x4).
3. While there are bytes to receive, poll `CTRL` until bit 14 is 0 and read `RX_RD` (+0x18).
4. At the end, the stock firmware restores the registers, for the window.

**The response**, 32 bits at a time: poll `CTRL` until bit 0 is 1 and bit 14 is 0, write 0 to
`RX_RD`, read it. For a command without an address, set bits 12 and 14 of `PARA`. Order in which the
registers are restored: `CTRL`, `PARA`, 0 in `TX_BC`, `0x20` in `RX_BC`, `EXT_CTRL`, and `CMD` last
(*read*).

**To write the bytes one by one**, after `CMD`: write a byte to `TX_WD` (+0x14), poll `CTRL` until
bits 0 and 15 are 1, write 1 to bit 15 to clear it, then the next byte. The stock firmware has this
code but no use of it was found (*read*). It works on the camera (*seen*): [Writing the
flash](../../notes/bootrom.md#writing-the-flash).

**Erase and program** (*seen*):

1. Before each, write enable: command `0x06` only, bit 9 of `CMD` set.
2. Sector erase: command `0x20` with the address, bit 13 of `PARA` set, 12 and 14 clear.
3. Or page program: command `0x02`, bit 14 of `PARA` set, 12 and 13 clear, `TX_BC` = 256, bit 10 of
   `CTRL` clear, and the bytes one by one.
4. After either, poll the flash chip's status, command `0x05`, until its bit 0 is 0.

The window gives the flash's contents again only when the chip has finished and the registers are
restored.

Reads of the unique number and of the security registers in this way were *seen* to work on the
camera, through the stock firmware's own routines.

## The window

*Seen* with [readahead2](../examples.md#readahead2-how-far-and-how-far-apart), with the CPU at
144 MHz and the controller as the stock firmware sets it for the window: `CTRL` = `0x2001`, `CMD` =
`0x3`, `PARA` = `0x4000`.

- **A read of a word that is not in the controller's buffer starts a burst of 8 words, from that
  word on**, whatever its alignment: from `0x0`, `0x4`, `0x8`, `0xC` or `0xFC` of 256 bytes alike.
  The buffer holds these 8 until the next burst, each read in some 16 cycles, and there is no
  further prefetch. The words before the first are not in it.
- The first word takes some 457 cycles, each of the 7 others 192 more.
- A read of one of the 8 that has not arrived yet stalls until it does, after those before it: just
  after the first word, 182, 374, 566, 758, 950, 1142 and 1334 cycles for the next seven.
- A read of any other word costs the same, 466 to 506 cycles, whether a burst is in progress or not.
  So it aborts the burst (*inferred*).
- So sequential reads take 192 cycles each, and 474 for every 8th. With a stride of 4 words they
  take 768 and 480 alternately: the second waits for all the words between, the third starts a new
  burst.

**What it sends** (*inferred*): `0x3` is the chip's normal read (*data sheet*), and bits 7:2 of
`CTRL` are 0, single-bit SPI for all phases. The stock firmware requests a clock of 24 MHz, and its
divider, twice the CPU's clock over that, less 1, goes into bits 13:9 of
[`R_SYSTEM_PLLEN`](clocks-power.md#cpu-clock) (*read*). They hold 11 on the camera, so 24 MHz, 6 CPU
cycles per clock. A word is 32 clocks, 192 cycles, as measured. The command and its address are 192
more; some 73 of the first word's 457 are not accounted for.

Faster is not tried. The chip takes this command at up to 55 MHz, and has dual SPI reads, `0x3B` and
`0xBB`, but no quad ones (*data sheet*).

## SPI0

`0xC0090000`: a general-purpose SPI, on the same pins. Only the BootROM uses it, by [DMA](dma.md).
The chip select is then `IOD0`, and bits 15:14 of `R_FUNPOS0` (`0xC0000108`) select the pins. The
BootROM numbers this one 0 and the one at `0xC00A0000` 1 (*read*). The *Generalplus SDK* has the
same peripheral at `0xC0080000` and `0xC0090000`.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SPI0_CTRL` | Control. Bits 2:0: clock rate (*inferred*). The BootROM sets bits 15 and 11, and the rate (*read*); the roles of these two bits are not known here |
| 0x4 | `R_SPI0_TX_STATUS` | Not used by the stock firmware |
| 0x8 | `R_SPI0_TX_DATA` | Data to transmit |
| 0xC | `R_SPI0_RX_STATUS` | Not used by the stock firmware |
| 0x10 | `R_SPI0_RX_DATA` | Received data |
| 0x14 | `R_SPI0_MISC` | Role unknown. The BootROM sets bit 8 |

**Sources.** Stock firmware: `0x4970` (clock requested), `0x15284` (its divider), `0x152F8`,
`0x15588`, `0x155B0`, `0x15DAC`, `0x8AA34`, `0x8AAB0`. BootROM: `0x20C4`, `0x28E4`, `0x29AA`.
