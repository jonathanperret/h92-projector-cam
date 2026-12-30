# Sound

## Output

`0xC00E0000`. The stock firmware sends 16-bit samples by [DMA](dma.md), request `0x0A`, to +0x4, and
sets [timer 4](timers.md) to twice the sample rate (*read*, `0x19774`; the *SDK* does the same). So
one sample is taken every second time timer 4 overflows (*seen*: 16000.1 samples a second with a
preload of `0xF736`, clock / 2). The stock firmware plays its own sounds at 16000 samples a second
and music at the file's rate (*run*). The *SDK* has this block at `0xC00D0000`, with the same
offsets and bits.

| Offset | Name | Meaning | Known |
|---|---|---|---|
| 0x0 | `R_DAC_CHA_CTRL` | Channel A: 15 queue empty, interrupt flag; 14 its enable; 13 channel on; 12 reference voltage on; 11 signed samples | *read*, meanings from the *SDK* |
| 0x0 | | 6:0 also set by the stock firmware, 3:0 step by step up to `0xF` at start | *read*, role unknown; not in the *SDK*. For each sound it sets 3:0 to `0xF` and clears 6, and the reverse after it (*read*, *run*) |
| 0x4 | `R_DAC_CHA_DATA` | Sample | *read*, *SDK* |
| 0x8 | `R_DAC_CHA_FIFO` | 8 empties the queue; 15 full; 7:4 level at which its interrupt comes, 8 in the stock firmware | *read* (bit 8), *SDK* |
| 0x20, 0x24, 0x28 | `R_DAC_CHB_CTRL`, `_DATA`, `_FIFO` | Channel B, the same. The stock firmware sets it up, but the data sheet has one output | *read*, *SDK* |
| 0x2C | `R_DAC_PGA` | 5:0 volume: 6, 12, 18, 25, 31, 37, 44, 50, 56, 63 for the ten steps of the Setting menu (*run*); 8 mute, waited for until 0 after a change of bit 12 of +0x0 | *read*, *SDK* |
| 0x3C | `R_DAC_FILTER` | Not used by our code | *SDK* |

**Set-up, once after power-on** (*read*, `0x1927C` and `0x19494`; *run*): bit 8 of
`R_SYSTEM_POWER_CTRL0`, probably the block's supply (*inferred*); `0x30` in `R_DAC_CHA_CTRL`, 0 in
channel B's; their flags cleared, interrupts off; bit 12 of A; volume 0; bits 13 and 11 of A; bit 4
of A to 0; bits 13 and 12 of B; wait for bit 8 of `R_DAC_PGA`; `0x10` there; both queues emptied,
level 8. Then bits 3:0 of A go through 1, 3, 5 to 15, each step held by a loop of 40000 writes,
about 3 ms, probably against a click (*inferred*), and bits 5:4 to 0. The last stage stays on until
the end of the first sound.

The chip's DAC gives a differential output, `AUDP` and `AUDN` (data sheet), to the amplifier on the
[board](../camera/board.md).

**To play a sound**, as the stock firmware does (*read*, `0x63D74`; the same steps in our own code
ran to the end on the camera, but **nobody has listened yet**):

1. The volume in `R_DAC_PGA`. Bits 10 and 11 of `R_DAC_CHB_CTRL` at 1: one channel for both, set up
   as A (*SDK*).
2. Timer 4: preload, then `0x2060` in its control register.
3. `R_DAC_CHA_CTRL`: bits 3:0 to `0xF`, bit 6 to 0.
4. The [DMA](dma.md), control `0x554D`, request `0x0A`, to +0x4; the next buffer within 1 ms of the
   end of one, as the queue holds 16 samples.
5. At the end, timer 4 stopped, bit 6 at 1, bits 3:0 at 0 (`0x63DAC`).

No pin changes for a sound (*run*), so the amplifier needs none.

**To silence the stock firmware**, in a copy of its program in RAM (*run*; the volume and the last
stage are for a sound that would come another way):

| Place | Word | New | Effect |
|---|---|---|---|
| `0x65B0C` | `0xE59F0328` | `0xE3A00000` | The player of files, `0x65AF0`, returns 0 and plays nothing: keys, start, music. Nothing was sent for a photo and the voices of the alphabet either |
| `0x65B10` | `0xEB000745` | `0xEA000021` | The same |
| `0x19320` | `0xE3A01010` | `0xE3A01000` | Volume 0 at the set-up, instead of 16 |
| `0x197DC` | `0xE1820000` | `0xE1A00002` | Volume 0 whatever is asked for: `0x197C8` is the only other writer (*read*) |
| `0x19494` | `0xE52DE004` | `0xE1A0F00E` | No rise of bits 3:0 of `R_DAC_CHA_CTRL` at the set-up |
| `0x19474` | `0x1381100F` | `0xE1A00000` | Nor for a sound |

Two callers send samples from the memory to the output themselves, not through that player:
`0x2137C` and `0x21F48` (*read*). Which sounds they are for is not known. My music, opened with
these changes, shows its player and stays at 00:00 (*run*).

**Example:** [tone](../examples.md#tone-a-sound).

## Microphone

`MIC`, `0xC0200000` (*read*). The samples, 16 bits, two in each word, are taken by [DMA](dma.md),
request `0x0F`, from +0x14, into two buffers in turn. Bit 0 of +0x10 starts the converter. The pace
is in `0xD0000000+0x70`: bit 10 on, bits 9:0 = clock / (64 x rate) - 1. The stock firmware records
16000 samples a second (*run*).

| Register | Meaning | Known |
|---|---|---|
| `0xD0000064`, `R_SYSTEM_POWER_CTRL0` | 8: supply, shared with the output (*inferred*) | *read* |
| `0xC00D0040`, `R_MIC_SETUP` in the *SDK* | 4:0 = `0x17` for the microphone, `0x1B` for another input, which also sets `0x8400` | *read*; which bit does what is not known |
| `0xC00D0044` | 4:0 gain, probably: `0xF`, and up to `0x1F` in a branch that is never taken; 8 set with it. 11 and 14:8 have routines that nothing calls | *read*, *run*; role *inferred* |
| `0xC0200010` | 0 on; 18 written 1, then 0: empties the queue (*inferred*). The rest is set to `0x284820` | *read*; other roles not known |

**To record**, as the stock firmware does (*read*): the first three registers at start (`0x13554`),
and then nothing in them changes. The DMA next, control `0x698D`, with both buffers given at once: the
channel goes on to the second by itself, and at each end of a buffer the next is given. Then
`0x284820` in `0xC0200010`; the pace, and its bit 10; bit 18 to 1 and to 0; bit 0 to 1, waited for
until it reads 1. To stop: bit 10 of the pace to 0, bit 18 to 1 and to 0, the DMA channel reset.

**The recorder** (*read*, `0x77F0`) takes buffers of 16000 samples and hands on full ones only. At
the end of a video the stock firmware first clears its "recording" flag (`0x5CCC`), then waits for
the buffer that is being filled, and drops it since the flag is off (`0x7914`). So the sound of a
video is a whole number of seconds, up to 1 s shorter than the picture, and a video under 1 s has
none (*run*: 3 s of sound for 3.6 s of picture).

**In the emulator**: the sound samples are taken at timer 4's pace and played, the louder the higher
the volume register, in proportion (a *guess*); the output's other registers are not modelled. The
microphone gives a tone of 1000 Hz at the right pace. Without its samples the stock firmware waits 5
s at the end of a video, and stays in a half-stopped state (*run*).

Checked there (*run*): an MP3 file with a tone of 440 Hz plays at 440 Hz, and its 12 s last 11.8 s;
a button's sound is 3286 samples, 0.2 s; the microphone's tone is 1000 Hz in the AVI file, and when
Album plays it.

**Sources.** Stock firmware: `0x19284` to `0x19824`, `0x63D04`, `0x63D74`, `0x63DD8`; microphone
`0x6380` to `0x6470`, `0x13378` to `0x1379C`, `0x7A00` to `0x7B98`, recorder's task `0x77F0`.
