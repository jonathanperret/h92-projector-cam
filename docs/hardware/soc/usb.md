# USB

`0xD1100000`. High speed (480 Mbit/s) with the stock firmware, full speed (12 Mbit/s) in the
BootROM's download mode (*seen*).

| ID | When | What |
|---|---|---|
| `1b3f:2002` | Stock firmware, no card | Webcam, MJPEG 1280 x 720 |
| `1b3f:8301` | Stock firmware, a card in | The card as a disk, and vendor commands |
| `1b3f:8006` | BootROM | Download mode |

What the camera does over USB: [usb-and-card.md](../../usb-and-card.md). The commands:
[firmware.md](../../firmware.md#unlocking-the-usb-memory-commands-the-k27-patch-here).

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

The control pipe, and so the enumeration, is not written up.

**In the emulator**: the bulk pipes, as the BootROM uses them. The enumeration is skipped, and the
stock firmware's USB does not run.

**Sources.** BootROM: `0x2B58`, `0x2E04`, `0x2F46`, `0x301C`, `0x3040`, `0x30B0`, `0x30BC`,
`0x314A`.
