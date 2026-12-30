# Flash controller

`0xC0010000` (*read*, *run*). It gives the read-only window at `0xB0000000`, and at `0x30000000`
through the [cache](clocks-power.md#cache), where [what a read costs](clocks-power.md#cache) is:
some 470 CPU cycles for a word, 221 for each of consecutive ones upwards, 863 to 1046 for a line of
16 bytes (*seen*). It reads on by itself, at least one word past what was asked, and keeps the last
word (*inferred* from these times). It also sends commands. The names are the members of the *SDK*'s
`SPIFC_SFR`; its bits agree with the stock firmware's code. The bits of `CTRL` from 2 to 8 and those
of `PARA` are *read* with the *SDK*'s meaning.

**Speed**: the stock firmware asks for a clock of 24 MHz (`0x4970`), and its divider, twice the CPU's
clock over that, less 1, goes into bits 13:9 of [`R_SYSTEM_PLLEN`](clocks-power.md#cpu-clock)
(`0x15284`, *read*). They hold 11 on the camera, so 24 MHz, 6 CPU cycles for each clock of the flash
(*inferred*). Bits 7:2 of `CTRL` are 0 there, one wire: 32 clocks, 192 cycles, for a word, as
[measured](clocks-power.md#cache) for one that follows another. A command and its address are 32
clocks more. Which read command the window uses is not known here.

The enhance byte is the one that some flash commands take after the address, to skip the command
next time. `CMD` bit 13 (`SPIFC_CMD_ONCE`): the stock firmware sets it with an enhance byte other
than `0xAA`.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `CTRL` | 0 ready; 3:2, 5:4, 7:6 number of wires for data, address, command; 8 commands from the program, 0 for the window; 10 data goes out; 13 write done; 14 nothing to read yet; 15 done (write 1 to clear) |
| 0x4 | `CMD` | 7:0 command, 9 command alone, 13 see below. **Writing it starts the transaction** |
| 0x8 | `PARA` | 7:0 enhance value, 11:8 dummy clocks, 12 no address, 13 address alone, 14 no enhance byte |
| 0xC, 0x10 | `ADDRL`, `ADDRH` | Address, low and high 16 bits |
| 0x14 | `TX_WD` | Data to write, one byte at a time: [how](../../notes/bootrom.md#writing-the-flash). *Seen* to work |
| 0x18 | `RX_RD` | Data read, 4 bytes at a time |
| 0x1C, 0x20 | `TX_BC`, `RX_BC` | Number of bytes to write, to read |
| 0x24 | `TIMING` | Set to `0x700` at start |
| 0x2C | `EXT_CTRL` | Bit 0: on; bits 15:8 set for an address above 16 MiB |
| 0x30 | | Address in memory of the bytes to write. **Not in the on-chip RAM**: zeros were written (*seen*). Not in the *SDK*, whose driver writes `TX_WD` byte by byte |

**One command**: wait until it is ready; clear the done flag; write +0xC, +0x10, +0x30, +0x2C,
+0x1C, +0x20, +0x8, then +0x0, then +0x4. While bytes are due, wait until bit 14 of +0x0 is 0 and
read +0x18. At the end, the stock firmware puts the registers back as they were, for the window.

**The answer**, 32 bits at a time: wait until `CTRL` bit 0 is 1 and bit 14 is 0, write 0 to `RX_RD`,
read it. For a command without an address, `PARA` bits 12 and 14 are 1. Putting back: `CTRL`,
`PARA`, 0 in `TX_BC`, `0x20` in `RX_BC`, `EXT_CTRL`, and `CMD` last (*read*; the [SDK's
driver](../../../sdk/gpcv2247f/src/spifc.rs) does the same, *run* only).

**To write the bytes one by one**, after +0x4: write a byte to `TX_WD`, wait until bits 0 and 15 of
`CTRL` are 1, set bit 15 to clear it, then the next byte. The stock firmware has this code but we
found no use of it (*read*); our own did it on the camera (*seen*): [Writing the
flash](../../notes/bootrom.md#writing-the-flash).

**Erase and program**, as [flash.inc](../../../tools/ram/flash.inc) does them on the camera (*seen*) and
the SDK's [Writer](../../../sdk/gpcv2247f/src/spifc/write.rs) after it (*run* only). Before each,
command `0x06` alone: `CMD` bit 9. Erase a sector: `0x20`, address, `PARA` bit 13 set, 12 and 14
clear. Program a page: `0x02`, `PARA` bit 14 set, 12 and 13 clear, 256 in `TX_BC`, bit 10 of `CTRL`
clear, and the bytes one by one. After either, ask for the status, `0x05`, until its bit 0 is 0. The
window shows the flash again only when the chip has finished and the registers are put back.

Reads of the unique number and of the security registers in this way were *seen* to work on the
camera, through the stock firmware's own routines.

## SPI0

`0xC0090000`: an ordinary SPI, on the same pins. Only the BootROM uses it, by [DMA](dma.md). The
chip select is then `IOD0`, and `R_FUNPOS0` bits 15:14 choose the pins. The BootROM numbers this one
0 and the one at `0xC00A0000` 1 (*read*). The *SDK* has the same block at `0xC0080000` and
`0xC0090000`.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SPI0_CTRL` | Control; the BootROM sets bits 15 and 11, and the speed in 2:0 (*read*; speed *inferred*) |
| 0x4 | `R_SPI0_TX_STATUS` | Not used by the stock firmware |
| 0x8 | `R_SPI0_TX_DATA` | Data out |
| 0xC | `R_SPI0_RX_STATUS` | Not used by the stock firmware |
| 0x10 | `R_SPI0_RX_DATA` | Data in |
| 0x14 | `R_SPI0_MISC` | The BootROM sets bit 8 |

**In the emulator**: both are modelled; reads through the window and transactions take no time,
the chip's own work [can](../camera/flash.md). With +0x30 in the on-chip RAM it
writes zeros, as the camera does.

**Sources.** Stock firmware: `0x152F8`, `0x15588`, `0x155B0`, `0x15DAC`, `0x8AA34`, `0x8AAB0`.
BootROM: `0x20C4`, `0x28E4`, `0x29AA`.
