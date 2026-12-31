# JPEG codecs

Two instances of one peripheral, numbered as in the stock firmware's driver: `CODEC0`, `0xD0700000`,
interrupt line `0x37`, and `CODEC1`, `0xD0400000`, line `0x34` (*read*). It handles the
entropy-coded data only: the program parses or writes the file's headers and loads the tables. The
*Generalplus SDK* has one such peripheral, `JPG`, at `0xD0700000`; the names below are its, and fit
what the stock firmware does. All *read* in the stock firmware's driver; decoding is also *run*,
with correct output.

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x100 | `P_JPG_QUANT_LUM`, `P_JPG_QUANT_CHROM` | Quantiser tables, 64 words each, in row order; the divisors as in the file |
| 0x1210 | | The stock firmware writes 1 before each image (*run*); role unknown |
| 0x1220 | `R_JPG_RESTART_MCU_NUM` | MCUs between restart markers, 0 for none |
| 0x1238 | `R_JPG_PROGRESSIVE` | To encode with restart markers, 7. To decode, the stock firmware leaves 0, for files with restarts too (*run*) |
| 0x12C4, 0x12CC | `R_JPG_HSIZE`, `R_JPG_VSIZE` | Width, height, 13 bits |
| 0x12D8, 0x12E0 | `R_JPG_EXTENDED_HSIZE`, `_VSIZE` | The same rounded up to whole MCUs; read only |
| 0x2380, 0x2384, 0x2388 | `R_JPG_Y_FRAME_ADDR`, `_U_`, `_V_` | Image buffer addresses: Y or packed pixels, Cb, Cr |
| 0x238C | `R_JPG_READ_CTRL` | Bits 23:0: length of an input slice. Bit 31: the input comes in slices. Bit 30: the stock firmware always sets it with bit 31; in the *Generalplus SDK* it marks a slice after the first. The stock firmware feeds photos 3000 pixels wide or more in slices of 32 KiB (*run*) |
| 0x2390 to 0x239C | `R_JPG_CLIP_START_X`, `_START_Y`, `_WIDTH`, `_HEIGHT` | Clip window of the decoded image |
| 0x23C0 | `R_JPG_CTRL` | Control, below |
| 0x23C4 | `R_JPG_VLC_TOTAL_LEN` | Maximum length of the encoded data, 26 bits |
| 0x23CC | `R_JPG_VLC_ADDR` | Address of the encoded data |
| 0x23D0 | | Bit 18: upscale the pixels to encode, packed 4:2:0, 1.5 times in both directions, to the size at +0x12C4 and +0x12CC. Bits 15:0: their width before upscaling (*read*; *run*: 1080P videos, 960x32 to 1440x48 at a time) |
| 0x23D4 | `R_JPG_RING_FIFO` | 0, or 9, 1, 3, 5, 7: decoded pixels go to a ring buffer of two halves of 16, 32, 64, 128 or 256 lines |
| 0x23D8 | `R_JPG_IMAGE_SIZE` | Written with the size of the pixels in bytes |
| 0x23DC | `R_JPG_RESET` | Bit 4: stop. The driver sets it and waits until it is 0; then it writes 3, reset (*Generalplus SDK*), and 0 |
| 0x23E0 | `R_JPG_INT_CTRL` | Interrupt enable: 1 in a bit enables its interrupt, 0 disables it. Same bits as the flags in `R_JPG_INT_FLAG` |
| 0x23E4 | `R_JPG_INT_FLAG` | Interrupt flags: a bit reads 1 when its event has occurred; write 1 to it to clear it. Bit 0: encoding done. Bit 1: decoding done. Bit 2: a half of the ring buffer is full; not set for the last half. Bit 3: an input slice has been consumed. Bit 6: the buffer for encoded data is full |
| 0x23F4 | `R_JPG_ENCODE_VLC_CNT` | Length of the encoded data |

| Bits of `R_JPG_CTRL` | Meaning |
|---|---|
| 0, 1 | Bit 0: encode. Bit 1: decode. Both bits stay set at the end of the operation; the stock firmware's driver handles the flags only while one of the two bits is set |
| 3 | Clip to the window at +0x2390 |
| 9:4, except 7 | Chroma subsampling, below |
| 7 | Pixels in the *Generalplus SDK*'s `GP420`, format 6 of the [scalers](scaler.md#pixel-formats) |
| 12 | Set with each start (*run*); role unknown |
| 13 and 26 | Decoded pixels as 4:2:2, in the order that the scalers take with [input format 4](scaler.md#pixel-formats): Cr, Y0, Cb, Y1 (*inferred*) |
| 14 | Pixels to encode as 4:2:2, probably in the same order (*inferred*) |

Chroma subsampling, as blocks of Y in an MCU, horizontal x vertical, with one block of Cb and one of
Cr unless stated:

| Code | Y | Code | Y |
|---|---|---|---|
| `0x00` | 1 x 1 | `0x60` | 1 x 4 |
| `0x10` | 2 x 1 (4:2:2) | `0x120` | 2 x 2, Cb and Cr 2 x 1 |
| `0x20` | 2 x 2 (4:2:0) | `0x220` | 2 x 2, Cb and Cr 1 x 2 |
| `0x30` | 4 x 1 | `0x130` | 4 x 1, Cb and Cr 2 x 1 |
| `0x40` | 1 x 1, greyscale | `0x260` | 1 x 4, Cb and Cr 1 x 2 |
| `0x50` | 1 x 2 | | |

The Huffman tables, one word for each entry. By code length less one, 16 words each: the first code
(`MINCODE`), and the index of its first value (`VALPTR`); then the values (`HUFFVAL`):

| Table | `MINCODE` | `VALPTR` | `HUFFVAL` |
|---|---|---|---|
| `P_JPG_DC_LUM_` | 0x3000 | 0x3040 | 0x3080 |
| `P_JPG_DC_CHROM_` | 0x3100 | 0x3140 | 0x3180 |
| `P_JPG_AC_LUM_` | 0x3200 | 0x3240 | 0x4000 |
| `P_JPG_AC_CHROM_` | 0x3280 | 0x32C0 | 0x4400 |

**Sources.** Stock firmware: `0x55CAC` to `0x57890`, handler `0x55FC8`, address by number `0x57860`,
stop and reset `0x56124`; input slices `0x56B60`, `0x57480`; upscaling before encoding `0x55D18`;
subsampling codes `0x585B4`.
