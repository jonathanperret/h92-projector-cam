# H92 projector camera

A kids' camera with a built-in projector, a 2" colour screen, five games and a small tripod, sold
by Action as "Vision Projector Camera for Kids" (article 3227607). The same case is sold elsewhere
as model "H92". We want to run our own code on it.

[vision-print-cam](https://github.com/jonathanperret/vision-print-cam) is a similar project on a print
camera: a source of ideas for methods, tools and Rust code.

![The box](photos/box.jpg)

⚠️ **To plug it into a computer or a charger, use a USB-A to USB-C cable.** A USB-C to USB-C cable
does not work, and the short cable that comes with the camera only charges it: it carries no data.
[Why, and what to do](docs/usb.md).

## Guides

- [Connecting the camera over USB](docs/usb.md): which cable, and what the computer sees
- [Taking the camera apart](docs/disassembly.md), step by step, with photos
- [Putting it back together](docs/reassembly.md), step by step, with photos
- [H92 SDK](sdk/README.md): writing apps for the camera, trying them in the emulator, starting them
- [Doom](doom/README.md) on the camera
- [Game Boy Advance](gba/README.md): games of that console on the camera, tried in the emulator only

## The camera in short

| | |
|---|---|
| Model | "H92"; firmware version `U80-H92-H63P-3030A-260730`; maker not known ([notes](docs/notes/origin.md)) |
| Processor | Generalplus GPCV2247F ([photo](photos/processor-gpcv2247f.jpg), [datasheet](datasheets/GPCV2247FV10_ds.pdf)) |
| Flash | Puya P25D64SH, 64 Mbit SPI NOR ([photo](photos/flash-puya-p25d64sh.jpg), [datasheet](datasheets/P25D64SH_ds.pdf)) |
| Battery | 3.7 V, 2500 mAh |
| Board | `XNO-P84-H92-MAIN 20241214` ([photo](photos/teardown-06-board-top.jpg)) |
| Over USB | A webcam (`1b3f:2002`) without a card, the card as a disk (`1b3f:8301`) with one |
| Our own code | Runs from RAM, sent over USB with [tools/run_ram.py](tools/run_ram.py), or in the place of the stock firmware with [tools/run_app.py](tools/run_app.py). The camera needs a one-byte firmware patch first, made by [tools/mkupdate.py](tools/mkupdate.py) ([notes](docs/notes/firmware.md#unlocking-the-usb-memory-commands)) |

## Tools

```bash
uv venv .venv && uv pip install --python .venv/bin/python pyusb   # once; also: brew install libusb
sudo .venv/bin/python tools/gpbroker.py                           # leave it running in a terminal
python3 tools/handshake.py                                        # sends the F0F0 handshake
```

macOS lets only root take a USB disk from its driver. [tools/gpbroker.py](tools/gpbroker.py) is the
one program that runs as root; the others talk to it. It passes only a short list of commands
that read, and word writes to a few RAM addresses.

[tools/remote.py](tools/remote.py) drives an app of the [H92 SDK](sdk/README.md), without the
broker: it reads the screen, presses buttons, shows pictures and sets the clock.

For an app in a folder of its own, the command `h92` does all this without a clone of this
repository: [sdk/README.md](sdk/README.md#from-a-project-of-your-own).

Sessions that share the camera take turns with
[tools/camqueue/camqueue.py](tools/camqueue/README.md), before any USB contact.

## Reference, for programmers

- [Hardware reference](docs/hardware/README.md): registers, pins, screen, buttons, and the
  [open questions](docs/hardware/open-questions.md); also
  [as web pages, with a search](https://code.jonathanperret.net/h92-projector-cam/reference/)
- [Emulator](emulator/README.md): runs the stock firmware, also
  [in your browser](https://code.jonathanperret.net/h92-projector-cam/)
- [Data by sound](https://code.jonathanperret.net/h92-projector-cam/sound/): a page that sends text and
  pictures to another phone or computer with its loudspeaker, mostly above what people hear, and
  receives them with its microphone

## Research notes

The project's journal: what was tried and when, and how each fact is known.

- [usb-and-card.md](docs/notes/usb-and-card.md): the USB device, and the files the camera writes to a
  card
- [usb-composite.md](docs/notes/usb-composite.md): the design of our own webcam, disk and
  link to our tools in one USB device
- [usb-high-speed.md](docs/notes/usb-high-speed.md): USB at 480 Mbit/s with our own driver, and the
  disk of our firmware
- [firmware.md](docs/notes/firmware.md): the stock firmware, the card updater, and the one-byte USB
  unlock patch
- [bootrom.md](docs/notes/bootrom.md): the BootROM, its USB commands, and writing the flash from it
- [dumps](dumps/README.md): the flash and BootROM dumps, and how the BootROM was entered
- [origin.md](docs/notes/origin.md): what the box and the shops say, and who may make the camera
- [our-software.md](docs/notes/our-software.md): what is to be tested of our own software, and which
  of our programs test the hardware
- [next-steps.md](docs/notes/next-steps.md): what to do next

## Licence

The code and documents of this project are under the [MIT licence](LICENSE), except:

- [doom](doom/README.md) and [gba](gba/README.md): GNU General Public License, version 2 or later
- [sdk/mp3](sdk/mp3/README.md): Apache License 2.0
- the font in [sdk/firmware/assets](sdk/firmware/assets/Fredoka-OFL.txt): SIL Open Font License
- the third-party material below, which none of these licences covers

## Third-party material

This is an independent project, with no link to the camera's maker, its seller or Generalplus. The
files below are not ours. They are here for education and reference only, and all rights in them stay
with their owners:

- [dumps](dumps/README.md): the camera's stock firmware, with its pictures, sounds and games, and
  the processor's BootROM
- [datasheets](datasheets): the datasheets of the processor (Generalplus) and of the flash (Puya)
- [doom/shareware](doom/shareware/README.md): the data of the shareware DOOM (id Software), unmodified

The emulator's web page loads the dumps and the DOOM data too. Rights holders who want something removed can open an
issue. Names and trademarks belong to their owners.
