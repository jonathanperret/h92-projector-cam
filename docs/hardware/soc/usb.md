# USB

`0xD1100000`. High speed (480 Mbit/s) with the stock firmware, full speed (12 Mbit/s) in the
BootROM's download mode (*seen*).

| ID | When | What |
|---|---|---|
| `1b3f:2002` | Stock firmware, no card | Webcam, MJPEG 1280 x 720 |
| `1b3f:8301` | Stock firmware, a card in | The card as a disk, and vendor commands |
| `1b3f:8006` | BootROM | Download mode |

What the camera does over USB: [usb-and-card.md](../../notes/usb-and-card.md). The commands:
[firmware.md](../../notes/firmware.md#unlocking-the-usb-memory-commands).

## Registers

What the BootROM's bulk transfers use (*read*, *run*):

| Offset | Meaning |
|---|---|
| 0x0 | DMA: 23:0 length, 28 from the host to memory, 29 empties the buffer, 30 that is done, 31 start |
| 0x4 | DMA address, a multiple of 4; the BootROM uses DMA only for multiples of 512 bytes |
| 0x80 | Bit 18: reset, 0 when done |
| 0x84, 0x88 | Enable and status; bit 25: DMA from the host done |
| 0x330 | Bulk pipes: 3 received packet taken, 4 packet to send complete, 8 send on, 9 receive on |
| 0x370 | Data, 4 bytes at a time |
| 0x398 | Which of the 4 bytes count, a bit each |
| 0x39C, 0x3A0 | Length received, low and high bytes |
| 0x3B8 | Bit 1: full speed |
| 0x3BC | Bit 1 stalls the pipe to the host |
| 0x400, 0x404 | Status (write 1 to clear) and enable: 0 bus reset, 6 packet sent, 7 packet received, 15 DMA to the host done, 18 configured |

What the stock firmware's start-up uses besides (*read*, *run*):

| Offset | Meaning |
|---|---|
| 0x10 | DMA of a second pair of pipes: 29 empties the buffer, 30 that is done |
| 0x20 | Access to the transceiver's registers: 0 start, 0 again when done; 1 write; 2 always set |
| 0x24 | 15:8 number of the transceiver's register, 7:0 its value |
| 0x348 | A set-up packet, 8 bytes, 4 at a time |
| 0x34C | Control pipe: 1 and 2 a set-up packet is there; 0, 3 and 8 set to send an answer |
| 0x340, 0x350, 0x354 | Answer on the control pipe: which bytes count, length, data |
| 0x400, 0x404 | Also 2 set-up packet, 4 packet sent on the control pipe |

Interrupt line `0x35`, for +0x400 and +0x88. The rest of the enumeration is not written up.

**Charger or computer.** When the [power input](clocks-power.md#power-inputs) shows a cable, the
stock firmware starts the controller and waits. The first set-up packet makes it a computer: the USB
screen opens. A bus reset alone does not. Without one in 2 s it is a charger: the battery icon
moves, or when the camera was switched on with the cable in, "Charging..." shows until a button is
pressed (*run*; `0x231CC`, `0x10AFC`, `0x64C18`, *read*).

On the camera with a charger (*seen*): plugged in while off, it stays off and a red LED lights.
Switched on, it shows "Charging..." ([photo](../../../photos/charging-screen-power-led.jpg)). To the
eye its background is black, as in the emulator; the blue in the photo comes from the photo.
Switched off again, the screen goes dark and the red LED stays on: the
[charger](../camera/board.md#connectors) drives it, not the processor (*inferred*).

**In the emulator**: the bulk pipes, as the BootROM uses them, without the enumeration. For the
stock firmware, a charger, or a computer that resets the bus 0.1 s after the controller listens (a
*guess*) and asks for the device descriptor. The answer goes nowhere, so the USB screen shows and
the disk and webcam do not work.

**Sources.** Stock firmware: `0x5E2F0`, `0x5E318`, `0x5C658`, `0x5C67C`, `0x5CD5C` to `0x5CEA0`,
`0x5CF7C`, `0x5E38C`, `0x5E404`, `0x10824` to `0x10CB4`. BootROM: `0x2B58`, `0x2E04`, `0x2F46`,
`0x301C`, `0x3040`, `0x30B0`, `0x30BC`, `0x314A`.