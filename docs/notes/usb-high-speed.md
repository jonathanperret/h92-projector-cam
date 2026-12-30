# USB at high speed with our own driver

**State**: the driver and its DMA work at high speed on the camera
([results](#on-the-camera-2026-12-30)). No app of the SDK uses it yet. Registers:
[usb](../hardware/soc/usb.md).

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

## Differences from our driver

| What | The stock firmware | Ours |
|---|---|---|
| Speed at the start | as above | the app chooses; the same bit |
| Transceiver's six registers | after the connection, read back | the same, not read back |
| `rUDC_IRQ_ENABLE` at the start | `0x0F000000` (BootROM `0x0D000000`) | 0, and bit 25 during a DMA |
| Descriptors at both speeds | yes | each device writes its own |
| DMA | for multiples of 512 | was missing: `send_long`, `receive_long` |
| Endpoint 2 | opened for one transfer | open all the time, or one packet at a time if a class asks |
| Clocks | set by the stock firmware at its start | untouched after a take-over |

The last line matters for a program that starts from our own flash, without the stock firmware
before it: `0xD00000E0` = `0x193E` (`0x1188C`), `0xD000000C`, bits 13:8 of the PLL's register
(`0x171D`; `0x1D` with ours) and a few more are then not written. Whether USB needs any of them is
not known. Bit 11 of `0xD00000E0` is a clock of the camera.

## Descriptors

The crate `usb-device` serves types 1, 2, 3 and 15 only, for one speed. So a device that allows high
speed answers for 2, 6 and 7 itself, before the crate does, for the speed that the bus has when the
computer asks. [composite.rs](../../sdk/h92/src/usb/composite.rs) does so for our one device: each
function describes itself for a speed. The probe has its own answers. At high speed bulk packets are
always 512 bytes, and intervals are powers of 2 of microframes: one packet each millisecond is an
interval of 4, and of 1 at full speed. The webcam of the stock firmware has 256, 512 and 1024 bytes
in settings 1 to 3 at high speed, and 512 in setting 3 at full speed (*read*).

## The probe

[usb_speed.rs](../../sdk/h92/examples/usb_speed.rs) on the camera,
[usb_speed.py](../../tools/usb_speed.py) on the computer. It starts at high speed. The computer has
it connect again with other settings, changes of single registers included, without loading anything
anew. It reports the speed, a log of bus events, the registers, the descriptors, and the throughput
of the bulk endpoints by the processor and by DMA, with every byte compared.

It comes back alone: not configured at high speed after 8 s, or no question for 25 s, it goes to
full speed, and the log can be read there. After 25 s without a question at full speed it starts the
stock firmware's disk.

## On the camera, 2026-12-30

First run of the probe, from RAM, five variants, 18 measurements in each (*seen*):

- **High speed is reached in all four high-speed variants**, 0.3 to 0.6 s after the request, also
  with the transceiver's six registers as they are after it was off (`untuned`), and with the six
  written before connecting or just after. Those values, registers 0 to 31: `80 1b 08 20 60 00 6d 07 00
  01 00 00 83 a0 7a 07 00 00 00 00 00 0e 01 00 08 10 00 00 00 00 00 00`. While the transceiver is
  off, all read `0xFF`. This was after a take-over: the clocks were the stock firmware's.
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

- Two measurements timed out, and those after them worked: to the computer with DMA of 16384, and
  from it by the processor, 64 KiB. The [next section](#requests-that-lost-their-data) is about them.
- 4096 and 16384 from the computer are slow most likely because of the probe, not of the DMA: there
  it compares each piece before it asks for the next, and with 65536 it does not (*read* in the
  probe; *inferred*). `out,16384,8388608,blind` of the tool will tell.

## Requests that lost their data

After both timeouts the probe still told the result of the measurement **before** (`1, 2097152`;
`1, 512`): the new one had never begun, so the bulk endpoints had nothing to do. What was lost is
the 16 bytes of the request that starts it, on endpoint 0 (*inferred*: the tool did not say then
which step timed out; it does now). The variant and the kind of transfer do not matter. The register
dumps are those of a bulk pair at rest that has been used; the ones "at rest" were read before any
transfer.

The driver differed from the stock firmware in two ways, and each can lose these data (*read*):

1. The stock firmware takes **one event for each interrupt**, the set-up packet first, and leaves
   the other flags up (`0x5C67C`). Ours took all at once. If the data came between the opening of
   endpoint 0 and the look at flag 3 a few instructions later, it reported both together;
   `usb_device` then deals with the set-up packet only, and the flag was down already.
2. The stock firmware **switches endpoint 0 off** (bit 8 of `rEP0_CTRL`) after each packet
   (`0x10B2C`, `0x10BB4`), until it opens it for the next. Ours left it on. Data that come before
   the driver has opened it would be thrown away when it does. Whether the controller takes them
   that early is not known.

Both are corrected, in the way of the stock firmware; there is no retry. The first fits two failures
in 90: it needs the data within a very short time (*inferred*).

The emulator did not show it, because its computer sent a packet each 50 microseconds only. A real
one repeats a refused packet at once. With that in the emulator, 600 of 900 requests failed before
the correction, all with data from the computer, and none after (*run*). That rate says nothing
about the camera: the emulated controller also takes data early, as in 2.

**Not proved on the camera yet**: the corrected driver has only run in the emulator. The probe's way
back to the disk, asked for by the tool at its end, worked on the camera once, with the driver before
the correction (*seen*). The probe's part of it is unchanged, but the request passes through the
corrected code. Its way back without a computer was not seen on the camera. So the first trial needs
the owner near. It counts the failures by step:

```sh
python3 tools/run_app.py sdk/target/armv4t-none-eabi/release/examples/usb_speed
.venv/bin/python tools/usb_speed.py --repeat 1000 in,16384,65536 out,cpu,65536 in,cpu,512 out,16384,65536
```
