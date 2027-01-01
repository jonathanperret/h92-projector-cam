# USB at high speed, and the disk of our firmware

**State**: the driver and its DMA have worked at high speed on the camera, with a probe
([results](#on-the-camera-2026-12-30)). The H92 SDK's disk uses them, and works on the camera too
([results](#the-disk-on-the-camera)). The link, the serial port, the loader and the rescue program
stay at full speed. Registers: [usb.md](../hardware/soc/usb.md).

## Why the disk needs it

With the H92 SDK's disk at full speed on the camera, macOS did not show a card of 31 GB (*seen*):

- The disk gave 388 kB/s. macOS read some 7.7 MB, presumably the card's file allocation table.
- After exactly 20 s macOS gave up, "unable to mount", status `0x16`, and the volume went.
- The stock firmware's disk, at high speed, is there at once with the same card.

These 7.7 MB are also what 20 s give at that speed: how much macOS wants in all is not known. Full
speed leaves little room in any case: the bulk endpoints reached 1.15 MB/s at most there, by DMA and
without a card (*seen*).

## What the disk does now

[disk.rs](../../sdk/h92/src/usb/disk.rs), with the transfers of
[long.rs](../../sdk/gpcv2247f/src/usb/long.rs):

- It describes itself for both speeds, 512 and 64 bytes a packet, and answers for the descriptors of
  types 2, 6 and 7 itself: the crate `usb-device` serves one speed only. A port or a hub with full
  speed alone gets the same disk, at that speed.
- The blocks go by DMA in parts of 32 KiB, from two buffers: the card fills one while the other is
  on its way. To the card it is the same, the other way round.
- Endpoint 2 lets one packet in for each command. The data of a write, which the computer sends
  right after it, wait until the DMA is ready for them, as with the stock firmware.
- The reset of the class gives up the transfer that runs.

In the emulator (*run*): 8 MiB in commands of 128 KiB take 0.22 s, 38.5 MB/s, and writing 36.4 MB/s;
at full speed 1.3 both ways. Our firmware's Computer page gives 8 MiB in 0.21 s. The emulated card
takes no time, so this is the speed of USB and of our code alone. On the camera the card is the
limit: one data wire at 36 MHz carries 4.5 MB/s at most, which makes 1.7 s of 7.7 MB at best
(*inferred*).

## What the stock firmware does (*read*)

1. `0x64AF4` allows high speed if bit 3 of the power unit's register `0x60` is 1 (`0x98844`), else
   full speed only. The word at `0xB3594` holds the choice, 2 or 1, and is 2 in the image. It
   decides bit 4 of `rUDLC_SET1`, and nothing else.
2. `0x5E4E8` switches the transceiver on; 10 ms; `0x5E508` does it again. `0x5E520` to `0x5E674` set
   the controller up and connect. `0x5E784` then writes the transceiver's six registers, and reads
   each back for a message. Then the interrupt is enabled.
3. The bus reset, `0x5C5E8`, has nothing for the speed: the controller negotiates it alone.
4. The speed, bit 1 of `rUDC_STATUS` (`0x5E76C`), is read for the descriptors, for the largest
   video packet (`0x1E5BC`: `0x400` or `0x200`) and when the webcam is configured (`0x1E704`).
5. Descriptors, `0x10894`: types 1, 2, 3, 6 and 7. The other speed's is the configuration with a 7
   as its type. Bulk sizes are set to 512 or 64. The qualifier: `0a 06 00 02 00 00 00 40 01 00`.
6. Bulk data, `0x5CFD0` and `0x5D160`: DMA if the length is a multiple of 512 and the address one of
   4, at either speed; the processor for the rest, 512 bytes at most. Endpoint 2 is opened for one
   transfer at a time, after the status of the one before (`0x5D3EC`), so data never comes early.
   The disk reads the card into one of two buffers while the other is on its way.

The clocks are another matter: the stock firmware sets some at its start, and our programs find them
so after a take-over. A program that starts from our own flash does not: `0xD00000E0` = `0x193E`
(`0x1188C`), `0xD000000C`, bits 13:8 of the PLL's register (`0x171D`; `0x1D` with ours) and a few
more are then not written. Whether USB at high speed needs any of them is not known
([open question](../hardware/open-questions.md)).

## On the camera, 2026-12-30

A probe for this ran once from RAM, in the place of the stock firmware: five variants, 18
measurements in each (*seen*). The probe and its tool are on the branch `sdk-usb-high`, not here.

- **High speed is reached in all four high-speed variants**, 0.3 to 0.6 s after the request, also
  with the transceiver's six registers as they are after it was off, and with the six written before
  connecting or just after. This was after a take-over: the clocks were the stock firmware's.
- `rUDC_STATUS` says full speed (`0x22`) at the start of the bus reset and high (`0x20`) 2.3 ms
  later; flag 19 of `rDLCIF_UDLC` comes 50 ms after the start: it is the end of the reset. Bit 6 is
  set once the device is configured.
- Every byte was right in every transfer that ended, 88 of 90.
- Throughput in MB/s (10^6 bytes), the longest transfer of each kind:

| Moved by | High, to the computer | High, from it | Full, to the computer | Full, from it |
|---|---|---|---|---|
| Processor, a packet at a time | 3.8 | 2.5 | 0.77 | 0.51 |
| DMA of 512 bytes, 64 KiB in all | 13.5 to 15.4 | 5.6 | 1.14 | 0.85 |
| DMA of 4096 | 35.7 to 36.3 | 7.5 to 7.6 | 1.15 | 0.87 |
| DMA of 16384 | 39.1 to 42.4 | 7.8 | 1.15 | 0.87 |
| DMA of 65536 | 41.6 to 43.2 | 43.1 to 43.2 | 1.15 | 0.96 |

- 4096 and 16384 from the computer are slow most likely because the probe compared each piece before
  it asked for the next (*inferred*).

**Two measurements timed out**: the 16 bytes of the control request that starts one were lost
(*inferred*). Our driver can report a set-up packet and its data at once, and `usb-device` then
drops the data; the stock firmware takes one event for each interrupt (`0x5C67C`), and switches
endpoint 0 off after each packet (`0x10B2C`, `0x10BB4`). The correction is in the driver
now, for [the display of macOS](mac-display.md): endpoint 0 goes off after each packet, one event is
taken at a time, and data that came with their set-up packet are kept. It has run in the emulator
only (*run*), and it changes the control requests of the link and the loader too.

## The disk on the camera

Our firmware from RAM, after a take-over from the stock firmware, its Computer page, the card of
31 GB, macOS, 2026-12-30 (*seen*):

- The files can be read 4 s after the button, at 480 Mbit/s. macOS has then read some 8.4 MB.
- A file of 4.2 MB read past the computer's cache: 4.0 MB/s, all bytes right.
- A file of 16 MB of random bytes written: 5.1 s with `sync`, 3.3 MB/s. After ejecting it and
  opening the disk again, all bytes were right. No errors or repeated commands in macOS's count.
- The link comes back after the disk is ejected.

To try still:

1. Behind a hub or a port with full speed only.
2. Once our firmware starts from the flash, with the clocks of our own start.

## Losses of the connection during copies

On 2026-12-30 the disk was lost during large copies, with the stock firmware and with ours, after
54 MB to 2.5 GB. The computer found it again within a second.

- One loss came as the computer was moved; others came when the plug at the computer's end was
  moved, with no copy going on (*seen*). The adapter there holds the cable's plug weakly.
- Our record during a loss: bit 5 of `rUDC_STATUS` falls, a bus reset follows 0.1 to 0.2 s later.
  In one the cable's input read 0 for 0.6 s too (*seen*), which no program can cause.
- So the plug is the cause (*inferred*). A long copy with a firm plug was not made.

After a loss the stock firmware's disk may not answer until the computer resets the device: its
state byte, `0xBBB6C+0x2C`, stays busy, and the reset request of the disk's class (`0x10A88`) does
not clear it (*read*). An error of the card in an earlier part of a write is dropped (`0xF500` to
`0xF518`), so that write can be reported as good (*read*).
