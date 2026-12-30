# Dumps

Read over USB from the owner's camera in BootROM mode (`1b3f:8006`) on 2026-12-29, with
[tools/gpmem.py](../tools/gpmem.py) (`FF28`, blocks of 64 KiB). Nothing was written to the camera.

| File | Address | Size | SHA-256 |
|---|---|---|---|
| `flash.bin` | `0xB0000000` | 8 MiB, the whole chip; two reads were identical | `b71ab111470e39e6e341df9ec1a293ee55837fb1badc75627320650396002b15` |
| `bootrom.bin` | `0xF0000000` | 32 KiB; identical to the K27's `bootrom.bin` | `50bce0b7411632ac28b368d4dd4a294326da0b84d72a13e64c7dd17d5326726c` |
| `flash-identity.bin` | not in the address map | 3088 bytes: the flash chip's unique number (16), then its security registers 1 to 3 (1024 each); four reads were identical | `b1668f08cfd30c8f16328bdedbd0a4bd8493882b23b4f915064f4a360b0eebfd` |

`flash-identity.bin` was read in disk mode with the patched firmware, by code run from RAM
([tools/read_identity.py](../tools/read_identity.py)). What the stock firmware does with it:
[emulator/README.md](../emulator/README.md#what-runs-and-what-does-not).
*Seen*: only the first 256 bytes of each register hold data, the rest is `0xFF`. Both status
registers read 0, so the lock bits `LB1` to `LB3` are not set: the commands `44H` and `42H` can
still erase and program them ([data sheet](../datasheets/P25D64SH_ds.pdf), pages 26, 37 and 38).

*Seen* in `flash.bin`: it starts with the `SPII` header; its two halves differ, so the 8 MiB are
not a 4 MiB image seen twice; the last 4 KiB block that holds data is at `0x5EE000`; the version
string `U80-H92-H63P-3030A-260730` is at `0x2C8E0`; the string `C:\xno_upgrade.bin` is at
`0x724F4`: the update file the stock firmware looks for on the card (*read*,
[docs/notes/firmware.md](../docs/notes/firmware.md#the-update-from-the-sd-card)).

## Getting into the BootROM (seen)

Board out of the case, battery and everything else unplugged, card out. Hold pin 2 (SO) of the
flash ([photos/flash-pins.jpg](../photos/flash-pins.jpg)) to ground with a wire while plugging
USB into the computer, then lift the wire. `1b3f:8006` "GENERALPLUS-MSDC" appears, at full speed
(12 Mbit/s). It worked on the first attempt.
