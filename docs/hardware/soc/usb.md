# USB

`0xD1100000`, a device controller for high speed (480 Mbit/s) and full speed (12 Mbit/s). It works
at high speed with the stock firmware, at full speed in the BootROM's download mode (*seen*).

| ID | When | What |
|---|---|---|
| `1b3f:2002` | Stock firmware, no card | Webcam, MJPEG 1280 x 720 |
| `1b3f:8301` | Stock firmware, a card in | The card as a disk, and vendor commands |
| `1b3f:8006` | BootROM | Download mode |

What the camera does over USB: [usb-and-card.md](../../notes/usb-and-card.md). The commands:
[firmware.md](../../notes/firmware.md#unlocking-the-usb-memory-commands).

Names are those of the *SDK*'s `udc_s220.h`, whose addresses and bits all fit what the BootROM and
the stock firmware do with them. Unless marked otherwise, uses and orders below are *read* in both.

## Endpoints

**Number, direction and type are fixed by the hardware**; the descriptors must follow it.

| Endpoint | Type | Largest packet | Known |
|---|---|---|---|
| 0 | Control | 64 | *seen*, both programs |
| 1 in, 2 out | Bulk, one pair | 512; 64 at full speed | *seen*, the disk of both; at full speed with the SDK's driver too, 629 kB/s on 2 |
| 3 in | Interrupt | 64 | the webcam's descriptor names it; no use of it was found |
| 4 in | Interrupt | 32 | *read* in driver code that nothing calls |
| 5 in | Isochronous, video | 1024 in the webcam's descriptor; queue of 4096 (*SDK*) | *seen*, the webcam |
| 6 in | Interrupt | 8 | *seen* to carry packets, with the SDK's driver |
| 7 in | Isochronous, sound | queue of 256 (*SDK*) | as 4 |

**The pairs 8, 9 and 10, 11 of the *SDK* are not on this chip**: their registers read 0 and nothing
passes (*seen*). The stock firmware has code for both, and nothing calls it, but that each bus reset
empties the DMA of 8 and 9 and waits for bit 30 of `rEP89_DMA`: since the disk works, that comes
(*inferred*). So the camera receives data on endpoint 2 and in control requests only:
the [pipe that receives sound](#pipe-that-receives-sound) was not seen to work.

There is no interrupt endpoint out.

**One queue for the two directions of a bulk pair.** Both programs use them in turn: they stop both
and empty the queue before each transfer. So a packet that waits for the computer on endpoint 1
keeps endpoint 2 closed, and one that was received must be read before anything is sent.

## What the controller answers by itself

The program gets a set-up packet for the requests below and no others. Neither program has code for
the rest of the standard requests, and both work (*read*, so *inferred*): the controller answers
them, and tells of some.

| Request | Who answers | What the program sees |
|---|---|---|
| `GET_DESCRIPTOR`, class and vendor requests | the program | `EP0S` in `rDLCIF_UDLC`, 8 bytes in `rEP0_SETUP_FIFO` |
| `SET_ADDRESS` | the controller | `rSTANDARD_REQ_IF` bit 8; the address in `rUDC_ADDR`, bits 6:0 |
| `SET_CONFIGURATION` | the controller | `rDLCIF_UDLC` bit 18: the time to start the bulk pipes |
| `SET_INTERFACE`, `GET_INTERFACE` | the controller | `rSTANDARD_REQ_IF` bit 9; the setting in `rEPIFALTIF`, 4 bits for each interface. Settings 8 to 14 are refused, 1 to 7 are taken (*seen*), probably by the controller itself (*inferred*) |
| `CLEAR_FEATURE` | the controller | `rSTANDARD_REQ_IF` bit 0 endpoint 0, bit 1 another |
| `SET_FEATURE`, `GET_STATUS`, `GET_CONFIGURATION` | the controller | nothing is enabled for them |

Both programs do nothing at all if another standard request reaches them. They also ignore flag 2
while bits 2:1 of `rEP0_CTRL` are 0 (`0x5C704`, BootROM `0x2BFC`), so it may come without a packet
for the program (*inferred*).

After `CLEAR_FEATURE` for a bulk endpoint, the BootROM does not start its pipe again. Whether the
controller switches the pipe off then is not known.

## Registers

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4 | `rUDC_EP12DMA`, `rUDC_EP12DA` | [DMA](#dma) of endpoints 1, 2 and 5, address |
| 0x8, 0xC | `rUDC_EP7DMA`, `rUDC_EP7DA` | The same for endpoint 7 |
| 0x10 | `rEP89_DMA` | Of a pair that is [not there](#endpoints): 29 and 30 only |
| 0x20, 0x24 | `rUDPHYI2CCR`, `rUDPHYI2CDR` | [Transceiver's registers](#transceiver) |
| 0x80 | `rUDCCS_UDC` | 15:0 how often the cable is looked at (*SDK*), all set at start; 18 reset, 0 when done; 31 disconnect. *SDK*: 16 and 17 cable present; 26, 27 force a connection, a disconnection; 28, 29 transceiver not suspended; 30 its clock |
| 0x84, 0x88 | `rUDC_IRQ_ENABLE`, `rUDC_IRQ_FLAG` | DMA to memory done: 25 endpoint 2. *SDK*: 24 cable changed; 26, 27 forced connection, disconnection done; 28 sound. Enabled at start: `0x0F000000` (`0x5E5F0`), BootROM `0x0D000000` (`0x3206`) |
| 0x174 | `rEPIFALTIF` | Alternate setting of interface n in bits 4n+3:4n |
| 0x330 | `rEP12_CTRL` | [Bulk pipes](#bulk-pipes) 1 and 2 |
| 0x334 | `rUDC_AS_CTRL` | 0 the two halves of the queue change over by themselves; 2 which half is current |
| 0x340 | `rEP0_VB` | Which bytes of a word of `rEP0_FIFO` count, a bit each |
| 0x348 | `rEP0_SETUP_FIFO` | The set-up packet: read twice, 4 bytes each |
| 0x34C | `rEP0_CTRL` | [Control pipe](#control-pipe) |
| 0x350, 0x354 | `rEP0_CNTR`, `rEP0_FIFO` | Length and data of a packet, both directions |
| 0x368, 0x36C | `rEP12_CNTRL`, `rEP12_CNTRH` | Length received, low and high bytes, if bit 2 of +0x334 is 1 |
| 0x370, 0x398 | `rEP12_PIPO`, `rEP12_VB` | Data, 4 bytes at a time; which of them count |
| 0x39C, 0x3A0 | `rEP12_POCNTL`, `rEP12_POCNTH` | Length received if bit 2 of +0x334 is 0 |
| 0x3B0 | `rUDLC_SET0` | 0 soft disconnect; 2, 4 and 5 are set at start. *SDK*: 1 resume; 2, 3 not suspended; 4 the processor can wake the bus; 5 disconnect when suspended |
| 0x3B4 | `rUDLC_SET1` | 0 self powered; 2 set with the soft disconnect; 4 full speed only. *SDK*: 1 remote wake-up; 3 disconnect without a cable; 6 no chirp |
| 0x3B8 | `rUDC_STATUS` | 1 full speed; 6 configured (*seen*); 5 the bus is not suspended: it fell when the plug lost contact, 0.1 to 0.2 s before the bus reset (*seen*), though the *SDK* calls it suspended; *SDK*: 0 cable, but it read 0 with the cable in (*seen*); 7 connected |
| 0x3BC | `rUDC_STALL_CTRL` | Stall: 0 endpoint 0, 1, 2, 3 those endpoints; 8 more ends it |
| 0x3C0 | `rUDLC_SET2` | 0 endpoint 3 is supported; set at start |
| 0x3F4 | `rUDC_ADDR` | 6:0 the device's address |
| 0x400, 0x404 | `rDLCIF_UDLC`, `rDLCIE_UDLC` | [Flags](#flags) (write 1 to clear) and enable |
| 0x410, 0x414 | `rSTANDARD_REQ_IF`, `rSTANDARD_REQ_IE` | [Requests answered](#what-the-controller-answers-by-itself), likewise. The programs enable 0, 1, 8, 9 |
| 0x420, 0x424 | `rNEWEP_IF`, `rNEWEP_IE` | Endpoints that are not on this chip, and the pipe at +0x580, likewise |
| 0x580 to 0x590 | | [Pipe that receives sound](#pipe-that-receives-sound) |

| Interrupt endpoint | Control | Data | Bytes that count | Sent |
|---|---|---|---|---|
| 3 | 0x374 `rEP3CS` | 0x37C `rEP3DP` | 0x380 `rEP3VB` | `rDLCIF_UDLC` 14 |
| 4 | 0x100 `rEP4CS` | 0x108 `rEP4DP` | 0x10C `rEP4VB` | `rDLCIF_UDLC` 20 |
| 6 | 0x180 `rEP6CS` | 0x188 `rEP6DP` | 0x18C `rEP6VB` | `rDLCIF_UDLC` 22 |

To send on one: write the data, then set bits 0 and 3 of its control register.

### Pipe that receives sound

The stock firmware's driver has code for it, which nothing calls, and the *SDK* does not name it.
**Nothing was ever received with it** (*seen*, below). All of the table is *read*.

| Offset | Meaning |
|---|---|
| 0x580 | 0 on |
| 0x584 | 0 by DMA; 3 empties the queue: set, then clear |
| 0x588 | 8:0 length received |
| 0x590 | Data, 4 bytes at a time |

At rest all words from +0x500 to +0x5FF read 0 but +0x590, which read `0x1E618B2C` (*seen*): so
something is there, probably the data of a queue (*inferred*).

- **To receive a packet with the processor** (`0x5E188`): empty the queue; clear bit 12 of
  `rNEWEP_IF` and enable it; set bit 0 of +0x580. When the flag comes, disable it, read the length
  (`0x5E1C8`), then the data (`0x5E1DC`, which takes multiples of 4 bytes only).
- **By DMA** (`0x5E108`), on the channel of endpoint 2 and with its flag, so not beside it: empty
  the queue; add the length to `rUDC_EP12DMA`, write the address, set bit 28; clear bit 25 of
  `rUDC_IRQ_FLAG` and enable it; set bit 31, then bit 0 of +0x584 and of +0x580.
- Bits 13 and 14 of `rNEWEP_IF` belong to it too: the driver enables them (`0x5E240`, `0x5E208`) and
  reports each as an event of its own, next to that of bit 12 (`0x5CB1C`). Their meaning is not
  known.
- **Nothing comes** (*seen*). Isochronous packets of 96 bytes, one each millisecond at high speed,
  were sent to every endpoint number but 0 and 2, in the settings 1 to 7 of interface 3, then of
  4; with the processor, then by DMA. The pipe does switch on: bit 0 of +0x580 stays 1, and the
  DMA waits with its whole length. `rNEWEP_IF` stays 0. That the pipe is absent is not proved:
  something else may have to be switched on, and other packet sizes, full speed and other types of
  endpoint were not tried.
- To end a DMA that waits, 0 in `rUDC_EP12DMA` is not enough: it still read `0x90000060` after that
  (*seen*). Bit 29 empties it.

### Flags

| Bit | `rDLCIF_UDLC` |
|---|---|
| 0, 19 | Bus reset begins; ends (*SDK*, *seen*: 50 ms later) |
| 2 | Set-up packet |
| 3, 4 | Endpoint 0: packet received; packet sent |
| 6, 7 | Endpoint 1: packet sent. Endpoint 2: packet received |
| 14, 20, 22 | Endpoints 3, 4, 6: packet sent |
| 15 | Endpoint 1: DMA done |
| 16, 17 | Suspend, resume |
| 18 | Configuration set |
| 24 | Endpoint 5: DMA done |
| 23, 25 | Endpoint 7: packet sent; DMA done |

Interrupt line `0x35`, for the four pairs of flag and enable registers.

## Start, connect, disconnect

1. Clear bits 8 and 15 of `rSYS_CTRL_NEW`, `0xD0000000+0x8`: the transceiver is on. The BootROM
   clears bit 8 only. The stock firmware waits 10 ms.
2. `rUDCCS_UDC`: set 18, wait until it is 0, then set 31.
3. Empty the queue of endpoint 5: set then clear bit 1 of +0x140. Empty that of the DMA.
4. `rUDC_EP12DMA` = `0x08000000`. `rUDC_IRQ_ENABLE` = 0. `rUDLC_SET2` = 1. `rUDLC_SET0` |= `0x34`.
   `rUDLC_SET1` |= 1, with bit 4 for full speed only.
5. `rEP0_CTRL` = `0x20`, `rUDC_STALL_CTRL` = `0x3700`, `rEP0_CNTR` = 0; set bit 2 of `rEP12_CTRL`
   and of +0x358.
6. Clear all flags, enable 0, 2, 16, 17 and 18 of `rDLCIE_UDLC` (`0x70005`), and `0x303` in
   `rSTANDARD_REQ_IE`. Set bits 15:0 of `rUDCCS_UDC` (`0x5E604`, BootROM `0x3216`). Clear bit 0 of
   +0x140, +0x150 and +0x160. `rEP12_CTRL` = 0, `rUDC_AS_CTRL` = 0.
7. Clear bit 0 of `rUDLC_SET0`, then bit 31 of `rUDCCS_UDC`: **the computer sees the device**.
8. The stock firmware then writes the [transceiver](#transceiver); the BootROM does not.

**To disconnect**: set bit 2 of `rUDLC_SET1` and bit 0 of `rUDLC_SET0` (*read*, `0x5E4B8`, a
function that nothing calls; the webcam's start does the same, then connects again); set bit 31 of
`rUDCCS_UDC` (*read*, `0x5E700`, done once a computer has been told from a charger). To leave USB
for good, the stock firmware sets bits 8 and 15 of `rSYS_CTRL_NEW`.

**On a bus reset**: stop the bulk pipes; write `0x08000000` to their DMA registers, set bit 29 and
wait for bit 30; write `0x70005` to `rDLCIE_UDLC` anew; forget any control transfer. The stock
firmware does so for the pairs 1, 2 and 8, 9 (`0x5C5E8`), the BootROM for the first (`0x2B58`).

## Control pipe

`rEP0_CTRL`: 0 direction, 1 = in; 2:1 a set-up packet is there; 3 send the packet; 4 it is not sent
yet; 5 the received packet is taken; 6 a packet was received; 8 on.

- **Set-up**: flag 2, and bits 2:1 not 0. Read `rEP0_SETUP_FIFO` twice.
- **To send a packet**, up to 64 bytes: set bit 0; `rEP0_CNTR` = 0; for each word, write which bytes
  count, then the word; `rEP0_CNTR` = length; clear flag 4 and enable it; set bits 3 and 8. When
  flag 4 comes, bit 4 is 0 and the packet has gone. An empty packet is the same without data.
- **To receive one**: set bit 5; clear bit 0; clear flag 3 and enable it; set bit 8. When flag 3
  comes with bit 6 set, read `rEP0_CNTR` and the data, then set bit 5.
- The stock firmware (`0x5C74C`) and the BootROM (`0x2C24`) look at bit 6 after flag 3, and do
  nothing if it is 0 (*read*). At high speed the flag did not come without it (*seen*).
- **At high speed, data of more than one packet from the computer are not received rightly**: every
  packet that another one follows reads as zeros, with its length right, whatever the order of the
  reading, bit 5 and bit 8 (*seen*). One packet is always right, and so are answers of any length.
  The cause is [not known](../open-questions.md). At full speed requests of 4096 bytes are right
  (*seen*).
- **One packet for each opening**: when flag 3 or 4 comes, the stock firmware clears it and clears
  bit 8, before anything else (*read*, `0x10B2C`, `0x10BB4`). It takes the set-up packet's flag
  first, one flag for each interrupt, so data that come right after a set-up packet wait for the
  next one (*read*, `0x5C67C`).
- **The status stage is the program's**: after the last data in, receive an empty packet; after the
  data out, or with no data, send one.
- **To refuse**: set bit 0 of `rUDC_STALL_CTRL`. Nothing in the programs ends it: the next set-up
  packet does (*inferred*).

An answer shorter than asked for, whose length is a multiple of 64, ends with an empty packet.

## Bulk pipes

`rEP12_CTRL`: 0 see below; 2 empty the queue; 3 the received packet is taken; 4 the packet to send
is complete; 5 and 6 a packet waits to be sent, was received (*SDK*); 8 endpoint 1 on; 9 endpoint 2
on; 11:10 directions (*SDK*).

**To stop both**: set bit 0, clear the two *on* bits and the two above them, clear bit 0. While
bit 0 is 0 a pipe switches itself off after each packet (*SDK*, "auto clear enable"; it fits: no
program guards against a second packet).

- **To send a packet** without DMA: stop both; set 2; set bit 0 of the halves' register; switch
  the pipe on; write which bytes count and the data, word by word; clear the flag and enable it; set
  4. The flag comes when the computer has taken the packet.
- **To receive one**: stop both; `rUDC_EP12DMA` = `0x08000000`; set bit 0 of the halves'
  register; set 2; clear the flag and enable it; switch the pipe on. When the flag comes, read the
  length, then the data, writing before each word which bytes count, then set 3.

Packets longer than 64 bytes only if bit 1 of `rUDC_STATUS` is 0.

## DMA

Bits 23:0 length, 28 to memory, 29 empties the queue, 30 that is done, 31 start; 27 allows a write
to the length (*SDK*). Addresses are multiples of 4. Both programs use it for multiples of 512 bytes
only. The length counts down to 0 (*inferred*: the next one is set with an OR).

Endpoint 1 sends with DMA if bit 0 of +0x160 is 0; endpoint 5 has the same channel if it is 1.

- **To send**: stop both pipes; clear bit 0 of +0x160; set 2, then 8, of `rEP12_CTRL`; set bit 0 of
  `rUDC_AS_CTRL`; address; length; clear 28; clear flag 15 of `rDLCIF_UDLC` and enable it; set 31.
- **To receive**: stop both; `rUDC_EP12DMA` = `0x08000000`; set 29, wait for 30; set 2 of
  `rEP12_CTRL`; set bit 0 of `rUDC_AS_CTRL`; address; length; set 28; clear flag 25 of
  `rUDC_IRQ_FLAG` and enable it; set 31; then set 9 of `rEP12_CTRL`.

## Speed

The controller negotiates the speed by itself in the bus reset: neither program has code for it
(*read*). A program allows high speed with bit 4 of `rUDLC_SET1`, and reads what came of it in bit 1
of `rUDC_STATUS`. It needs the speed for its descriptors, which the computer asks for at both speeds
(types 6 and 7), and for the largest bulk packet. DMA is the same at both.

With the SDK's driver, after a take-over from the stock firmware, high speed is reached too, with
the six [transceiver](#transceiver) settings or without them (*seen*). DMA moves some 42 MB/s to the
computer and 43 from it at high speed, 1.15 and 0.96 at full speed, with pieces of 65536 bytes, and
all data are right (*seen*). The bus has the new speed 2.3 ms after the start of its reset (*seen*).
How that was measured, and what the SDK's disk does with it:
[usb-high-speed.md](../../notes/usb-high-speed.md).

## Isochronous video

What the webcam does (*read*, `0x1EB68`, `0x5DEFC`): +0x28 = `0x80030100`, `rEP5EN` (+0x150) = 1,
`rEP5HDLEN` (+0x144) = 12, `rEP5HDCTRL` (+0x14C) = 3, +0x200 = 4. For each picture: wait until bit 1
of `rEP5FRAMCTL` (+0x148) is 0; set then clear bit 1 of `rEP5CTL` (+0x140); `rEP5FRAMCTL` = 1; bit 0
of +0x160 = 1; DMA of the whole JPEG file; then flag 24. The controller cuts it into packets and
puts the 12-byte header of the video class before each (*inferred* from the names).

## Transceiver

To write a register: `rUDPHYI2CDR` = number << 8 | value, `rUDPHYI2CCR` = 7, wait until bit 0 is 0.
To read: number << 8, then 5; the value is in bits 7:0. The stock firmware writes, after each start:
1 = `0x3B`, `0xC` = `0x83`, `0xE` = `0x79`, `0x15` = `0xC`, `0x16` = 0, `0x18` = 5. Their meaning is
not known. After it was off they are `0x1B`, `0x83`, `0x7A`, `0xE`, 1 and 8, and high speed works
with those too; while it is off, all registers read `0xFF` (*seen*).

## Charger or computer

When the [power input](clocks-power.md#power-inputs) shows a cable, the
hardware does not say which it is. The stock firmware starts the controller and waits 2 s: a set-up
packet means a computer, none a charger (*run*; `0x231CC`, `0x10AFC`, `0x64C18`, *read*):
[notes](../../notes/firmware.md#the-charger).

## Webcam or disk

The stock firmware chooses when its USB screen opens, by the state of the card, the byte at
`0xBCED3`: 0 none, 1 being prepared, 2 ready, 3 error. Only 2 gives the disk; anything else gives
the webcam, which then stays, even if the card becomes ready later (*read*, `0x2A7E4` to
`0x2A8CC`). The webcam has no bulk endpoint, so none of the vendor commands: tools that
need them find nothing to talk to.

When the camera starts with a cable and a card in, the two are in a race. In the emulator the card
is ready some 0.7 s after the start, and the USB screen opens after the start-up sound, at 4.3 s:
the disk comes. If the sound is left out, the screen opens at 0.68 s, just too early: the webcam
comes (*run*). The sound is left out only if the numbers of the flash chip are refused, and then
one time in four, at random ([firmware.md](../../notes/firmware.md#the-check-of-the-flash-chip)).
So a camera with its own flash chip should give the disk, unless its card takes more than some 4 s
to be ready (*inferred*); on the camera, how long that takes was not measured.

## Restart with a computer on the cable

After a reset, with a cable in and the power key up, the stock firmware switches itself off
(*run*; *read*, `0x20298` to `0x202C8`): it stays on only if the key is held, or for an alarm. So
a program that restarts the chip does not bring the disk back by itself. The branch at `0x202B0`
is the test of the key. A program can copy the stock firmware's image from the flash's window to
address 0 itself, as the BootROM does, write `0xEA000005` ("always") there in the copy, and jump
to 0: the disk comes back with nobody at the camera (*run*).

Two more changes in the copy, both tried in the emulator (*run*):

- **The disk, never the webcam** (words from `0x2A7E8` on, at `0x2A8B4` and from `0x2A8C0` on; the
  list is `CHANGES` in [rt.rs](../../../sdk/h92/src/rt.rs)). The USB screen waits until the card is
  ready (state 2), but for 250 looks, some 7 s, at most, and then always starts the disk. The disk's
  set-up and its vendor commands need no card, and the disk looks for one itself once a second
  (*read*, `0x50D0`, `0x10700`, `0xF644`), so a card that comes later is found (*run*). The branch
  at `0x245CC` changes too: the task that watches the card (`0x245BC`) then leaves it alone while
  USB is in use, or it would mount a card that comes late, and make folders on it, while the
  computer uses it (*run*). Without the start-up sound the disk comes 1 to 2 s after the jump with a
  card in, and after 8 s without one (*run*); the sound adds up to 4 s. On the camera, with a card
  in: four times of four, after 4.0, 4.4 and 5.1 s without the sound, 5.7 s with it (*seen*).
- **No start-up sound**: `0xE3A00000`, `0xEA000021` from `0x65B0C` on. The player of
  sounds (`0x65AF0`) then returns 0 without playing, as it does by itself for a sound left out.
  Music does not play either; [four more changes](audio.md#output) are for what does not use this
  player. The SDK makes none of these six.

An earlier change waited only in state 1. On the camera, with a card in, the restart then gave the
disk once, after 3.9 s, and the webcam twice of two when the start-up sound was left out (*seen*).
The likely cause: the screen opened while the state was still 0, before the card's first answer
(*inferred*; *run* with a card that takes 400 ms to get ready).

The state of the chip at the jump matters little: the image's first instructions set supervisor
mode with interrupts off, switch the cache off, mask the interrupts, reset the four DMA channels,
clear the variables and set all the stacks (*read*, `0x3C` to `0x150`). So a jump from an interrupt
and one from the main program start alike (*run*), and what lies above the variables, from
`0x12B000` on, need not be 0 (*run*).

Before the jump, nothing should use the controller once its transceiver is off, an interrupt
included: the two restarts that did so ended with the camera off USB (*seen*; whether that is the
cause is an [open question](../open-questions.md)).

Without the stock firmware in the flash there is nothing to copy: the
[SDK](../../../sdk/README.md) then brings a loader of its own.

## Download mode from a program

A program can go to the [BootROM's download mode](boot.md#download-mode-from-a-program),
`1b3f:8006`, but has more to do first than what follows. The BootROM's set-up of the controller
takes two switches for granted, as they are at power-on: bit 15 of `rSYS_CTRL_NEW` (it clears bit 8
only) and bit 2 of `rUDLC_SET1` must be 0, or the computer sees nothing (*read*, `0x314A`; *run*). A
program that has disconnected must clear both first.

**In the emulator**: control, bulk and interrupt pipes, their DMA, and a computer that enumerates
the device and does transfers. The disk and the webcam of the stock firmware enumerate, and so
does the BootROM's disk, with the identifiers, sizes and strings *seen* on the camera, the jumbled
serial number `eEGENARPLUL-SSMC` included. The computer refuses packet sizes that USB does not allow
at the speed of the bus. It sends 512 bytes each 12 microseconds at high speed, as *seen*; on
endpoint 0 the next packet, or a refused one, comes after 1 (*guess*). Isochronous video, suspend by
an idle bus and the transceiver's registers are not modelled.

**Sources.** Stock firmware: `0x5C5E8` (bus reset), `0x5C67C`, `0x5C990`, `0x5CB1C`, `0x5E9A0`
(flags), `0x5CD5C` to `0x5CF7C` (control pipe), `0x5CFD0` to `0x5D4C0` (endpoints 1 and 2),
`0x5D4F4` to `0x5DB6C` (8 to 11), `0x5DBC8` to `0x5DD38` (3, 4, 6), `0x5DDF0` to `0x5E060` (5, 7),
`0x5E108` to `0x5E25C` (sound received), `0x5E2F0`, `0x5E318`, `0x5E784` (transceiver), `0x5E404`
(interrupt), `0x5E4B8`, `0x5E4E8`, `0x5E508`, `0x5E700`, `0x5E714` (start and stop), `0x10824` to
`0x10CB4` (requests), `0x1EA50` (webcam's control data), `0xAD908` and `0xAD93C` (descriptors).
BootROM: `0x2B58` to `0x31F0`, `0x634` to `0x8CC`, `0x49C0` (descriptors).
