# Next steps

**State on 2026-12-29:** the case is open, the parts are identified ([README.md](../README.md)) and
the flash is backed up through the BootROM ([dumps/README.md](../dumps/README.md)); steps 4 to 7
below are done or no longer needed. Next: read the firmware in `dumps/flash.bin`, starting with
the code that uses `C:\xno_upgrade.bin`.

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
- Does the stock firmware update itself from a file on the card? The flash holds the string
  `C:\xno_upgrade.bin` (*seen*); the code that uses it, and its checks, are not read yet. (The
  K27 uses `C:\gp_cardvr_upgrade.bin` with no checks.)
- What opens the memory-read lock? The handshake sets the K27's lock to 1 and memory commands
  need 2; on this camera `F0FF` and `F001` do not set it, and `FD28`/`FF28` return NOT READY.
