# Sound output

`0xC00E0000`. The firmware sends 16-bit samples by [DMA](dma.md), request `0A`, to +4, and sets
[timer 4](timers.md) to the sample rate (*read*, *run*). One sample is taken each time timer 4
overflows (*inferred*).

| Offset | Meaning | Known |
|---|---|---|
| 0 | Control; bit 12 is one of its enables | *read* |
| 4 | Sample | *read* |
| 8, 20, 28 | Set at start; roles unknown | |
| 2C | 5:0 volume; bit 8 is waited for after a change of bit 12 of +0 | *read*; volume *inferred*, from a percentage that the firmware scales to 63 |

The chip's DAC gives a differential output, `AUDP` and `AUDN` (data sheet), to the amplifier on the
[board](../camera/board.md).

**In the emulator**: the samples are taken at timer 4's pace and played; the registers are not
modelled.

**Sources.** Firmware: `0x19284` to `0x19824`, `0x63D04`, `0x63D74`, `0x63DD8`.
