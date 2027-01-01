# USB

`0xD1100000`, a USB device controller for high speed (480 Mbit/s) and full speed (12 Mbit/s). It
works at high speed with the stock firmware, at full speed in the BootROM's download mode (*seen*).

| ID | When | What |
|---|---|---|
| `1b3f:2002` | Stock firmware, no card | Webcam, MJPEG 1280 x 720 |
| `1b3f:8301` | Stock firmware, card inserted | The card as mass storage, and vendor commands |
| `1b3f:8006` | BootROM | Download mode |

What the camera does over USB: [usb-and-card.md](../../notes/usb-and-card.md). The commands:
[firmware.md](../../notes/firmware.md#unlocking-the-usb-memory-commands).

Names are those of the *Generalplus SDK*'s `udc_s220.h`, whose addresses and bits all fit what the
BootROM and the stock firmware do with them. Unless marked otherwise, uses and sequences below are
*read* in both.

## Endpoints

**Number, direction and type are fixed by the hardware**; the descriptors must follow it.

| Endpoint | Type | Maximum packet size | Known |
|---|---|---|---|
| 0 | Control | 64 | *seen*, both programs |
| 1 in, 2 out | Bulk, one pair | 512; 64 at full speed | *seen*, the mass storage of both; 629 kB/s on 2 at full speed |
| 3 in | Interrupt | 64 | the webcam's descriptor names it; no use of it was found |
| 4 in | Interrupt | 32 | *read* in driver code that nothing calls |
| 5 in | Isochronous, video | 1024 in the webcam's descriptor; FIFO of 4096 (*Generalplus SDK*) | *seen*, the webcam |
| 6 in | Interrupt | 8 | *seen* to carry packets |
| 7 in | Isochronous, sound | FIFO of 256 (*Generalplus SDK*) | *seen* to send [empty packets only](#isochronous-sound) |

**The pairs 8, 9 and 10, 11 of the *Generalplus SDK* are not on this chip**: their registers read 0
and no data is transferred (*seen*). The stock firmware has code for both, which nothing calls,
except that at each bus reset it flushes the DMA FIFO of 8 and 9 and polls bit 30 of `rEP89_DMA`
(+0x10): since mass storage works, that bit gets set (*inferred*). So the camera receives data on
endpoint 2 and in control requests only: the [endpoint that receives
sound](#endpoint-that-receives-sound) was not seen to work.

There is no interrupt OUT endpoint.

**The two directions of a bulk pair share one FIFO.** Both programs use them alternately: they
disable both and flush the FIFO before each transfer. So a packet pending for the host on endpoint 1
blocks endpoint 2, and a received one must be read before anything is sent.

## What the controller answers by itself

The program receives a SETUP packet only for the requests marked so below. Neither program has code
for the rest of the standard requests, and both work (*read*, so *inferred*): the controller handles
them, and reports some with a flag.

| Request | Handled by | What the program sees |
|---|---|---|
| `GET_DESCRIPTOR`, class and vendor requests | the program | `EP0S` in `rDLCIF_UDLC` (+0x400), 8 bytes in `rEP0_SETUP_FIFO` (+0x348) |
| `SET_ADDRESS` | the controller | `rSTANDARD_REQ_IF` (+0x410) bit 8; the address in `rUDC_ADDR` (+0x3F4), bits 6:0 |
| `SET_CONFIGURATION` | the controller | `rDLCIF_UDLC` bit 18: the bulk endpoints may then be enabled |
| `SET_INTERFACE`, `GET_INTERFACE` | the controller | `rSTANDARD_REQ_IF` bit 9; the alternate setting in `rEPIFALTIF` (+0x174), 4 bits for each interface. Settings 8 to 14 are refused, 1 to 7 are accepted (*seen*), probably by the controller itself (*inferred*) |
| `CLEAR_FEATURE` | the controller | `rSTANDARD_REQ_IF` bit 0 endpoint 0, bit 1 another |
| `SET_FEATURE`, `GET_STATUS`, `GET_CONFIGURATION` | the controller | no flag is enabled for them |

Both programs ignore any other standard request that reaches them. They also ignore flag 2 of
`rDLCIF_UDLC` while bits 2:1 of `rEP0_CTRL` (+0x34C) are 0, so it may be set without a packet for
the program (*inferred*).

After `CLEAR_FEATURE` for a bulk endpoint, the BootROM does not re-enable it. Whether the controller
disables the endpoint then is not known.

## Registers

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4 | `rUDC_EP12DMA`, `rUDC_EP12DA` | [DMA](#dma) of endpoints 1, 2 and 5: control (+0x0) and address (+0x4) |
| 0x8, 0xC | `rUDC_EP7DMA`, `rUDC_EP7DA` | DMA of endpoint 7: control (+0x8) and address (+0xC) |
| 0x10 | `rEP89_DMA` | DMA control of a pair of endpoints that is [not on this chip](#endpoints); only bits 29 and 30 are used |
| 0x20, 0x24 | `rUDPHYI2CCR`, `rUDPHYI2CDR` | Command (+0x20) and data (+0x24) for access to the [transceiver's registers](#transceiver) |
| 0x80 | `rUDCCS_UDC` | Control of the controller and of the cable detection. Bits 15:0: polling interval of the cable detection (*Generalplus SDK*), all set at initialisation. Bit 18: write 1 to reset the controller; it reads 0 when the reset is done. Bit 31: 1 disconnects from the bus, 0 connects. From the *Generalplus SDK* only, bits 16 and 17: 1 = cable present; bit 26: 1 forces a connection; bit 27: 1 forces a disconnection; bits 28 and 29: 0 suspends the transceiver, 1 does not; bit 30: 1 enables its clock |
| 0x84, 0x88 | `rUDC_IRQ_ENABLE`, `rUDC_IRQ_FLAG` | Interrupt enable (+0x84): 1 in a bit enables its interrupt, 0 disables it. Interrupt flags at the same bits (+0x88); 1 = pending; write 1 to clear. Bit 25: a DMA transfer from endpoint 2 to memory is complete. From the *Generalplus SDK* only, bit 24: the cable state has changed; bit 26: a forced connection is done; bit 27: a forced disconnection is done; bit 28: a DMA transfer of sound is complete. Enabled at initialisation: `0x0F000000`, in the BootROM `0x0D000000` |
| 0x140 | `rEP5CTL` | Control of [endpoint 5](#isochronous-video). Bit 1: set, then clear, to flush the FIFO |
| 0x144, 0x14C | `rEP5HDLEN`, `rEP5HDCTRL` | Header of each video packet: its length in bytes (+0x144), and its control (+0x14C), set to 3 at initialisation |
| 0x148 | `rEP5FRAMCTL` | Start and end of a video frame: write 1 when a frame begins, 2 when it ends. Bit 1 reads 1 until the end has been sent (*inferred*) |
| 0x150 | `rEP5EN` | Bit 0: 1 enables endpoint 5; set at initialisation |
| 0x160 | | Bit 0: 1 gives the [DMA channel](#dma) to endpoint 5, 0 to endpoint 1 |
| 0x174 | `rEPIFALTIF` | Alternate setting of each interface. Bits 4n+3:4n: interface n |
| 0x1C0 to 0x1D0 | | [Endpoint 7](#isochronous-sound) |
| 0x330 | `rEP12_CTRL` | Control of the [bulk endpoints](#bulk-pipes) 1 and 2 |
| 0x334 | `rUDC_AS_CTRL` | Double buffering of the bulk FIFO. Bit 0: 1 switches between its two halves automatically. Bit 2: which half is current |
| 0x340 | `rEP0_VB` | Byte enables of the next word of `rEP0_FIFO`, one bit for each byte: 1 = the byte is valid |
| 0x348 | `rEP0_SETUP_FIFO` | SETUP packet, 8 bytes: read the register twice, 4 bytes each |
| 0x34C | `rEP0_CTRL` | Control of the [control endpoint](#control-pipe) |
| 0x350, 0x354 | `rEP0_CNTR`, `rEP0_FIFO` | Length (+0x350) and data (+0x354) of a packet of endpoint 0, in both directions |
| 0x368, 0x36C | `rEP12_CNTRL`, `rEP12_CNTRH` | Length of the packet received on endpoint 2, low and high bytes, if bit 2 of `rUDC_AS_CTRL` is 1 |
| 0x370, 0x398 | `rEP12_PIPO`, `rEP12_VB` | Data of the bulk endpoints, 4 bytes at a time (+0x370), and the byte enables of each word (+0x398), 1 = the byte is valid |
| 0x39C, 0x3A0 | `rEP12_POCNTL`, `rEP12_POCNTH` | Length of the packet received on endpoint 2, low and high bytes, if bit 2 of `rUDC_AS_CTRL` is 0 |
| 0x3B0 | `rUDLC_SET0` | Bus settings. Bit 0: 1 = soft disconnect, 0 = connected. Bits 2, 4 and 5 are set to 1 at initialisation. From the *Generalplus SDK* only, bit 1: 1 signals a resume; bits 2 and 3: 0 suspends, 1 does not; bit 4: 1 lets the CPU wake the bus; bit 5: 1 disconnects when suspended |
| 0x3B4 | `rUDLC_SET1` | Bus settings. Bit 0: 1 = the device is self-powered. Bit 2: set together with the soft disconnect. Bit 4: 1 allows full speed only, 0 high speed too. From the *Generalplus SDK* only, bit 1: 1 = remote wake-up is supported; bit 3: 1 disconnects without a cable; bit 6: 1 = no chirp |
| 0x3B8 | `rUDC_STATUS` | Status of the bus. Bit 1: 1 = full speed, 0 = high speed. Bit 5: 1 = the bus is not suspended; it fell to 0 when the plug lost contact, 0.1 to 0.2 s before the bus reset (*seen*), though the *Generalplus SDK* calls it suspended. Bit 6: 1 = configured (*seen*). From the *Generalplus SDK* only, bit 0: cable present, but it read 0 with the cable in (*seen*); bit 7: connected; which value means connected is not known |
| 0x3BC | `rUDC_STALL_CTRL` | Stalls endpoints. Bits 0, 1, 2 and 3: write 1 to stall that endpoint. Writing 1 to the bit 8 places higher clears the stall |
| 0x3C0 | `rUDLC_SET2` | Bus settings. Bit 0: 1 = endpoint 3 is supported; set at initialisation |
| 0x3F4 | `rUDC_ADDR` | Bits 6:0: address of the device on the bus |
| 0x400, 0x404 | `rDLCIF_UDLC`, `rDLCIE_UDLC` | [Interrupt flags](#flags) (+0x400); 1 = pending; write 1 to clear. Interrupt enable at the same bits (+0x404): 1 enables, 0 disables |
| 0x410, 0x414 | `rSTANDARD_REQ_IF`, `rSTANDARD_REQ_IE` | Flags of the [requests handled by the controller](#what-the-controller-answers-by-itself) (+0x410); 1 = pending; write 1 to clear. Interrupt enable at the same bits (+0x414): 1 enables, 0 disables. The programs enable bits 0, 1, 8 and 9 |
| 0x420, 0x424 | `rNEWEP_IF`, `rNEWEP_IE` | Flags (+0x420; 1 = pending; write 1 to clear) and interrupt enable (+0x424; 1 enables, 0 disables) of endpoints that are not on this chip, and of the one at +0x580 |
| 0x580 to 0x590 | | [Endpoint that receives sound](#endpoint-that-receives-sound) |

| Interrupt endpoint | Control | Data | Byte enables | Packet sent |
|---|---|---|---|---|
| 3 | 0x374 `rEP3CS` | 0x37C `rEP3DP` | 0x380 `rEP3VB` | `rDLCIF_UDLC` 14 |
| 4 | 0x100 `rEP4CS` | 0x108 `rEP4DP` | 0x10C `rEP4VB` | `rDLCIF_UDLC` 20 |
| 6 | 0x180 `rEP6CS` | 0x188 `rEP6DP` | 0x18C `rEP6VB` | `rDLCIF_UDLC` 22 |

**To send a packet**: write the data, then set bits 0 and 3 of the endpoint's control register.

### Endpoint that receives sound

The stock firmware's driver has code for it, which nothing calls, and the *Generalplus SDK* does not
name it. Its endpoint number is not known, and **no data was ever received with it** (*seen*,
below). The whole table is *read*.

| Offset | Meaning |
|---|---|
| 0x580 | Bit 0: 1 enables the endpoint, 0 disables it |
| 0x584 | Bit 0: 1 = receive by DMA. Bit 3: set, then clear, to flush the FIFO |
| 0x588 | Bits 8:0: length of the received packet |
| 0x590 | Received data, 4 bytes at a time |

At rest all words from +0x500 to +0x5FF read 0 except +0x590, which read `0x1E618B2C` (*seen*): so
something is there, probably the data of a FIFO (*inferred*).

- **To receive a packet with the processor** (`0x5E188`): flush the FIFO; clear bit 12 of
  `rNEWEP_IF` (+0x420) and enable it; set bit 0 of +0x580. When the flag is set, disable it, read
  the length (`0x5E1C8`), then the data (`0x5E1DC`, which accepts multiples of 4 bytes only).
- **By DMA** (`0x5E108`), on the channel of endpoint 2 and with its flag, so not at the same time:
  flush the FIFO; add the length to `rUDC_EP12DMA` (+0x0), write the address, set bit 28; clear
  bit 25 of `rUDC_IRQ_FLAG` (+0x88) and enable it; set bit 31, then bit 0 of +0x584 and of +0x580.
- Bits 13 and 14 of `rNEWEP_IF` belong to it too: the driver enables them (`0x5E240`, `0x5E208`) and
  reports each as an event of its own, next to that of bit 12 (`0x5CB1C`). Their meaning is not
  known.
- **Nothing is received** (*seen*). Isochronous packets of 96 bytes, one each millisecond at high
  speed, were sent to every endpoint number except 0 and 2, in the alternate settings 1 to 7 of
  interface 3, then of 4; with the processor, then by DMA. The endpoint does get enabled: bit 0 of
  +0x580 stays 1, and the DMA waits with its whole length. `rNEWEP_IF` stays 0. This does not prove
  that the endpoint is absent: something else may have to be enabled, and other packet sizes, full
  speed and other types of endpoint were not tried.
- To end a DMA that waits, writing 0 to `rUDC_EP12DMA` is not enough: it still read `0x90000060`
  after that (*seen*). Setting bit 29 flushes it.

### Flags

| Bit | `rDLCIF_UDLC` |
|---|---|
| 0, 19 | Bus reset begins; ends (*Generalplus SDK*, *seen*: 50 ms later) |
| 2 | SETUP packet received |
| 3, 4 | Endpoint 0: packet received; packet sent |
| 6, 7 | Endpoint 1: packet sent. Endpoint 2: packet received |
| 14, 20, 22 | Endpoints 3, 4, 6: packet sent |
| 15 | Endpoint 1: DMA done |
| 16, 17 | Suspend, resume |
| 18 | Configuration set |
| 21, 24 | Endpoint 5: packet sent; DMA done |
| 23, 25 | Endpoint 7: packet sent; DMA done |

Interrupt line `0x35`, for the four pairs of flag and enable registers.

## Start, connect, disconnect

1. Clear bits 8 and 15 of `rSYS_CTRL_NEW` (`0xD0000008`): the transceiver is on. The BootROM clears
   bit 8 only. The stock firmware waits 10 ms.
2. `rUDCCS_UDC` (+0x80): set bit 18, poll it until it is 0, then set bit 31.
3. Flush the FIFO of endpoint 5: set, then clear, bit 1 of `rEP5CTL` (+0x140). Flush the DMA FIFO.
4. `rUDC_EP12DMA` (+0x0) = `0x08000000`. `rUDC_IRQ_ENABLE` (+0x84) = 0. `rUDLC_SET2` (+0x3C0) = 1.
   Set bits 2, 4 and 5 (`0x34`) of `rUDLC_SET0` (+0x3B0). Set bit 0 of `rUDLC_SET1` (+0x3B4), and
   bit 4 for full speed only.
5. `rEP0_CTRL` = `0x20`, `rUDC_STALL_CTRL` (+0x3BC) = `0x3700`, `rEP0_CNTR` (+0x350) = 0; set bit 2
   of `rEP12_CTRL` (+0x330) and of +0x358.
6. Clear all flags. `rDLCIE_UDLC` (+0x404) = `0x70005`: bits 0, 2, 16, 17 and 18. `rSTANDARD_REQ_IE`
   (+0x414) = `0x303`. Set bits 15:0 of `rUDCCS_UDC`. Clear bit 0 of `rEP5CTL`, `rEP5EN` (+0x150)
   and +0x160. `rEP12_CTRL` = 0, `rUDC_AS_CTRL` (+0x334) = 0.
7. Clear bit 0 of `rUDLC_SET0`, then bit 31 of `rUDCCS_UDC`: **the host detects the device**.
8. The stock firmware then writes the [transceiver's registers](#transceiver); the BootROM does not.

**To disconnect**: set bit 2 of `rUDLC_SET1` and bit 0 of `rUDLC_SET0` (*read*, in a function that
nothing calls; the webcam's initialisation does the same, then connects again); set bit 31 of
`rUDCCS_UDC` (*read*, done once a host has been told from a charger). To shut USB down, the stock
firmware sets bits 8 and 15 of `rSYS_CTRL_NEW`.

**On a bus reset**: disable the bulk endpoints; write `0x08000000` to their DMA register, set its
bit 29 and poll bit 30 until it is 1; `rDLCIE_UDLC` = `0x70005` again; abandon any control transfer.
The stock firmware does so for the pairs 1, 2 and 8, 9, the BootROM for the first.

## Control pipe

Bits of `rEP0_CTRL` (+0x34C): bit 0: direction, 1 = IN, 0 = OUT; bits 2:1: not 0 when a SETUP packet
has been received; bit 3: write 1 to send the packet; bit 4: 1 while its transmission is pending;
bit 5: write 1 to release the received packet; bit 6: 1 when a packet has been received; bit 8: 1
enables the endpoint, 0 disables it. Flags are those of `rDLCIF_UDLC` (+0x400), enabled in
`rDLCIE_UDLC` (+0x404).

- **SETUP stage**: flag 2, and bits 2:1 not 0. Read `rEP0_SETUP_FIFO` (+0x348) twice.
- **To send a packet**, up to 64 bytes: set bit 0; `rEP0_CNTR` (+0x350) = 0; for each word, write
  the byte enables to `rEP0_VB` (+0x340), then the word to `rEP0_FIFO` (+0x354); `rEP0_CNTR` =
  length; clear flag 4 and enable it; set bits 3 and 8. When flag 4 is set, bit 4 is 0 and the
  packet has been sent. A zero-length packet is the same without data.
- **To receive one**: set bit 5; clear bit 0; clear flag 3 and enable it; set bit 8. When flag 3 is
  set and bit 6 too, read `rEP0_CNTR` and the data, then set bit 5.
- The stock firmware (`0x5C74C`) and the BootROM (`0x2C24`) read bit 6 after flag 3, and do nothing
  if it is 0 (*read*). At high speed the flag was never set without it (*seen*).
- **At high speed, data of more than one packet from the host are not received correctly**: every
  packet that another one follows reads as zeros, with its length correct, whatever the order of
  the reading, bit 5 and bit 8 (*seen*). A single packet is always correct, and so are responses of
  any length. The cause is [not known](../open-questions.md). At full speed, requests of 4096 bytes
  are correct (*seen*).
- **One packet each time bit 8 is set**: when flag 3 or 4 is set, the stock firmware clears it and
  clears bit 8, before anything else (*read*). It serves the SETUP flag first, one flag per
  interrupt, so data that arrive right after a SETUP packet are served by the next interrupt
  (*read*).
- **The status stage is the program's**: after the last IN data, receive a zero-length packet; after
  the OUT data, or with no data stage, send one.
- **To stall a request**: set bit 0 of `rUDC_STALL_CTRL` (+0x3BC). Nothing in the programs clears
  the stall: the next SETUP packet does (*inferred*).

A response shorter than requested, whose length is a multiple of 64, ends with a zero-length packet.

## Bulk pipes

Bits of `rEP12_CTRL` (+0x330): bit 0: described below; bit 2: write 1 to flush the FIFO; bit 3:
write 1 to release the received packet; bit 4: write 1 when the packet to send is complete; bit 5: 1
while a transmission is pending; bit 6: 1 when a packet has been received (both *Generalplus SDK*);
bits 8 and 9: 1 enables endpoint 1 (bit 8) or 2 (bit 9), 0 disables it; bits 11:10: directions
(*Generalplus SDK*).

**To disable both**: set bit 0, clear bits 11:8, clear bit 0. While bit 0 is 0 an endpoint disables
itself after each packet (*Generalplus SDK*, "auto clear enable"; it agrees: no program guards
against a second packet).

- **To send a packet** without DMA: disable both; set bit 2; set bit 0 of `rUDC_AS_CTRL` (+0x334);
  set bit 8; for each word, write the byte enables to `rEP12_VB` (+0x398) and the data to
  `rEP12_PIPO` (+0x370); clear flag 6 of `rDLCIF_UDLC` (+0x400) and enable it; set bit 4. The flag
  is set when the host has received the packet.
- **To receive one**: disable both; `rUDC_EP12DMA` (+0x0) = `0x08000000`; set bit 0 of
  `rUDC_AS_CTRL`; set bit 2; clear flag 7 and enable it; set bit 9. When the flag is set, read the
  length, then the data, writing the byte enables before each word, then set bit 3.

Packets longer than 64 bytes only if bit 1 of `rUDC_STATUS` is 0.

## DMA

Bits of `rUDC_EP12DMA` (+0x0): bits 23:0: length; bit 27: 1 allows a write to the length
(*Generalplus SDK*); bit 28: direction, 1 = to memory, 0 = from memory; bit 29: write 1 to flush the
DMA FIFO; bit 30: 1 when the flush is done; bit 31: write 1 to start. Addresses are aligned to 4
bytes. Both programs use it for multiples of 512 bytes only. The length counts down to 0
(*inferred*: the next one is written with an OR).

Endpoint 1 sends with DMA if bit 0 of +0x160 is 0; endpoint 5 has the same channel if it is 1.

- **To send**: disable both bulk endpoints; clear bit 0 of +0x160; set bit 2, then bit 8, of
  `rEP12_CTRL` (+0x330); set bit 0 of `rUDC_AS_CTRL` (+0x334); write the address to `rUDC_EP12DA`
  (+0x4), then the length; clear bit 28; clear flag 15 of `rDLCIF_UDLC` (+0x400) and enable it; set
  bit 31.
- **To receive**: disable both; `rUDC_EP12DMA` = `0x08000000`; set bit 29, poll bit 30 until it is
  1; set bit 2 of `rEP12_CTRL`; set bit 0 of `rUDC_AS_CTRL`; write the address, then the length; set
  bit 28; clear flag 25 of `rUDC_IRQ_FLAG` (+0x88) and enable it; set bit 31; then set bit 9 of
  `rEP12_CTRL`.

**Write `0x08000000` to `rUDC_EP12DMA` before the length**, and the start bit last. This write
clears the start bit and the direction together, so that the length is never written while they
still have the values of the transfer before. The stock firmware does so to receive; to send, it
only ORs the length into the register, and relies on bit 31 being 0 again after a transfer (*read*).
Whether a length written while bit 31 is 1 starts a transfer, as on a channel of the [DMA
controller](dma.md#channel-left-enabled-after-a-transfer), is not known.

## Speed

The controller negotiates the speed by itself in the bus reset: neither program has code for it
(*read*). High speed is allowed while bit 4 of `rUDLC_SET1` (+0x3B4) is 0, and the result is in bit
1 of `rUDC_STATUS` (+0x3B8). DMA is the same at both speeds.

High speed is reached with the six [transceiver](#transceiver) settings or without them (*seen*).
The DMA throughput is some 42 MB/s to the host and 43 from it at high speed, 1.15 and 0.96 at full
speed, with transfers of 65536 bytes, and all data are right (*seen*). The bus has the new speed 2.3
ms after the start of its reset (*seen*). How that was measured:
[usb-high-speed.md](../../notes/usb-high-speed.md).

## Isochronous video

Endpoint 5 sends JPEG frames for the USB video class. The program gives the controller a whole JPEG
file by DMA. The controller splits the file into packets and prepends the 12-byte header of the
video class to each (*inferred* from the names and from the working webcam).

The sequences are those of the stock firmware's webcam (*read*).

**Once, at initialisation**: +0x28 = `0x80030100`; `rEP5EN` (+0x150) = 1; `rEP5HDLEN` (+0x144) = 12;
`rEP5HDCTRL` (+0x14C) = 3; +0x200 = 4.

**To send a frame:**

1. If a frame was sent before, poll bit 1 of `rEP5FRAMCTL` (+0x148) until it is 0.
2. Flush the FIFO: set, then clear, bit 1 of `rEP5CTL` (+0x140).
3. Write 1 to `rEP5FRAMCTL`: a frame begins.
4. Set bit 0 of +0x160: endpoint 5 has the DMA channel that it shares with endpoint 1.
5. Write the address of the JPEG file to `rUDC_EP12DA` (+0x4). OR its length into `rUDC_EP12DMA`
   (+0x0), then clear bit 28. The length need not be even (*run*: `0x54F5`).
6. Write 1 to clear flag 24 of `rDLCIF_UDLC` (+0x400), and enable it in `rDLCIE_UDLC` (+0x404).
7. Set bit 31 of `rUDC_EP12DMA`: the DMA starts.
8. When flag 24 is set, the DMA is done. Disable the flag and clear it. Clear flag 21, then poll it
   until it is 1: one more packet has been sent.
9. Write 2 to `rEP5FRAMCTL`: the frame ends. Bit 1 reads 1 until the end has been sent (*inferred*
   from step 1).

**To abort a frame**: set, then clear, bit 1 of `rEP5CTL`; clear bit 31 of `rUDC_EP12DMA`, set its
bit 29, and poll its bit 30 until it is 1.

**No register is given the packet size** (*read*). The controller must derive it from the alternate
setting of interface 1, bits 7:4 of `rEPIFALTIF` (+0x174) (*inferred*). The stock firmware's
descriptor has 256, 512 and 1024 bytes for the settings 1, 2 and 3, and 512 for setting 3 at full
speed.

## Isochronous sound

Endpoint 7 is meant to send sound. **It was only seen to send empty packets**: what makes it send
its data is [not known](../open-questions.md#chip). The stock firmware has code for it, which
nothing calls.

| Offset | Name | Meaning |
|---|---|---|
| 0x1C0 | `rEP7CTL` | Control of endpoint 7. Bit 0: 1 enables the endpoint, 0 disables it. Bit 3: the data are valid; it stays 1 after a packet (*seen*). Bit 7: write 1, then 0, to flush the FIFO. Bits 15:12: alternate setting of interface 3, as in `rEPIFALTIF` (*seen*) |
| 0x1C4, 0x1C8 | `rEP7RPTR`, `rEP7WPTR` | Read pointer (+0x1C4) and write pointer (+0x1C8) of the FIFO, in bytes. The write pointer is `0x2C` after 44 bytes; the read pointer was always 0 (*seen*) |
| 0x1CC, 0x1D0 | `rEP7FIFO`, `rEP7VB` | Data, 4 bytes at a time (+0x1CC), and the byte enables of each word (+0x1D0), one bit for each byte: 1 = the byte is valid |

The sequences of the stock firmware (*read*):

- **To send a packet with the processor**: set bits 0 and 3 of `rEP7CTL`; set, then clear, its bit
  7; write the data; clear flag 23 of `rDLCIF_UDLC` (+0x400) and enable it.
- **To send by DMA**: set bits 0 and 3 of `rEP7CTL`; write the address to `rUDC_EP7DA` (+0xC); OR
  the length into `rUDC_EP7DMA` (+0x8), then set its bit 31; clear flag 25 of `rDLCIF_UDLC` and
  enable it.
- **To flush**: set, then clear, bit 7 of `rEP7CTL`; `rUDC_EP7DMA` = 0; set its bit 30 and poll that
  bit until it is 0.
- **To stop**: clear bits 0 and 3 of `rEP7CTL`.

What they do at full speed, with the alternate settings 1 and 5 of interface 3 (*seen*):

- The FIFO accepts no data while bit 0 of `rEP7CTL` is 0.
- While the host reads the endpoint, flag 23 is set once in each USB frame, but the host gets no
  data, with either sequence. So the controller sends empty packets (*inferred*).
- A DMA transfer of 1024 bytes stops after 288 bytes, and flag 25 is not set: the FIFO is full
  (*inferred*).

The stock firmware reads the alternate setting of interface 3 for sound. The descriptors of the
*Generalplus SDK* have endpoint 7 in setting 5 of interface 3, with 256 bytes and interval 4, 1 ms
at high speed.

## Transceiver

To write a register: `rUDPHYI2CDR` (+0x24) = index << 8 | value, `rUDPHYI2CCR` (+0x20) = 7, poll its
bit 0 until it is 0. To read: `rUDPHYI2CDR` = index << 8, `rUDPHYI2CCR` = 5; the value is in bits
7:0. The stock firmware writes, after each initialisation: 1 = `0x3B`, `0xC` = `0x83`, `0xE` =
`0x79`, `0x15` = `0xC`, `0x16` = 0, `0x18` = 5. Their meaning is not known. After it was off they
are `0x1B`, `0x83`, `0x7A`, `0xE`, 1 and 8, and high speed works with those too; while it is off,
all registers read `0xFF` (*seen*).

## Charger or computer

The [power input](clocks-power.md#power-inputs) shows a cable, but the hardware does not tell a host
from a charger. The stock firmware starts the controller and waits 2 s: a SETUP packet means a host,
none a charger (*run*, *read*): [notes](../../notes/firmware.md#the-charger).

## While the transceiver is off

Do not access the controller while its transceiver is off, not in an interrupt handler either: a CPU
that did so hung, or the camera left USB (*seen*; that the access is the cause is *inferred*,
[open](../open-questions.md#chip)).

## Download mode from a program

A program can go to the [BootROM's download mode](boot.md#download-mode-from-a-program),
`1b3f:8006`, but has more to do first than what follows. The BootROM's initialisation of the
controller assumes two bits to be in their power-on state: bit 15 of `rSYS_CTRL_NEW` (it clears bit
8 only) and bit 2 of `rUDLC_SET1` must be 0, or the host detects nothing (*read*, *run*). A program
that has disconnected must clear both first.

**Sources.** Stock firmware: `0x5C5E8` (bus reset), `0x5C67C` (SETUP flag first), `0x5C704` (flag 2
ignored), `0x5C990`, `0x5CB1C`, `0x5E9A0` (flags), `0x5CD5C` to `0x5CF7C` (control pipe), `0x5CFD0`
to `0x5D4C0` (endpoints 1 and 2), `0x5D4F4` to `0x5DB6C` (8 to 11), `0x5DBC8` to `0x5DD38` (3, 4,
6), `0x5DDF0` to `0x5E060` (5, 7), `0x5E108` to `0x5E25C` (sound received), `0x5E2F0`, `0x5E318`,
`0x5E784` (transceiver), `0x5E404` (interrupt), `0x5E4B8`, `0x5E4E8`, `0x5E508`, `0x5E700`,
`0x5E714` (start and stop), of which `0x5E4B8` and `0x5E700` (disconnect), `0x5E5F0` and `0x5E604`
(interrupts enabled, cable detection), `0x10824` to `0x10CB4` (requests), of which `0x10B2C` and
`0x10BB4` (bit 8 cleared), `0x231CC`, `0x10AFC` and `0x64C18` (charger or host), `0x1EB68` and
`0x5DEFC` (isochronous video), of which `0x5C89C` (flags 24 and 21), `0x5DEE0` (end of a frame) and
`0x5DE9C` (abort), `0x5E060` (sound by the processor), `0x5E008` (by DMA), `0x5DFBC` (flush),
`0x5E04C` (stop), `0x5DFA8` (interface 3), `0x1EA50` (webcam's control data), `0xAD908` and
`0xAD93C` (descriptors). BootROM: `0x2B58` (bus reset) to `0x31F0`, of which `0x2BFC` (flag 2
ignored) and `0x314A` (initialisation), `0x3206` (interrupts enabled), `0x3216` (cable detection),
`0x634` to `0x8CC`, `0x49C0` (descriptors).
