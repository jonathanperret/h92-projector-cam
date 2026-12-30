# Memory card

`0xC0260000` (*read*, *run*). The *SDK* has this block at `0xC00A0000`, with the same offsets and
bits. The meanings of bits 3, 4, 5, 8, 9 and 13 of the status, and 9, 10 and 12 of the control, are
the *SDK*'s. `CMMAND` is spelt so there.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SDC_DATA_TX` | Data to the card |
| 0x4 | `R_SDC_DATA_RX` | Data from the card |
| 0x8 | `R_SDC_CMMAND` | 5:0 number, 6 stop the transfer, 7 go, 8 with data, 9 data goes out, 10 several blocks, 11 send clocks, 14:12 response (0 none, 2 the 136-bit one) |
| 0xC | `R_SDC_ARGUMENT` | Argument |
| 0x10 | `R_SDC_RESPONSE` | Response, 32 bits at a time, high word first |
| 0x14 | `R_SDC_STATUS` | Write 1 to clear. 0 controller busy; 1 card busy, up to date only after clocks were sent (command bit 11); 2 command over; 3 data over; 4 wrong number in the response; 5 wrong check code in it; 6 response waiting; 7 data waiting; 8 room for data; 9 no answer in time; 10 wrong check code of the data; 13 interrupt from an SDIO card |
| 0x18 | `R_SDC_CTRL` | 7:0 clock divisor, 8 four data wires, 9 DMA, 10 SDIO interrupt, 11 on, 12 clocks when idle, 27:16 block length |
| 0x1C | `R_SDC_INTEN` | Interrupt enable; the stock firmware does not use it |
| 0x24, 0x28 | | Set to 3, and to 100000 / (65536 / clock in MHz), 219 at 144 MHz, at start; role unknown, not in the *SDK* |

The stock firmware treats errors 4, 5 and 9 alike. It waits for bit 8 at the end of a transfer, and
does not look at bit 3. DMA request `0x18` serves both directions.

**Pins** (*read*, `0x11D14`, `0x120C4`). `R_FUNPOS0` bits 24:21 choose them. The stock firmware sets
the field to 8, bit 24, which the *SDK* calls `SDC1_IOD10_IOD11_IOC13_IOD13_IOC14_IOC15`, and sets
up three pins: `IOD10` and `IOD13` as inputs with their output bit 1 (command and data, *inferred*;
which is which is not known), `IOD11` with direction 0 and attribute 1 (clock, *inferred*: the
*SDK* leaves this one alone without a pull-up). It only notes the numbers of `IOC13` to `IOC15`, the
other data wires.

**One data wire.** The stock firmware never uses four with an SD card, only with an MMC card
(`0xBF9C`): `0xC690` sets one, and the way for SD cards (`0xC0A8`) keeps it (*read*). Whether the
board joins the three others to the socket is [open](../open-questions.md#chip).

A second controller is at `0xC0250000`; the stock firmware only writes its +0x18 at start (*run*).

The camera's card works with FAT32, 32 GB (*seen*): [usb-and-card.md](../../notes/usb-and-card.md).

The card's clock is the CPU's divided by 2 x (divisor + 1) (*read*, `0x11268`).

## Sequences

All *read* in the stock firmware, and *run* with our own driver
([sdc.rs](../../../sdk/gpcv2247f/src/sdc.rs)), which keeps to them. Numbers are those written to
`R_SDC_CMMAND`, before bit 7.

**A command** (`0x11420`, `0x1145C`): wait until bit 0 of the status is 0; write `0xFFFF` to the
status, then the argument, then the command with bit 7. Wait for bit 6 and read `R_SDC_RESPONSE`,
once or four times; bits 4, 5 or 9 are a failure.

**Start** (`0x110B8`, `0x11140`, `0xC5C8`): end a transfer that runs (`0x40`); control `0x020002B3`
(400 kHz, blocks of 512, DMA, one wire); the two registers without a name; bit 11 of the control.
Then clocks (`0x800`), command 0, twice; `0x1008` with `0x1AA`; `0x1037` and `0x3029` with
`0x40200000`, or `0x200000` for a card that did not answer command 8, until bit 31 comes, for 1 s;
`0x2002`; `0x6003`; `0x7007` to select the card.

**Speed** (`0xC0A8`): the card's register SCR (`0x1133`, 8 bytes); from version 1.10 on, command 6
(`0x1106`) with `0x00FFFF01`, then `0x80FFFF01` if the card has the fast mode; these 64 bytes and
the 8 are read from `R_SDC_DATA_RX`, with the block length set to match. At most 50 MHz are asked
for, which gives divisor 1, 36 MHz; if that fails 25 MHz, divisor 2, 24 MHz.

**Reading** (`0xD27C`, `0x114D4`, `0xD16C`): send clocks until bit 1 is 0; read
`R_SDC_DATA_RX` once or twice to empty it; `0x1512` (or `0x1111` for one block); wait for bit 2;
then start the DMA, control `0x2698D`. After it: wait for bit 8, look at bit 10; for several blocks
write `0x40` and wait until the bit falls, then `0x100C`, then clocks until bit 1 is 0.

**Writing** (`0xD354`, `0x11584`, `0xD1F8`): the same with `0x1719` (`0x1318`) and DMA control
`0x2654D`. The stock firmware waits for the card to finish before its next command, not after the
transfer.

**A write whose DMA starts too early** goes wrong without any error. *Seen* with an earlier driver
of ours, one data wire, 36 MHz: every write that came right after a read put 8 zero words on the
card first, then the data from word 7 on. So the whole transfer, over all its blocks, was one word
late, and its last word was missing. Eight words are one burst of the DMA. Every write of one block
that came after a write was right. Interrupts, 8000 a second, changed nothing.

That driver started the DMA as soon as bit 2 of the status was 1 **or bit 0 was 0**. Bit 0 can still
be 0 just after the command, before the controller has begun it, so the DMA started before the
command was over (*inferred*). The code did the same after a write; why only the turn from reading
to writing suffers is not known. The stock firmware goes on in the same two cases, but starts its
DMA some 2400 CPU cycles after the command, that driver after 340 to 1000 (*run*).

Our driver now

- waits for bit 2 itself, and lets no interrupt come between the command and the start of the DMA;
- goes on 128 clocks of the card after bit 8: "room for data" does not say that the last two words,
  the check code and the card's answer to it (89 clocks) are over (*inferred*);
- asks the card with command 13 until it is in its state 4 and ready for data.

With these three together, 1334 writes of 1 to 1024 blocks and 20 files, twice, were right (*seen*).
They were not tried one by one. The first is the likely cure: the others change nothing between a
read of one block and the write after it (*inferred*). The file system also reads back each block of
its own that it writes, and writes it again if it is wrong.

**Without a card** the stock firmware looks for one every 1.5 s, and for 1.4 s of them repeats
command 1, until 0.4 s and then 1 s are over (*read*, `0xCF1C`, `0xC5C8`; *run*). It polls the
status meanwhile, so the camera's processor is busy too (*inferred*).

**In the emulator**: modelled, with an SDHC card; commands take no time, but for one that nothing
answers: 48 clocks of the card for the command, and the 64 that the SD specification gives a card to
begin its answer. The emulator lets that time pass without running the polling loop.
The command of a write takes 300 clocks (a *guess*), with bit 0 at 0: data that the DMA gives
before that, after a read, come to the card as described above.

**Sources.** Stock firmware: `0x10FA4` to `0x11870`, `0xBB38` to `0xD54C`, pins `0x11D14`.
