# Sound

## Output

`0xC00E0000`. The firmware sends 16-bit samples by [DMA](dma.md), request `0x0A`, to +0x4, and sets
[timer 4](timers.md) to twice the sample rate (*read*, `0x19774`; the *SDK* does the same). So one
sample is taken every second time timer 4 overflows (*inferred*: a 12 s song then lasts 12 s,
*run*). The firmware plays its own sounds at 16000 samples a second and music at the file's rate
(*run*). The *SDK* has this block at `0xC00D0000`, with the same offsets and bits.

| Offset | Name | Meaning | Known |
|---|---|---|---|
| 0x0 | `R_DAC_CHA_CTRL` | Channel A: 15 queue empty, interrupt flag; 14 its enable; 13 channel on; 12 reference voltage on; 11 signed samples | *read*, meanings from the *SDK* |
| 0x0 | | 6:0 also set by the firmware, 3:0 step by step up to `0xF` at start | *read*, role unknown; not in the *SDK* |
| 0x4 | `R_DAC_CHA_DATA` | Sample | *read*, *SDK* |
| 0x8 | `R_DAC_CHA_FIFO` | 8 empties the queue; 15 full; 7:4 level | *read* (bit 8), *SDK* |
| 0x20, 0x24, 0x28 | `R_DAC_CHB_CTRL`, `_DATA`, `_FIFO` | Channel B, the same. The firmware sets it up, but the data sheet has one output | *read*, *SDK* |
| 0x2C | `R_DAC_PGA` | 5:0 volume: 6, 12, 18, 25, 31, 37, 44, 50, 56, 63 for the ten steps of the Setting menu (*run*); 8 mute, waited for until 0 after a change of bit 12 of +0x0 | *read*, *SDK* |
| 0x3C | `R_DAC_FILTER` | Not used by our code | *SDK* |

The chip's DAC gives a differential output, `AUDP` and `AUDN` (data sheet), to the amplifier on the
[board](../camera/board.md).

## Microphone

`MIC`, `0xC0200000` (*read*). The samples, 16 bits, two in each word, are taken by [DMA](dma.md),
request `0x0F`, from +0x14, into two buffers in turn. Bit 0 of +0x10 starts the converter. The pace
is in `0xD0000000+0x70`: bit 10 on, bits 9:0 = clock / (64 x rate) - 1. The firmware records 16000
samples a second (*run*).

**In the emulator**: the sound samples are taken at timer 4's pace and played, the louder the higher
the volume register, in proportion (a *guess*); the output's other registers are not modelled. The
microphone gives silence at the right pace. Without its samples the firmware waits 5 s at the end of
a video, and stays in a half-stopped state (*run*).

**Sources.** Firmware: `0x19284` to `0x19824`, `0x63D04`, `0x63D74`, `0x63DD8`; microphone
`0x6380` to `0x6470`, `0x135B0` to `0x13780`, recorder's task `0x77F0`.
