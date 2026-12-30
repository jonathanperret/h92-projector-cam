# Webcam, disk and link in one USB device

The design of our own composite device, for the SDK and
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
| 7 in, isochronous | The microphone, [if it can send](#the-microphone) |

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
its requests, and how one is added, are at the top of [link.rs](../../sdk/h92/src/usb/link.rs). An
answer has up to 65535 bytes, a request 4096. On the computer:
[usb_link.py](../../tools/usb_link.py). libusb reaches such an interface on macOS without root
(*seen* with the probe, whose interface was the only one; beside a mounted disk: *to try*).

### The microphone

A sound input of the USB audio class 1.0, which macOS, Linux and Windows serve without a driver;
version 2.0 has nothing to add for one channel, and older versions of Windows do not know it. The
code is [sound_input.rs](../../sdk/h92/src/usb/sound_input.rs). *Run* in the emulator only.

**It does not work on the camera yet**: endpoint 7 sends only empty packets
([usb.md](../hardware/soc/usb.md#isochronous-sound)). If no order makes it send, the way that is left
is a program on the computer that reads raw samples from the link, by control requests, or from
endpoint 1 in the disk's place. Neither is a sound input of the system.

- **Rate**: 22050 a second in the descriptor, 22058.8 from the converter (+0.04 %), whose clock
  divides 144 MHz / 64 by whole numbers. 16000 would be off by 0.27 %.
- **Two clocks**: the endpoint is asynchronous, so the computer follows the camera. A packet has 22 or
  23 samples by the converter's true rate; one fewer or more when those that wait become too few or
  too many. No sample is dropped or doubled.
- **Nobody is recorded unseen**: the converter starts when the computer has opened the input (setting
  1), takes packets and has not muted it, and the app has drawn the sign "MIC ON". Before that the
  packets are silence. It stops when the input is closed, or after 0.2 s in which no packet was taken:
  cable out, computer asleep.
- **The app comes first**: while it records for itself, a video for example, the computer hears
  silence; its sound comes back by itself.
- **Mute, but no volume**: the class wants steps in dB, and what a step of the converter's gain does
  has not been measured.

## Speed

| | Full speed | High speed |
|---|---|---|
| Largest video packet | 512 bytes, 1000 a second | 1024 bytes, 8000 a second |
| Pictures, after the 12 bytes of header | 500 kB/s | 8.1 MB/s |
| 960 x 720 as JPEG, 40 kB each | 12 a second | all that the sensor gives |
| the same, 80 kB each | 6 a second | all that the sensor gives |
| Bulk | *seen* 629 kB/s from the computer, alone | more; not measured |

**High speed is the aim**: the webcam wants it. The descriptors follow the speed of the bus. But our
driver has been *seen* at full speed only, so that is what the first tests use. At full speed the
quality of the pictures follows their size.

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

Each is a piece of work of its own, on top of this device: the microphone; tests over the link (the
picture of the screen, presses of keys), pictures for the projector and the clock; high speed.
Without a driver for the link on Windows, Microsoft OS descriptors (WinUSB) would be needed.
