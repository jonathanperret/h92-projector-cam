# Sound

## Output

`0xC00E0000`. The stock firmware feeds it
by [DMA](dma.md), request `0x0A`, to `R_DAC_CHA_DATA` (+0x4), and sets the overflow rate of
[timer 4](timers.md) to twice the sample rate (*read*; the *Generalplus SDK* does the same). So one
sample is taken at every second overflow of timer 4 (*seen*: 16000.1 samples per second with a
preload of `0xF736`, clock / 2). The *Generalplus SDK* has this peripheral at `0xC00D0000`, with the
same offsets and bits.

The output also runs at 96000 samples per second (*seen*: tones of 18 to 21 kHz had the right
frequencies). Whether it runs faster is not known.

The output stage distorts tones near 20 kHz (*seen*, with a microphone in front of the loudspeaker).
The third and fifth harmonics appear at their distance from a multiple of the sample rate: with
48000 samples per second a tone of 18.375 kHz comes with tones of 7.1 and 4.1 kHz, and near full
volume the third harmonics are louder than the tones. With 96000 samples per second they are at
least 16 dB below the tones; the fifth harmonics remain audible. That the converter's output has the
images of the tones around the sample rate, and that the stages after it mix them with the tones, is
*inferred*.

| Offset | Name | Meaning | Known |
|---|---|---|---|
| 0x0 | `R_DAC_CHA_CTRL` | Control of channel A. Bit 11: 1 = signed samples. Bit 12: 1 enables the reference voltage. Bit 13: 1 enables the channel, 0 disables it. Bit 14: interrupt enable: 1 enables it, 0 disables it. Bit 15: interrupt flag, 1 when the FIFO is empty; write 1 to clear | *read*, meanings from the *Generalplus SDK* |
| 0x0 | | Bits 6:0 of the same register, also set by the stock firmware, which ramps bits 3:0 up to `0xF` at initialisation | *read*, role unknown; not in the *Generalplus SDK*. For each sound it sets bits 3:0 to `0xF` and clears bit 6, and the reverse after it (*read*, *run*) |
| 0x4 | `R_DAC_CHA_DATA` | Next sample of channel A, written to its FIFO | *read*, *Generalplus SDK* |
| 0x8 | `R_DAC_CHA_FIFO` | Control of the FIFO of channel A. Bits 7:4: interrupt threshold, 8 in the stock firmware. Bit 8: write 1 to reset the FIFO. Bit 15: 1 = the FIFO is full | *read* (bit 8), *Generalplus SDK* |
| 0x20, 0x24, 0x28 | `R_DAC_CHB_CTRL`, `_DATA`, `_FIFO` | The same three registers for channel B. The stock firmware initialises it, but the datasheet has one output | *read*, *Generalplus SDK* |
| 0x2C | `R_DAC_PGA` | Output amplifier. Bits 5:0: volume, 0 to 63 (the stock firmware's Setting menu goes from 6 to 63, *run*). Bit 8: mute; the stock firmware polls it until it is 0 after a change of bit 12 of `R_DAC_CHA_CTRL`. That 1 means muted is not checked | *read*, *Generalplus SDK* |
| 0x3C | `R_DAC_FILTER` | Filter (*inferred* from the name); not used by the stock firmware | *Generalplus SDK* |

**Initialisation, once after power-on** (*read*, *run*):

1. Set bit 8 of `R_SYSTEM_POWER_CTRL0` (`0xD0000064`), probably the peripheral's supply
   (*inferred*).
2. `R_DAC_CHA_CTRL` = `0x30`, `R_DAC_CHB_CTRL` = 0; clear their flags, disable their interrupts.
3. Set bit 12 of `R_DAC_CHA_CTRL`; volume 0; set bits 13 and 11 and clear bit 4 of `R_DAC_CHA_CTRL`.
4. Set bits 13 and 12 of `R_DAC_CHB_CTRL`; poll `R_DAC_PGA` until bit 8 is 0; write `0x10`
   there.
5. Reset both FIFOs, threshold 8.
6. Step bits 3:0 of `R_DAC_CHA_CTRL` through 1, 3, 5 to 15, each step held by a loop of 40000
   writes, about 3 ms, probably to avoid a pop (*inferred*); then clear bits 5:4.

The last step of the ramp stays set until the end of the first sound.

The chip's DAC has a differential output, `AUDP` and `AUDN` (datasheet), to the amplifier on the
[board](../camera/board.md).

**To play a sound**, as the stock firmware does (*read*). These steps **give a sound from the
loudspeaker** (*seen*: heard at volume 6, and loud at volume 63):

1. Write the volume to `R_DAC_PGA`. Set bits 10 and 11 of `R_DAC_CHB_CTRL`: mono, one channel for
   both, configured as A (*Generalplus SDK*).
2. Timer 4: write the preload, then `0x2060` to its control register.
3. `R_DAC_CHA_CTRL`: bits 3:0 = `0xF`, clear bit 6.
4. Start the [DMA](dma.md), control `0x554D`, request `0x0A`, to `R_DAC_CHA_DATA`; start the next
   buffer within 1 ms of the end of one, as the FIFO holds 16 samples.
5. At the end, stop timer 4, set bit 6, clear bits 3:0.

No GPIO changes for a sound (*run*), and none need be set: once the stock firmware has started, the
amplifier needs nothing more (*seen*).

**Example:** [tone](../examples.md#tone-a-sound).

## Microphone

`MIC`, `0xC0200000` (*read*). The 16-bit samples, two in each word, are transferred by
[DMA](dma.md), request `0x0F`, from +0x14, into a double buffer. Bit 0 of +0x10 enables the
converter. The sample rate is set in `0xD0000000+0x70`: bit 10 enable, bits 9:0 = clock / (64 x
rate) - 1. The stock firmware records 16000 samples per second (*run*).

| Register | Meaning | Known |
|---|---|---|
| `0xD0000064`, `R_SYSTEM_POWER_CTRL0` | Bit 8: supply of the converter, shared with the output (*inferred*); the stock firmware sets it to 1 before use | *read* |
| `0xC00D0040`, `R_MIC_SETUP` in the *Generalplus SDK* | Input selection. Bits 4:0: `0x17` for the microphone, `0x1B` for another input, for which `0x8400` is set too | *read*; which bit does what is not known |
| `0xC00D0044` | Bits 4:0: probably the gain; the stock firmware sets `0xF`, and up to `0x1F` in a branch that is never taken. Bit 8 is set to 1 with it. Bit 11 and bits 14:8 have routines that nothing calls | *read*, *run*; role *inferred* |
| `0xC0200010` | Control of the converter. Bit 0: 1 enables it. Bit 18: resets the FIFO when 1, then 0, is written (*inferred*). The other bits are set to `0x284820` | *read*; other roles not known |

**To record**, as the stock firmware does (*read*):

1. Once, at initialisation: the first three registers above. Nothing in them changes afterwards.
2. Configure the DMA, control `0x698D`, with both buffers at once: the channel goes on to the second
   by itself, and at each end of a buffer the next one is queued.
3. `0xC0200010` = `0x284820`.
4. Write the sample rate to `0xD0000070`, and set its bit 10.
5. Set, then clear, bit 18 of `0xC0200010`; set bit 0 and poll it until it reads 1.

To stop: clear bit 10 of `0xD0000070`; set, then clear, bit 18 of `0xC0200010`; reset the DMA
channel.

How the stock firmware records the sound of a video:
[notes](../../notes/firmware.md#the-sound-of-a-video).

**Sources.** Stock firmware: `0x1927C`, `0x19284` to `0x19824`, of which `0x1927C` and `0x19494`
(initialisation) and `0x19774` (sample rate), `0x63D04`, `0x63D74` (start of a sound), `0x63DAC`
(its end), `0x63DD8`; microphone `0x6380` to `0x6470`, `0x13378` to `0x1379C`, of which `0x13554`
(initialisation), `0x7A00` to `0x7B98`, recorder's task `0x77F0`.
