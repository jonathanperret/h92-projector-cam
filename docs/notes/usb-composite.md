# Disk, webcam, serial port and loader in one USB device

The design of our own composite device, for the SDK and [our firmware](../../sdk/firmware/README.md).
*Seen*, *read* and *inferred* are those of the [hardware reference](../hardware/README.md); *to try*
is something that only the camera or a computer can tell. The registers are in
[usb.md](../hardware/soc/usb.md).

## What there is to share

On 2026-12-30, at full speed, a probe on the camera passed data through these endpoints and no
others (*seen*): 0; 1 in and 2 out, bulk; 6 in, interrupt. The pairs 8, 9 and 10, 11 are **not there**:
their registers read 0 and nothing passes. The stock webcam uses 5 in, isochronous (*seen*).

| Endpoint | Use here |
|---|---|
| 0 | Requests of the classes, and [the link](#the-link) |
| 1 in, 2 out | The disk **or** the serial port |
| 3 in, interrupt, 64 | Free: a log, see [below](#other-ways-for-a-serial-port) |
| 4 in, interrupt, 32 | Free |
| 5 in, isochronous | The webcam's pictures |
| 6 in, interrupt, 8 | The serial port's notifications |
| 7 in, isochronous | Free: the microphone, later |

So the camera can receive data in two ways only: endpoint 2, and control requests.

## Can a serial port stand beside the disk?

**Not a true one, in both directions.** The disk needs a bulk pair, a standard serial port (CDC-ACM)
too, and there is one:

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

## The two arrangements

The device is one of these, and changes between them by leaving the bus and coming back:

| Interface | With the disk | With the serial port |
|---|---|---|
| 0 | Video control | Video control |
| 1 | Video streaming, endpoint 5 | Video streaming, endpoint 5 |
| 2 | Disk, endpoints 1 and 2 | Serial port, control, endpoint 6 |
| 3 | The link | Serial port, data, endpoints 1 and 2 |
| 4 | | The link |

- With a card in: the disk. Without one: the serial port, since a disk would be empty. A key, or a
  request from the computer over the link, changes over.
- Interface 1 must be the video's: the stock firmware looks for the setting in bits
  7:4 of `rEPIFALTIF`, those of interface 1, and tells the controller no packet size anywhere
  (*read*). So the controller has its table built in (*inferred*): 256, 512 and 1024 bytes for the
  settings 1, 2 and 3, as in the stock firmware's descriptor. At full speed that firmware gives 512
  for setting 3 too; ours leaves it out.
- The device's class is `0xEF`, 2, 1, with interface association descriptors: macOS and Windows need
  them to keep the two interfaces of a function together.

### The link

A vendor interface (class `0xFF`) without endpoints, which works by control requests in both
arrangements: text both ways, the change of arrangement, and the loader. libusb reaches it on macOS
without root (*seen* with the probe, whose interface was the only one; beside a mounted disk: *to
try*). **Beside the disk the text needs a program on the computer**,
[usb_link.py](../../tools/usb_link.py), which makes a pseudo-terminal of it: any terminal program
can open that, but it is not a port that the system finds by itself.

### Other ways for a serial port

| Way | Why not now |
|---|---|
| A port that only prints, beside the disk: endpoint 3 described as bulk in, which on the bus is the same as interrupt in at full speed, and an endpoint out that does not exist | It has a chance with macOS and needs no program there. But what the computer types is never taken, and a program that closes the port may hang on that (*to try*). Not at high speed, where bulk packets have 512 bytes |
| A disk that only reads, with its commands by control requests, and the pair for the serial port | The disk is there to put files on the card. Linux wants a bulk pair for it anyway |
| No disk | Loses more than it gives |

**Recommended**: the two arrangements, with the link in both.

## Speed

| | Full speed | High speed |
|---|---|---|
| Largest video packet | 512 bytes, 1000 a second | 1024 bytes, 8000 a second |
| Pictures, after the 12 bytes of header | 500 kB/s | 8.1 MB/s |
| 960 x 720 as JPEG, 40 kB each | 12 a second | all that the sensor gives |
| the same, 80 kB each | 6 a second | all that the sensor gives |
| Bulk | *seen* 629 kB/s for the disk's direction, alone | more; not measured |

**High speed is the aim**: the webcam wants it. The descriptors follow the speed of the bus. But our
driver has been *seen* at full speed only, so that is what the first tests use. At full speed the
quality of the pictures follows their size.

## The parts of the camera that are shared

- **DMA**: endpoints 1, 2 and 5 have one channel. The webcam has it; the data of the disk and of the
  serial port are moved by the processor, which uses the queue of the pair and not the channel. Before each
  packet the driver used to write the channel's register, as the stock firmware does: it must not
  while a picture is on its way. Whether the queue of the pair works during a picture's DMA: *to
  try*. The stock firmware never does both.
- **Endpoints 1 and 2** share a queue, so they take turns: 2 listens, unless a packet waits on 1.
- **The sensor** is on only while the computer takes pictures.
- **Processor**: one loop serves the bus, moves a piece of the disk, and starts the next step of a
  picture. No step waits long, but for a card that is slow to write.
- **The card has one owner.** While the computer has it as a disk, the camera's program cannot use
  it: the function borrows it, and the compiler refuses anything else. It comes back when the
  computer has ejected it, or the cable is out. To take it back before that can damage the file
  system, so the firmware asks first for the disk to be ejected.
- **The cable may go at any time**: every wait asks for it.

## Identity

`1209:0001` is for tests of one's own and must not be on a device that is given away (*read*,
[pid.codes](https://pid.codes/1209/0001/)). The two arrangements differ in the release number, since
Windows remembers the interfaces of a device by vendor, product and release.

## What else would fit

| | Endpoints | Cost |
|---|---|---|
| **The microphone** (USB audio class) | 7 in; interfaces 2 and 3, since the stock code looks at interface 3 for sound | Middle: a clock of its own against the computer's, and endpoint 7 is untried |
| **The time**: the computer sets the camera's clock | The link | Small |
| **Keys and screen over USB**: a picture of the screen, a press of a key | The link | Small; good for tests of apps with nobody at the camera |
| **The projector as a screen of the computer**: pictures sent by a program | The link is too slow, the pair is the disk's; in place of the serial port | Middle |
| **Windows without a driver for the link** (Microsoft OS descriptors, WinUSB) | None | Small |
