# Webcam, disk and link in one USB device

The design of our own composite device, for the H92 SDK and
[our firmware](../../sdk/firmware/README.md). *Seen*, *read* and *inferred* are those of the [hardware reference](../hardware/README.md); *to try*
is something that only the camera or a computer can tell. The registers are in
[usb.md](../hardware/soc/usb.md).

## What there is to share

On 2026-12-30, at full speed, a probe on the camera passed data through these endpoints and no
others (*seen*): 0; 1 in and 2 out, bulk; 6 in, interrupt. The pairs 8, 9 and 10, 11 are
**not there**: their registers read 0 and nothing passes. The stock webcam uses 5 in, isochronous
(*seen*).

| Endpoint | Use here |
|---|---|
| 0 | Requests of the classes, and [the link](#the-link) |
| 1 in, 2 out | The disk |
| 3 in, interrupt, 64 | Free |
| 4 in, interrupt, 32 | Free |
| 5 in, isochronous | The webcam's pictures |
| 6 in, interrupt, 8 | Free |
| 7 in, isochronous | The microphone |

So the camera can receive data in two ways only: endpoint 2, and control requests.

## One device, always the same

| Interface | Function |
|---|---|
| 0 | Webcam: video control |
| 1 | Webcam: video streaming, endpoint 5 |
| 2, 3 | Microphone: audio control, audio streaming, endpoint 7 |
| next | Disk, endpoints 1 and 2 |
| last | The link |

- The disk is there without a card too: it says that it has no medium.
- Interface 1 must be the video's: the stock firmware looks for the setting in bits
  7:4 of `rEPIFALTIF`, those of interface 1, and tells the controller no packet size anywhere
  (*read*). So the controller has its table built in (*inferred*): 256, 512 and 1024 bytes for the
  settings 1, 2 and 3, as in the stock firmware's descriptor. At full speed that firmware gives 512
  for setting 3 too; ours leaves it out. For sound it looks at bits 15:12, interface 3 (*read*).
- Without the microphone, the disk is interface 2 and the link 3: a program finds the link by its
  class, not by its number.
- The device's class is `0xEF`, 2, 1, with interface association descriptors: macOS and Windows need
  them to keep the interfaces of a function together.
- All functions work in the USB interrupt, from `h.usb.connect()` on. How one is added is at the top
  of [composite.rs](../../sdk/h92/src/usb/composite.rs).

### The link

A vendor interface (class `0xFF`, subclass `0x92`) without endpoints, which works by control
requests: what the app prints, text for it, the loader, and what our other tools need. The table of
its requests is at the top of [wire.rs](../../sdk/usb-link/src/wire.rs), and how one is added at
the top of [link.rs](../../sdk/h92/src/usb/link.rs). An answer has up to 65535 bytes, a request
4096. On the computer: [usb_link.py](../../tools/usb_link.py). libusb reaches such an interface on
macOS without root (*seen* with the probe, whose interface was the only one; beside a mounted disk:
*to try*).

## Speed

| | Full speed | High speed |
|---|---|---|
| Largest video packet | 512 bytes, 1000 a second | 1024 bytes, 8000 a second |
| Pictures, after the 12 bytes of header | 500 kB/s | 8.1 MB/s |
| 960 x 720 as JPEG, 40 kB each | 12 a second | all that the sensor gives |
| the same, 80 kB each | 6 a second | all that the sensor gives |
| Bulk | *seen* 629 kB/s from the computer, alone | *seen* 42 MB/s each way, by DMA ([usb-high-speed.md](usb-high-speed.md)) |

**High speed is the aim**: the webcam wants it. The descriptors follow the speed of the bus. Our
driver has been *seen* at both. The link is at full speed for now, and the disk alone, in its place,
at high speed ([usb-high-speed.md](usb-high-speed.md)). At full speed the quality of the pictures
follows their size.

## The parts of the camera that are shared

- **DMA**: endpoints 1, 2 and 5 have one channel. The webcam has it; the processor moves the data of
  the disk, by the queue of the pair and not the channel. Before each packet the driver writes the
  channel's register, as the stock firmware does: it must not while a picture is on its way. Whether
  the queue of the pair works during a picture's DMA: *to try*. The stock firmware never does both.
- **Endpoints 1 and 2** share a queue, so they take turns: 2 listens, unless a packet waits on 1.
- **The sensor** is on only while the computer takes pictures.
- **Processor**: one loop serves the bus, moves a piece of the disk, and starts the next step of a
  picture. No step waits long, but for a card that is slow to write.
- **The card has one owner.** While the computer has it as a disk, the camera's program cannot use
  it: the function borrows it, and the compiler refuses anything else. It comes back when the
  computer has ejected it, or the cable is out. To take it back before that can damage the file
  system, so the firmware asks first for the disk to be ejected.
- **The cable may go at any time**: every wait asks for it.

## Screen, buttons, pictures and clock over the link

[remote](../../sdk/h92/src/remote/mod.rs) has the requests, [remote.py](../../tools/remote.py) the
computer's side. *Run* in the emulator, nothing on the camera yet
([its tests](../../sdk/tests/tests/remote.rs)).

- **The screen**: the picture that the display reads is not written before the app's next picture,
  so it is read where it is, and copied only if the app wants the memory back meanwhile. Runs of
  equal pixels are packed: menus take a few kB in place of 150.
- **Pictures**: JPEG files of 240 x 320, turned by the computer, so that the codec writes them as the
  panel wants them. The codec belongs to the app: the camera decodes when the app looks at its
  buttons, since no call of a driver is then under way.
- **How fast**: at full speed, a control transfer carries 64 bytes a packet; at best 832 kB/s by the
  USB specification's table (not looked up), and less with the pauses of the computer. A raw picture
  has 150 kB, a JPEG of it 10 to 30. To measure: `remote.py rate FILE`. The rescue program gave the
  flash's 8 MiB in 17.4 s, 482 kB/s, in answers of 4096 bytes (*seen*).
- **Our firmware** is connected while there is a cable, but for the time in which the card is lent.
  What it prints before that is not kept for the computer.

## Why no serial port

The owner decided on 2026-12-30 to have none: a true one, in both directions, cannot be beside the
disk. The disk needs a bulk pair, a standard serial port (CDC-ACM) too, and there is one:

- **macOS** (*read*, Apple's AppleUSBCDCDriver, `AppleUSBCDCACMData::allocateResources`; the source
  is of 2021 at the latest, macOS now has a closed version): the port is made only if the data
  interface has a pipe of type bulk in **and** one of type bulk out. Interrupt pipes are not taken.
- **Linux** (*read*, `cdc-acm.c`): two endpoints in the data interface, bulk or interrupt.
- **The disk** needs both on Linux (*read*, `get_pipes` in `usb/storage/usb.c`), also for the older
  protocol whose commands go by control requests.
- **The same endpoint in two interfaces** is forbidden by the USB 2.0 specification, but for
  the alternate settings of one interface (its text was not looked up). Linux leaves the second one
  out (*read*, `config_endpoint_is_duplicate` in `usb/core/config.c`).
- **Two configurations, or alternate settings**: no system changes them by itself, and to ask for
  the other one takes a program with more rights than a user has, on Linux at least.

## Identity

`1209:0001` is for tests of one's own and must not be on a device that is given away (*read*,
[pid.codes](https://pid.codes/1209/0001/)). Windows remembers the interfaces of a device
by vendor, product and release: the release number must change when they do.

## What comes next

Each is a piece of work of its own, on top of this device: the microphone; high speed.
Without a driver for the link on Windows, Microsoft OS descriptors (WinUSB) would be needed.
