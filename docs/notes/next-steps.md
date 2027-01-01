# Next steps

**State on 2026-12-29:** the case is open, the parts are identified ([README.md](../../README.md)),
the flash is backed up through the BootROM ([dumps/README.md](../../dumps/README.md)), and the stock
firmware is read far enough to unlock USB memory access ([firmware.md](firmware.md)); steps 4 to 7
below are done or no longer needed.

## USB memory access (unlocked on 2026-12-29)

The camera runs the stock firmware with the one-byte patch, flashed from the card
([firmware.md](firmware.md#unlocking-the-usb-memory-commands)). After the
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
there is [write_flash.py](../../tools/write_flash.py): writing the flash from the BootROM works
([bootrom.md](bootrom.md#writing-the-flash), with what was tried). So a failed update can be
repaired.

To repair, each time with the owner's go-ahead: get to the BootROM (`1b3f:8006`), start the broker
with `--allow-flash-write`, then `python3 tools/write_flash.py IMAGE --write`.

So far the "about" screen has been read ([origin.md](origin.md#what-the-camera-says)) and the
camera has been plugged into a computer, with and without a card ([usb-and-card.md](usb-and-card.md)). In
the order that costs least:

1. **Photograph the camera and its labels**: front, back, the label underneath, the box's label
   and small print. They may give a model number, a battery capacity and an importer.
2. **Capture a frame from the webcam** (no card; its descriptors are in
   [usb-and-card.md](usb-and-card.md)). It needs a USB-A to USB-C cable
   that carries data, not the one supplied ([usb.md](../usb.md)).
3. **Record a video, a sound and whatever else fills the card's folders**, and look at the files
   (photos: done). `SYSTEM/forva.bat` is the list of favourite photos
   ([firmware.md](firmware.md#systemforvabat-the-list-of-favourite-photos)); to confirm it, mark one
   photo with the star and read the file.
4. **Try the button combinations at power-on** (shutter or another button held while plugging in
   USB) and see whether another USB device appears: a BootROM's download mode (`1b3f:8006`). Low
   expectation — see the IOTRAP note under step 5 — but free to try.
5. **Enter the BootROM's download mode and back up the flash.** The memory-read commands are
   locked in the stock firmware over USB, and no command opens the lock
   ([usb-and-card.md](usb-and-card.md)); the BootROM (`1b3f:8006`) reads flash with those
   same commands *unlocked*. Two ways into that mode, both *read* in the BootROM's code
   ([bootrom.md](bootrom.md#how-it-chooses-its-mode)):
   - **Fail the flash boot**: hold flash pin 2 (DO) to ground while it powers up (card out, USB
     in) so the boot-header read fails and the BootROM falls into USB MSDC mode. Needs the case
     open. This is the method that worked here (*seen*,
     [dumps/README.md](../../dumps/README.md#getting-into-the-bootrom-seen)).
   - **IOTRAP strap**: at reset the BootROM reads a strap register (`0xc0000140`, mask `0x1D`,
     printed as `IOTRAP = 0x%x` on its serial console) and, before any flash read, enters USB
     download directly for some values (bit 3 set → USB MSDC; bits 3+4 → ISP mode; bits 0+2 →
     ICE mode). The bits are active-high (set → that mode), matching the older GPL162004A, whose
     BootROM "goes to USB when a pin is high at reset": the trap pin wants to be pulled *high*,
     not grounded. **The trap sits on the LCD (screen) data bus.** The GPCV2247F datasheet
     ([datasheets/GPCV2247FV10_ds.pdf](../../datasheets/GPCV2247FV10_ds.pdf), this camera's
     chip, *seen* on its marking) shows "IO Trap Latch at rising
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

- Does the projector show the screen's picture on a panel of its own, as the stock firmware suggests
  ([screen](../hardware/camera/screen.md#the-projector))?

## Our own firmware in the flash

State on 2026-12-30: [prepared](../../sdk/firmware/README.md#in-the-flash), tried in the emulator
only. Nothing of it has been written to a camera. In this order:

1. The BootROM's USB mode from a program must work on the camera: the H92 SDK's example
   [download_mode](../../sdk/h92/examples/download_mode.rs). The earlier way failed twice (*seen*).
2. The [rescue program](../../sdk/README.md#the-rescue-program), from RAM beside the stock firmware:
   its screen, `status`, `save`, `disk` and `run` work (*seen*).
   Still to do there: `rescue.py bootrom`.
   [stand_in](../../sdk/test-apps/src/bin/stand_in.rs), which tests put in its place, **must never
   go into the flash**.
3. The rehearsals from RAM, and our firmware from RAM: buttons, settings (which stay in RAM on a
   flash that is not ours), card, the computer's disk over endpoints 1 and 2, photo, video, album,
   music, clock, switching off.
4. Only then [the trial beside the stock firmware and the installation](first-installation.md), step
   by step, each with the owner's go-ahead. The first start from the flash is the one part that no
   rehearsal from RAM reaches: the BootROM loads our stage to `0x20300000` and starts it at
   `0x300000`, where the stock header has `0x20000000` and 0 (*run*).

Known weak points:

- A rescue program that is whole but hangs hides the BootROM's USB mode behind it. A second button
  for that mode in the first stage would help; it has 1.3 KiB of its sector left.
- The first stage reads the buttons by itself, right after the BootROM. Only the emulator has run
  that: the rehearsal from RAM shows whether it tells the buttons apart, but not how they read after
  a reset.
- `WHOLE[1]` in [rt.rs](../../sdk/h92/src/rt.rs) is the CRC of a stock firmware beside ours, an older
  layout that `image.py` no longer makes: it can go.
- The test `one_app_after_the_other` of [loader.rs](../../sdk/tests/tests/loader.rs) fails at the echo
  of the `usb_serial` example since endpoints 1 and 2 take turns. The cause was not looked for.

## Game Boy Advance

State on 2026-12-30: 21 cartridges of 4 to 32 MiB, with each kind of save, were played from
scripts of buttons with [gba/play](../../gba/README.md#for-those-who-change-it), in the emulator
only. 19 start and show correct pictures, 12 of them also in a longer run; the other 7 were seen
for 40 s. None crashed (*run*). Open, the most important first:

1. **A white, silent screen** in 2 of the 21, and in a third cartridge tried before them. The
   program goes on and counts pictures at full pace. All three save to RAM (`SRAM_V112`,
   `SRAM_V113`), but so do others that work. The cause was not looked for.
2. **Speed**: 7 of the 19 fell below 80 % of the console's pace after the start, the slowest to
   64 %. In one, `translate_block_arm` and `translate_block_thumb` take 26 % of the time; perhaps it
   changes its code in RAM again and again (*inferred*). Everything else is spread over many
   functions. In `AWRE`, the slowest part went from 64 % to 77 to 82 % when the loop in which it
   waits was skipped (`FLAGS_WAIT_LOOP`, *run*). The dialogues of that game then still had one
   HBlank interrupt per line. Its two handlers do something in 2 lines of 228 (*read* in their
   code); without the interrupts of the others (`hblank_games`) the pace there went from 78 to 84
   % to 96 to 100 %, and the pictures shown from 11 to 18 a second to 21 to 31 (*run*, in the
   emulator). `AW2E` has other handlers, not read yet.

   With 3424 KiB of memory for its 4 MiB, it loses 1 to 4 points of its pace. It loaded 22 pages in
   115 s, but the emulator's card gives one in 0.2 ms, which a real card does not.
   The engine's own search for waiting loops, turned on for listed games as well, made two others
   slower, by 10 to 25 points: leave it off for them.
3. **Saves**: one of 128 KiB in flash was written from the game's own menu (*run*). None was
   loaded again, and neither EEPROM nor a cartridge's clock was checked.
4. **Sound**: two cartridges were silent through a whole scene, where the game may have none; in
   another the peak is at the limit of 16 bits, so it may be clipped.
5. **Nothing has run on the camera**, which is probably slower than the emulator.
6. Holding B for 3 s ends the program. While a game plays, the menu's own way to end it may be
   enough, but the power button is also the way out of a game that hangs. To be decided by the
   owner.
