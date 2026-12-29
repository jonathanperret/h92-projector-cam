# H92 projector camera

A kids' camera with a built-in projector, a 2" colour screen, five games and a small tripod, sold
by Action as "Vision Projector Camera for Kids" (article 3227607). The same case is sold elsewhere
as model "H92". We want to run our own code on it.

[vision-print-cam](https://github.com/jonathanperret/vision-print-cam) and
[k27-print-cam](https://github.com/jonathanperret/k27-print-cam) are similar projects on two print
cameras: a source of ideas for methods, tools and Rust code.

![The box](photos/box.jpg)

| Where things stand | |
|---|---|
| Where the camera comes from | The "H92", by its firmware's version string `U80-H92-H63P-3030A-260730`; maker not established: [docs/origin.md](docs/origin.md) |
| What is inside (processor, flash, board) | A Generalplus processor, by its USB vendor ID `1b3f`; which one, the flash and the board are not known: the camera has not been opened |
| What it does over USB | A webcam (`1b3f:2002`) without a card, the card as a disk (`1b3f:8301`) with one: [docs/usb-and-card.md](docs/usb-and-card.md) |
| Backup of the flash | Not done |
| Running our own code | Not started |

## Tools

```bash
uv venv .venv && uv pip install --python .venv/bin/python pyusb   # once; also: brew install libusb
sudo .venv/bin/python tools/gpbroker.py                           # leave it running in a terminal
python3 tools/handshake.py                                        # sends the K27's F0F0 handshake
```

macOS lets only root take a USB disk from its driver. [tools/gpbroker.py](tools/gpbroker.py) is the
one program that runs as root; the others talk to it. It passes only a short list of commands
that read, and no data towards the camera.

## Notes

- [docs/origin.md](docs/origin.md): what the box and the shops say, and who may make it
- [docs/usb-and-card.md](docs/usb-and-card.md): the USB device, and the files the camera writes to a card
- [datasheets/GPCV2247FV10_ds.pdf](datasheets/GPCV2247FV10_ds.pdf): Generalplus GPCV2247F data sheet (v1.0, the K27's processor; this camera's is unconfirmed but behaves the same over USB)
- [docs/next-steps.md](docs/next-steps.md): open questions and what to do next
