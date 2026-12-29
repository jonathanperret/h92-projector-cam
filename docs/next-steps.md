# Next steps

**State on 2026-12-29:** the case is open, the parts are identified ([README.md](../README.md)),
the flash is backed up through the BootROM ([dumps/README.md](../dumps/README.md)), and the
firmware is read far enough to unlock USB memory access ([firmware.md](firmware.md)); steps 4 to 7
below are done or no longer needed.

## USB memory access (unlocked on 2026-12-29)

The camera runs the stock firmware with the one-byte patch, flashed from the card
([firmware.md](firmware.md#unlocking-the-usb-memory-commands-the-k27-patch-here)). After the
handshake, `FD28` reads any 32-bit word of RAM: `python3 tools/gpmem.py ram.bin ADDR LEN`, without
a chunk size. The block read `FF28` does not work in this firmware (*seen*), and `FF2A` probably
does not either (*inferred*). `FD2A` writes a word, and our own code runs from RAM
([firmware.md](firmware.md#running-our-own-code-from-ram)) and draws on the screen
([firmware.md](firmware.md#the-screen)).

To flash another image (each time **with the owner's explicit go-ahead**, AGENTS.md):

1. `python3 tools/mkupdate.py xno_upgrade.bin` builds the patched card file from our dump; the dump
   itself, under that name, is the stock one. The file must be the whole 8 MiB.
2. Copy it to the card's root under another name, compare it after a remount, then rename it to
   `xno_upgrade.bin`.
3. Power on from the battery with the card in and USB unplugged: with a computer connected the
   update is normally skipped ([firmware.md](firmware.md#the-update-from-the-sd-card)). The screen
   shows `erease...`, `write...`, then `upgrade success.` or `upgrade fail.`.
4. Delete the file from the card, or the camera flashes itself again at the next start on battery.

Risk to weigh each time: on this camera's Puya flash the updater erases the whole chip, then writes
the file, and the `SPII` header last. If power is lost before the end, or 3 blocks fail their
verify, the camera should start only into the BootROM (`1b3f:8006`). The tool to repair it from
there, [write_flash.py](../tools/write_flash.py), has written one sector of the camera in disk mode
and repairs a whole flash in the emulator, but it has not been tried in the camera's BootROM
([bootrom.md](bootrom.md#writing-the-flash)): until it has, do not count on it.

Next, in the BootROM, reached with the needle:

1. `python3 tools/write_flash.py dumps/flash.bin`, which writes nothing: our code should load and
   read the chip's ID.
2. With the owner's go-ahead, and the broker started with `--allow-flash-write`:
   `python3 tools/write_flash.py --try 0x7F0000`, one blank sector.

So far the "about" screen has been read ([origin.md](origin.md#what-the-camera-says)) and the
camera has been plugged into a computer, with and without a card ([usb-and-card.md](usb-and-card.md)). In
the order that costs least:

1. **Photograph the camera and its labels**: front, back, the label underneath, the box's label
   and small print. They may give a model number, a battery capacity and an importer.
2. **Capture a frame from the webcam** (no card; its descriptors are in
   [usb-and-card.md](usb-and-card.md)). It needs a USB-A to USB-C cable.
3. **Record a video, a sound and whatever else fills the card's folders**, and look at the files
   (photos: done). `SYSTEM/forva.bat` is the list of favourite photos
   ([firmware.md](firmware.md#systemforvabat-the-list-of-favourite-photos)); to confirm it, mark one
   photo with the star and read the file.
4. **Try the key combinations at power-on** (shutter or another key held while plugging in USB)
   and see whether another USB device appears: a BootROM's download mode (the K27's is
   `1b3f:8006`). Low expectation — see the IOTRAP note under step 5 — but free to try.
5. **Enter the BootROM's download mode and back up the flash.** The memory-read commands are
   locked in the stock firmware over USB, and no command opens the lock
   ([usb-and-card.md](usb-and-card.md)); the K27's BootROM (`1b3f:8006`) reads flash with those
   same commands *unlocked*. Two ways into that mode, both from the K27's BootROM dump (*read*;
   assumed similar here, not confirmed):
   - **Fail the flash boot**: hold flash pin 2 (DO) to ground while it powers up (card out, USB
     in) so the boot-header read fails and the BootROM falls into USB MSDC mode. Needs the case
     open. This is the method the K27 used.
   - **IOTRAP strap**: at reset the BootROM reads a strap register (`0xc0000140`, mask `0x1D`,
     printed as `IOTRAP = 0x%x` on its serial console) and, before any flash read, enters USB
     download directly for some values (bit 3 set → USB MSDC; bits 3+4 → ISP mode; bits 0+2 →
     ICE mode). The bits are active-high (set → that mode), matching the older GPL162004A, whose
     BootROM "goes to USB when a pin is high at reset": the trap pin wants to be pulled *high*,
     not grounded. **The trap sits on the LCD (screen) data bus.** The GPCV2247F datasheet
     ([datasheets/GPCV2247FV10_ds.pdf](../datasheets/GPCV2247FV10_ds.pdf), the K27's chip and,
     *seen* on its marking, this camera's) shows "IO Trap Latch at rising
     edge of SYSTEM RESETB" in its power sequence, and its signal table puts the TFT data bus on
     `IOA0`–`IOA7` = **TFT D0–D7 = QFN64 pins 31–38**. That table does not label which is the
     trap, but the sibling GPCV2159A labels its "LCD Data 0" pin "LCD Data 0/IOTRAP", so the
     trap is on the data bus. The four trap bits `0x1D` are bits 0, 2, 3, 4, which likely map to
     TFT D0, D2, D3, D4 (`IOA0`, `IOA2`, `IOA3`, `IOA4` = pins 31, 33, 34, 35) — *inferred*, not
     stated — with the USB-MSDC bit (3) on TFT D3 (`IOA3`, pin 34). So probe the screen's data
     lines, pulled high at power-up, watching for `1b3f:8006`. The Charmera toolkit, on the same
     GPCV2247F, found no BootROM entry at all — so the flash-DO method above is the sure path, and
     the IOTRAP strap is only a lead.
6. **Open the case**: read the markings of the processor and the flash chip and the text printed
   on the board, photograph both sides. Find DO/GND on the flash, and the IOTRAP strap pads, for
   the step above.
7. **Back up the flash** first thing once the BootROM or a glitch gives a read path; everything
   else depends on having it.

## Open questions

- Does the projector show the screen's picture on a panel of its own, as the firmware suggests
  ([screen](hardware/camera/screen.md#the-projector))?
