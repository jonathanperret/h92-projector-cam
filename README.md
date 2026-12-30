# H92 projector camera

A kids' camera with a built-in projector, a 2" colour screen, five games and a small tripod, sold
by Action as "Vision Projector Camera for Kids" (article 3227607). The same case is sold elsewhere
as model "H92". We want to run our own code on it.

[vision-print-cam](https://github.com/jonathanperret/vision-print-cam) is a similar project on a print
camera: a source of ideas for methods, tools and Rust code.

![The box](photos/box.jpg)

| Where things stand | |
|---|---|
| Where the camera comes from | The "H92", by its firmware's version string `U80-H92-H63P-3030A-260730`; maker not established: [docs/origin.md](docs/origin.md) |
| What is inside (processor, flash, board) | Processor: Generalplus GPCV2247F, marked `GPCV2247F -QVM31 MPGHE16.00 2623`, *seen* ([photo](photos/processor-gpcv2247f.jpg)). Flash: Puya P25D64SH, 64 Mbit SPI NOR in SOP8, *seen* ([photo](photos/flash-puya-p25d64sh.jpg), [data sheet](datasheets/P25D64SH_ds.pdf)). Battery: 3.7 V 2500 mAh, *seen*. Board: silkscreen `XNO-P84-H92-MAIN 20241214`, with a pad labelled `TX` by the processor, *seen* ([photo](photos/teardown-06-board-top.jpg)). Teardown photos: `photos/teardown-*.jpg` |
| What it does over USB | A webcam (`1b3f:2002`) without a card, the card as a disk (`1b3f:8301`) with one: [docs/usb-and-card.md](docs/usb-and-card.md) |
| Backup of the flash | Done on 2026-12-29: 8 MiB read twice through the BootROM (`1b3f:8006`), reached by holding the flash's SO pin to ground at power-up: [dumps/README.md](dumps/README.md) |
| Running our own code | A one-byte patch unlocks the USB memory commands (handshake opens the lock); update file via [tools/mkupdate.py](tools/mkupdate.py). On the camera since 2026-12-29: RAM can be read and written over USB, and a first program of ours ran from RAM ([tools/run_ram.py](tools/run_ram.py)), *seen*: [docs/firmware.md](docs/firmware.md) |

## Tools

```bash
uv venv .venv && uv pip install --python .venv/bin/python pyusb   # once; also: brew install libusb
sudo .venv/bin/python tools/gpbroker.py                           # leave it running in a terminal
python3 tools/handshake.py                                        # sends the F0F0 handshake
```

macOS lets only root take a USB disk from its driver. [tools/gpbroker.py](tools/gpbroker.py) is the
one program that runs as root; the others talk to it. It passes only a short list of commands
that read, and word writes to a few RAM addresses.

Sessions that share the camera take turns with
[tools/camqueue/camqueue.py](tools/camqueue/README.md), before any USB contact.

## Notes

- [docs/hardware/README.md](docs/hardware/README.md): **hardware reference** for programmers: registers,
  pins, screen, keys, and the open questions
- [docs/origin.md](docs/origin.md): what the box and the shops say, and who may make it
- [docs/usb-and-card.md](docs/usb-and-card.md): the USB device, and the files the camera writes to a card
- [datasheets/GPCV2247FV10_ds.pdf](datasheets/GPCV2247FV10_ds.pdf): Generalplus GPCV2247F data sheet (v1.0; this camera's processor, *seen*)
- [docs/bootrom.md](docs/bootrom.md): the BootROM, its USB commands, and writing the flash from it
- [dumps/README.md](dumps/README.md): the flash and BootROM dumps, and how the BootROM was entered
- [docs/firmware.md](docs/firmware.md): the stock firmware, the card updater, and the one-byte USB unlock patch
- [emulator/README.md](emulator/README.md): an emulator that runs the stock firmware to its home
  menu, with a web page (`emulator/serve.py`)
- [docs/disassembly.md](docs/disassembly.md): taking the camera apart, step by step, with photos
- [docs/reassembly.md](docs/reassembly.md): putting the camera back together, step by step, with photos
- [docs/next-steps.md](docs/next-steps.md): open questions and what to do next
