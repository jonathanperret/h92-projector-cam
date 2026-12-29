# Dumps

Read over USB from the owner's camera in BootROM mode (`1b3f:8006`) on 2026-12-29, with
[tools/gpmem.py](../tools/gpmem.py) (`FF28`, blocks of 64 KiB). Nothing was written to the camera.

| File | Address | Size | SHA-256 |
|---|---|---|---|
| `flash.bin` | `0xB0000000` | 8 MiB, the whole chip; two reads were identical | `b71ab111470e39e6e341df9ec1a293ee55837fb1badc75627320650396002b15` |
| `bootrom.bin` | `0xF0000000` | 32 KiB; identical to the K27's `bootrom.bin` | `50bce0b7411632ac28b368d4dd4a294326da0b84d72a13e64c7dd17d5326726c` |

*Seen* in `flash.bin`: it starts with the `SPII` header; its two halves differ, so the 8 MiB are
not a 4 MiB image seen twice; the last 4 KiB block that holds data is at `0x5EE000`; the version
string `U80-H92-H63P-3030A-260730` is at `0x2C8E0`; the string `C:\xno_upgrade.bin` is at
`0x724F4`. That string is probably the name of the update file the firmware looks for on the
card (*inferred* from the K27's `C:\gp_cardvr_upgrade.bin`; the code that uses it has not been
read).

## Getting into the BootROM (seen)

Board out of the case, battery and everything else unplugged, card out. Hold pin 2 (SO) of the
flash ([photos/flash-pins.jpg](../photos/flash-pins.jpg)) to ground with a wire while plugging
USB into the computer, then lift the wire. `1b3f:8006` "GENERALPLUS-MSDC" appears, at full speed
(12 Mbit/s). It worked on the first attempt.
