# Next steps

**State on 2026-12-29:** the case is open, the parts are identified ([README.md](../README.md)),
the flash is backed up through the BootROM ([dumps/README.md](../dumps/README.md)), and the
firmware is read far enough to unlock USB memory access ([firmware.md](firmware.md)); steps 4 to 7
below are done or no longer needed.

## Unlock USB memory access (planned, not yet flashed)

The one-byte patch and the card updater are understood ([firmware.md](firmware.md)). To apply it:

1. `python3 tools/mkupdate.py xno_upgrade.bin` builds the card file from our dump (the
   whole 8 MiB, one byte changed; this touches no card and no camera).
2. **With the owner's explicit go-ahead** (AGENTS.md): put `xno_upgrade.bin` in the card's root,
   read it back to confirm it wrote, put the card in the camera and power on. The screen shows
   `erease...`, `write...`, then `upgrade success.` or `upgrade fail.`; after that take
   the card out (or delete the file) so it does not flash again at the next power-on or on USB
   plug-in.
3. Check the unlock over USB: after the `F0F0` handshake in disk mode (`1b3f:8301`), `FD28` should
   read a RAM word (it returns NOT READY on the stock firmware). The broker already passes `FD28`.

Risk to weigh first: on this camera's Puya flash the updater erases the whole chip, then writes the
file, and the `SPII` header last ([firmware.md](firmware.md#the-update-from-the-sd-card)). The file
must therefore be the whole image. If power is lost at any time before the end, or 3 blocks fail
their verify, the camera should start only into the BootROM (`1b3f:8006`), and we cannot yet *write*
flash from the BootROM to repair it (the broker passes only reads; `FF2A` write-memory is untried).
So a failed update is not repairable today. The K27 did this same update twice without trouble.

Then (as on the K27): confirm the patch in an emulator before flashing; add a BootROM flash-write
path for recovery; read/write RAM and run our own code over USB.

So far the "about" screen has been read ([origin.md](origin.md#what-the-camera-says)) and the
camera has been plugged into a computer, with and without a card ([usb-and-card.md](usb-and-card.md)). In
the order that costs least:

1. **Photograph the camera and its labels**: front, back, the label underneath, the box's label
   and small print. They may give a model number, a battery capacity and an importer.
2. **Capture a frame from the webcam** (no card; its descriptors are in
   [usb-and-card.md](usb-and-card.md)). It needs a USB-A to USB-C cable.
3. **Record a video, a sound and whatever else fills the card's folders**, and look at the files
   (photos: done). Find what `SYSTEM/forva.bat` is for.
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

- How does the projector work: a second LCD lit from behind, or the same picture as the screen?
- What opens the memory-read lock? The handshake sets the K27's lock to 1 and memory commands
  need 2; on this camera `F0FF` and `F001` do not set it, and `FD28`/`FF28` return NOT READY.
