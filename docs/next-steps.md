# Next steps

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
     not grounded. **The trap sits on the LCD (screen) data bus.** On the sibling GPCV2159A
     (same family, datasheet readable) IOTRAP is pin 33 / ball P6 / GPIO `IOD3`, labelled
     "LCD Data 0/IOTRAP"; LCD Data 0–7 are `IOD3`–`IOD10`. The GPCV2247F's own datasheet is gated
     behind a download check and was not read, so its exact pin is unconfirmed, and the K27 reads
     four trap bits (`0x1D`), likely several low LCD-data lines. So the place to probe is the
     screen's parallel data lines, pulled high at power-up, watching for `1b3f:8006`. The Charmera
     toolkit, on the same GPCV2247F, found no BootROM entry at all — so the flash-DO method above
     is the sure path, and the IOTRAP strap is only a lead.
6. **Open the case**: read the markings of the processor and the flash chip and the text printed
   on the board, photograph both sides. Find DO/GND on the flash, and the IOTRAP strap pads, for
   the step above.
7. **Back up the flash** first thing once the BootROM or a glitch gives a read path; everything
   else depends on having it.

## Open questions

- Which Generalplus processor, and is it the K27's GPCV2247F?
- How does the projector work: a second LCD lit from behind, or the same picture as the screen?
- Does the stock firmware update itself from a file on the card, and under which name? (The K27
  uses `C:\gp_cardvr_upgrade.bin` with no checks; unknown here until the flash is dumped.)
- What opens the memory-read lock? The handshake sets the K27's lock to 1 and memory commands
  need 2; on this camera `F0FF` and `F001` do not set it, and `FD28`/`FF28` return NOT READY.
