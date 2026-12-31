# Our own software: what is to be tested, and with what

The [hardware reference](../../CONTRIBUTING.md#documentation) does not mention the
H92 SDK, our firmware and our apps. What concerns them and was there is here. Words like *seen* and
*run* mean [what they mean there](../hardware/README.md#how-far-to-trust-it).

## Open questions

*RAM*: a program of ours in RAM.

| Question | What is known | Test |
|---|---|---|
| Does our first stage work, and how long does it take? Is it done before the power key is let go? | [boot](../../sdk/boot/src/main.rs): *run* only. It reads the flash upwards, word by word, for which the camera takes 226 cycles a word on average with the stock firmware's divider (*seen*). With these times in the emulator, our firmware begins 0.35 s after the reset, and the power key must be held for 0.8 s; 0.74 s and 1.1 s if the newer version is damaged (*run*). The BootROM leaves the CPU at 144 MHz too, but the flash's divider at 6, not 11 (`R_SYSTEM_PLLEN` `0x8C1D`, *read* at `0x34F6`, *run*): the flash is then read faster, not slower (*inferred*) | RAM, each with [run_app.py](../../tools/run_app.py): `sdk/image.py rehearse` with our firmware, which must start; then `sdk/image.py rehearse-flash`, which reads the flash: the stock firmware must start. Time from the start to the picture, against a normal start |
| Does the BootROM's USB mode work when the first stage calls it itself, the rescue program being damaged? | *Seen* to work from an app and from the rescue program, [that one started from the flash after a reset](../hardware/soc/boot.md#download-mode-from-a-program) too. From the first stage: *run* | RAM: `sdk/image.py rehearse --damaged-rescue`, started with the check mark held; look for `1b3f:8006`, then `write_flash.py` without `--write` |
| Why did the trial app `download_mode` freeze once after its trial, the mode having come and gone? | The mode itself worked. The run before it went on to the real mode | RAM: the same app several times; the emulator shows nothing |
| Does our card driver work with other cards? | [sd](../hardware/soc/sd.md#sequences): *seen* to read and write right at 36 MHz after the stock firmware, with one card of 32 GB; no other was tried | RAM, **only with a spare card that holds nothing but an empty folder `CARDTEST`**: [card_write](../../sdk/test-apps/src/bin/card_write.rs), then `fsck_msdos -n` on a computer |
| Why were five folders of a card's root folder gone after programs of ours had written to it? | Those writes damaged another folder ([sd](../hardware/soc/sd.md#sequences)); none was meant for the root folder. The stock firmware makes the folders again when they are missing. The cause is not known | On a computer: list the root folder and run `fsck_msdos -n` after each program that writes |
| Does our flash driver read the ID and the unique number, and does the window at `0xB0000000` still work after it? | [spi-flash](../hardware/soc/spi-flash.md): it follows the stock firmware, *run* only | RAM: the app [flash](../../sdk/test-apps/src/bin/flash.rs), which only reads; compare with the numbers on [its page](../hardware/camera/flash.md) |
| Does one app start another, and does it come back? | *Run* only: [exec.rs](../../sdk/h92/src/exec.rs) switches the cache off, copies the program to address 0, forgets the cache's lines and jumps | RAM: the [launcher](../../sdk/README.md#the-launcher) with two apps on a card; each ended by returning, by a panic, by the power key |
| Does the H92 SDK's `Writer` erase and program the flash from an app? Is the window right just after, with and without forgetting the cache? | [spi-flash](../hardware/soc/spi-flash.md): the steps were *seen* to work from the BootROM and in disk mode; the driver is *run* only | RAM, **with the owner's go-ahead for this write**: [flash-write-test](../../sdk/flash-write-test/src/main.rs) uses the blank sector `0x7FC000` alone, asks for OK first, and leaves it blank |
| Does the H92 SDK's own loader work, and does a computer find its port? | *run* only; the search for the port on a Mac is tried on made-up data | RAM: the `usb_serial` example, sent through the stock firmware's disk; its check mark key brings this loader whatever the flash holds. Then [run_app.py](../../tools/run_app.py) with the example again, twice, and once with the cable pulled out half-way |
| Do our programs erase, program and read the flash rightly with the divider that the BootROM leaves, 6? | They leave it as it is (*read*). All that ran from RAM had the stock firmware's 11. The BootROM itself copies the stock firmware with 6, and works in USB mode with 7 (*read*, `0x33F4`) | After the trial or the installation: `rescue.py save` from a cold start, equal to the file; a version written by `rescue.py write` |
| How fast are long control requests, and does a refused one leave the next one alone? | *Seen* at full speed, with `sdk/rescue`: answers of 4096 bytes, 8 MiB in 17.4 s, all as the flash holds it; requests of 4096 bytes, an app of 112800 bytes in 0.3 s. After a refused one: *run* only ([the link](usb-composite.md)) | RAM: the `remote` example, then [remote.py](../../tools/remote.py) `rate`, and `shot a.png shot b.png` |
| Why did the camera go off when a program itself started the stock firmware's disk, with interrupts on? | *Seen* twice: the app `to_disk`, started by the rescue program, and the Game Boy Advance app at the end in its menu; the device left USB, and nothing came within 30 s. After the first, the screen and the light were out a minute later. *Seen* to work each time, twice with that same Game Boy Advance app: the same routine when the computer asks for it. The one difference found: the computer's request is served in the interrupt of the tick; after a call from the main program the interrupts went on, and used the USB controller hundreds of times with its transceiver off (*run*). That this stops the chip, until the watchdog resets it and the stock firmware switches off, is a *guess*; the emulator lets such an access pass. The H92 SDK now goes through the tick in both cases, and the disk came three times of three, after 7 s (*seen*, with [leaves](../../sdk/test-apps/src/bin/leaves.rs), the third time started by the rescue program). So the calling context matters; the cause itself stays a guess | RAM, with somebody at the camera: read `0xD1100080` with bits 8 and 15 of `0xD0000008` at 1 |

## Which of our programs answers a question of the reference

For the [open questions](../hardware/open-questions.md) about the hardware:

| Question about | Program |
|---|---|
| Microphone at 48000 samples a second | The example [sweep](../../sdk/h92/examples/sweep/main.rs) with [sweep.py](../../tools/sweep/sweep.py) `--noise`: the range, the mean and the samples lost |
| Microphone, free timers, I2C, the power unit's clock | The app `check` of the [H92 SDK](../../sdk/README.md); the example `clock` can set the clock |
| Codec, scalers, pictures a second, 1280 x 720, white balance | [check_pictures](../../sdk/h92/examples/check_pictures.rs); for 1280 x 720 also the key Right in [viewfinder](../../sdk/h92/examples/viewfinder.rs) |
| Sensor, codec, microphone and card at once | [Our firmware](../../sdk/firmware/README.md): a minute on the card. It prints the length and the sound samples lost; `ffprobe` tells the rate. Then its album plays the file |
| Floating-point co-processor | [float_unit](../../sdk/h92/examples/float_unit.rs), which shows the values or "undefined" |
| Other cards | [card_write](../../sdk/test-apps/src/bin/card_write.rs), on a spare card that holds nothing but an empty folder `CARDTEST` |
| ID of the flash, the window after it | [flash](../../sdk/test-apps/src/bin/flash.rs), which only reads |
| Erase and program, the window after it | [flash-write-test](../../sdk/flash-write-test/src/main.rs), with the owner's go-ahead |
| USB at high speed without the stock firmware's clocks | The example `card_reader` |
| Control requests, `CODEC1` while a picture is sent | The example `remote`, with [remote.py](../../tools/remote.py) |
| Keys and battery | The example `hello`: the check mark alone must never show as Left and Right |

## Data by sound that nobody hears

The question: could a computer and the camera exchange
data by sound of 15 to 22 kHz, at which frequencies, and how far above the noise?

**On the camera**, 2026-12-31, one run at each level (*seen*): tones from 18 kHz up go both ways,
and the owner heard nothing at the lower level, from 15 kHz up.

| Level, volume of the Mac | Camera to Mac | Mac to camera |
|---|---|---|
| -50 dB, 22 % (-34 dB), 15 to 22 kHz | 12 dB above the noise at 16.5 kHz, at most 8 elsewhere | Not found: 2 dB at most |
| -40 dB, 54 % (-17 dB), 18 to 22 kHz | 9 to 15 dB, at all nine tones | 10 to 19 dB from 18 to 21 kHz; 3 and 5 at 21.5 and 22 kHz |

- So our own code records sound with the microphone: the Mac's tones were in its samples, at
  their frequencies, and stood out only once played louder. 47872.3 samples a second, none lost.
- The first recording after a start had samples from -11453 to 10478 with nothing playing, the
  later ones from -27 to 489 and 35 to 489: probably the converter settling (*inferred*).
- Above 20 kHz the tones were as clear from the camera as below.

- The app [sweep](../../sdk/h92/examples/sweep/main.rs), started in RAM, plays one short tone when
  asked, and records at 47872 samples a second, the closest to 48000 that the clock gives. The
  computer reads the samples from its memory over the link. Its amplitude is never above 1036 of
  32767 (-30 dB), at volume step 2 of 10.
- [sweep.py](../../tools/sweep/sweep.py) on a Mac first looks whether that app runs, and sends
  nothing if not. Then it takes the noise of both microphones, and plays 15 tones from each side,
  from 22 kHz down, 0.6 s each with fades of 30 ms. It gives a table, a chart, and PASS for a way in
  which some tone is 10 dB above the noise in the same 40 Hz. `--noise` plays nothing; `--level -50`
  is the level to begin with; `--dry-run` only says what it would do.

*Run* in the emulator: the tones, the way of the samples to the computer, silence without the cable,
the end when the computer asks. The analysis is tested with made-up samples
([test_sweep.py](../../tools/sweep/test_sweep.py)). Not tried anywhere:
the end after 60 s without a request.

The app [letters](../../sdk/h92/examples/letters/main.rs) shows text that a computer sends by sound of
18 to 21 kHz. [page.html](../../tools/letters/page.html), served by
[page.py](../../tools/letters/page.py), is the other end;
[letters.py](../../tools/letters/letters.py) sends only. Three versions so far:

1. Each letter by itself, 1.4 a second. *Seen* on 2026-12-31, at the first try: HELLO, 5 of 5, at
   -40 dB with the system volume at 54 % (-17 dB). Then about 223 letters in 13 minutes, of which 23
   were damaged, many in bursts, and at least one was missed without a mark. It also ran without
   the cable.
2. The app follows the page's frequency (21 places from 3 to 18 kHz) and speed (0.7 to 2.8 letters a
   second) by itself. *Seen* the same day: a word in slots of 60 ms and two in slots of 30 ms, all
   right, with 31 to 32 % of the processor's time and no sample lost. No lower frequency was tried.
   It is in the history, at commit cb8a5b1.
3. Frames, confirmed by sound. *Run* only: both ends' own code against each other through a made-up
   room, and the app in the emulator. **Not tried on the camera.**

The third version ([code.rs](../../sdk/h92/examples/letters/code.rs) describes the code):

- A frame has up to 52 letters: a start mark of 12 tones, a kind and a version, a number, the length,
  the letters, a CRC of 12 bits, and 6 check words of a Reed-Solomon code, which repair up to 5
  damaged letters. They cost 0.9 s a frame. Slots of 30 ms, none of them silent: 6.7 letters a second
  within a frame.
- The camera answers a whole frame after 250 ms, with a frame without letters in slots of 60 ms,
  2.8 s. It plays nothing else, and ignores what it hears while it plays. The page listens for up to
  1.2 s longer than that takes, for the delays of the browser (a guess, not measured), then sends the
  frame again, 4 times in all. A frame that comes twice is confirmed twice and shown once.
- The longest frame lasts 9.8 s. A slot is right within 5 ms, so the clocks may differ by 0.05 %;
  the tests have 0.02 %.
- In the simulation, with an echo of half the strength after 23 ms, and nothing sent twice from 10 dB
  above the noise at the camera and 6 dB at the computer: 20 letters take 8.8 s (2.3 a second), 100
  take 26.4 s (3.8 a second), confirmations counted. At 7 dB at the camera, most frames are lost.
- Slots of 20 ms with 40 ms for the confirmations: 6.1 and 18.1 s (3.3 and 5.5 a second) at 13 dB and
  9 dB, but most frames are lost at 10 dB at the camera.
- For a later negotiation of frequency and speed, a frame has room for 6 more kinds, and a version.

The app [chat](../../sdk/h92/examples/chat/main.rs) sends and receives single letters, as version 2
above, to and from the page in [tools/letters/phone](../../tools/letters/phone/app.js). OK sends one
of 24 lines, or stops it. The shutter's button and the right one (left and right, in games) choose
the speed, the projector's and the left one (up and down) the volume. It has 20 places of its own,
whatever the volume in our firmware's settings: steps of 2.5 dB from -27.5 dB to full scale at step
2 of the output amplifier, then full scale at steps 3 to 10. It starts at place 14, full scale at
step 4. How many dB a step of the amplifier is, is not known. While it plays, and 150 ms after, it
does not listen.

It plays 96000 samples a second. With 48000 the owner heard the distortion above place 15 (31
December 2026). *Seen* with the Mac's microphone, whose page logs a spectrum each second: from place
10 to 20 the tones stayed at the same level, while the third harmonics, folded at 48 kHz, went from
4 dB below them to 5 dB above. With 96000, in dB as that microphone has them:

| Place | Tones | Third harmonics | Fifth |
|---|---|---|---|
| 10 | -11 | -13 | -8 |
| 12 | -7 | -11 | -14 |
| 14 | 1 | -20 | -18 |
| 16 | 2 | -19 | -12 |
| 18 | 4 | -19 | -11 |
| 20 | 3 | -13 | -3 |

Up to place 12, sounds of the room are in the figures.
Version 2 gave false letters: *seen*, a "4" at 12937.5 Hz and 40 ms before a text at 13687.5 Hz and
60 ms. An echo in a slow letter looks like the mark of a fast one. Now marks and letters that overlap
are compared by their energy and shares, and a letter that shows at once goes
again if a better mark comes within 0.72 s.

It receives slots of 30 ms and more at all 21 places, and shorter ones, down to 5 ms (16.7 letters a
second), only with 18187.5 Hz as the lowest tone. Those 16 tones are measured one by one each 2.5 ms.
The fastest are streams: one mark for a whole line, then 5 tones for each letter without a pause, in
slots of 10 or 5 ms, 20 or 40 letters a second. A lost mark loses the line, and there is no repair.
Four damaged letters in a row end a stream, and so do 300 letters. So the page sends a long text in
lines of up to 30 letters, and, unlike the cameras' apps, takes the clear mark of a new line while the
letters of the old one are damaged. In simulation, without noise, 500 letters broke off at 300
before, and all arrive now.
On the camera all this takes 55 % of the processor's time, and no samples are lost (*seen*). The two
ends hear each other in the tests, with echoes of 2 to 30 ms.

### A remote control by sound

The game [shards](../../sdk/games/shards/src/main.rs) is played with the buttons of a web page, each a
tone that is on for as long as the button is held: 18375 Hz and 375 Hz more for each of the eight, and
a pilot at 18000 Hz. [receiver.rs](../../sdk/games/shards/core/src/receiver.rs) describes how it hears
them. In simulation a press or release takes at most 20 ms, and with an echo of 60 dB in 0.25 s a
release takes 73 ms; the microphone's blocks of 10 ms and the frames come on top. A press needs a tone
12 dB above the noise and no more than 21 dB below the strongest. In the emulator the receiver takes
8 to 9 % of the processor's time and the game 42 to 48 %, at 48 frames a second. **Not yet run on the
camera**: neither the delay nor the distortion there is known, and distortion of two tones falls on
the place of a third.

### How fast: a bench on the Mac

[modem.py](../../tools/modem/modem.py) plays any waveform and works on the recording afterwards: a sounding of
the channel, or a ladder of modulations with a convolutional code. The recorder is the Mac itself (loopback),
or the app `sweep`, which records up to 10 s and gives a CRC. **The camera has not been measured with it yet.**

*Seen*, 2026-12-31, **loopback on the Mac, not the camera**: built-in speakers to built-in microphone,
in a room with people and other sounds in the band. Peak and system volume together, in dB of full scale:

| Level | Band | A tone above the noise in 40 Hz | Distortion in the band | Steps of -6 and -12 dB gave |
|---|---|---|---|---|
| -57 | 17 to 22 kHz | 40 to 46 dB | -8 dB of the signal | -8.2 and -16.9 |
| -47 | 17 to 22 kHz | 48 to 56 dB | -10 dB | -1.8 and -9.7 |
| -37 | 18 to 21.5 kHz | 61 to 70 dB | -20 to -31 dB | -5.4 to -6.5 and -11.5 to -12.9 |

- 90 % of the energy of the echoes comes within 1 ms, 99 % within 12 to 15 ms; one echo is at 11.7 ms.
- The noise alone would allow 34 kbit/s at -57; with the distortion counted as noise, some 7 to 11.
- The gain is not steady: at -37, with the same samples played, it went from -7 to -1 dB about a second
  after the start in four runs, and stayed at -7 in a fifth. Each run at -37 was marked as disturbed, by
  another sound in the band or by this change itself.
- **The distortion comes from the microphone's side** (*inferred* from this): it follows the level that
  arrives, not the level played. At -37, the left speaker, near the microphone, gave -22 and -28 dB; the
  right one, which arrives some 25 dB weaker, -9 to -11 dB, as -57 from both does.
- In one ladder at -57, OFDM with DBPSK at rate 1/2 brought 1.7 kbit/s without an error, all overhead
  counted; a sound in the band spoilt the faster ones after it.
- Goodput in runs without a mark of a disturbance, 18 to 21.5 kHz, all overhead counted: D8PSK at rate 3/4,
  **5203 bit/s without an error at -37, -27 and -17 alike**. Another run at -37 without a mark brought only
  2289. 16-QAM lost blocks at each level, 64-QAM all.
- That it does not grow is the modem's doing, not the air's: in the simulation without noise, the clipping
  of the peaks to 6 to 9 dB, and echoes longer than the guard interval, hold the SNR of these signals at 9 to
  22 dB. So the most that the path allows is not known, and nothing above -17 has been played.
- Below 16 kHz, nothing that the signal caused was found up to -17, in the runs that were not too loud
  themselves.

[ofdm.js](../../tools/letters/phone/ofdm.js) has frames for a page, in a band of 3.5 kHz: DBPSK 1/2,
DQPSK 1/2 and 3/4, D8PSK 3/4, 1316, 2500, 3571 and 5000 bit/s for 500 bytes. *Run* in simulation: these
need 6, 11, about 14 and about 20 dB in the band. The receiver follows the clock's offset from symbol to
symbol: a device that moves by 1 cm/s changes it by 29 ppm, and one offset for a whole frame lost most
frames of DQPSK 3/4 at up to 100 ppm to and fro, in simulation. The band is at one of 21 places, 750 Hz or 24 carriers apart, from 3.0 to
6.5 kHz up to 18.0 to 21.5 kHz. The receiver looks for the chirp at all of them, with one spectrum for
each block of sound, and demodulates only where it finds one: 11 to 13 ms for each second of noise, in
node on the Mac. How much a phone needs is not measured.

Two more modes, *run* only in simulation and in headless browsers, fill 3.0 to 21.5 kHz with 591 carriers, after a
chirp and a header at the place as for the others: DQPSK 1/2 and 3/4 wide, 9091 and 11111 bit/s for 500 bytes,
11111 and 14286 for 1000. They are a loud hiss. At the same peak level and noise, they need about the level
that gives 18 and 22 dB to the 3.5 kHz modes, whose limit is the echoes, not the bandwidth: D8PSK 7/8 or 16-QAM
in 3.5 kHz would give 6300 to 6500 bit/s and need more. What is left of the last symbol repeats the code. The
receiver takes a wide symbol from the sound by one Fourier transform, and works in pieces, so that a page can stop
after 4 ms and go on with the next 20 ms of sound: 14 ms in all for a frame of 1000 bytes, in node on the Mac.
Each frame's entry in the page's log has the time of its decoding and the longest call, for a phone too.

The last places of the Speed slider in [the page](../../tools/letters/phone/app.js) send a text
as such frames, of up to 1000 bytes, one place for each mode, at the place that the Frequency slider gives.
With its microphone on, a page receives letters and frames at the same time, frames at any place, and
shows the mode, the net rate and the SNR of a frame, also of a damaged one. A frame's peak is that of a
letter, full scale at 0 dB; its mean power is some 5 dB lower, so a frame is weaker in the air than a
letter at the same volume.

*Seen* through the air on 31 December 2026, between a phone and the Mac, with the page's volume at 0 dB,
at 18.0 to 21.5 kHz, lines of 20 to 30 bytes (up to 1000 bit/s net):

| | Mode | Right | SNR |
|---|---|---|---|
| 18:17, about 30 cm apart | DQPSK 1/2 | 12 of 13 | 6 to 25 dB; the damaged one 6 dB |
| | DBPSK 1/2 | 2 of 2 | 16 to 18 dB |
| 18:24, distance not noted | DQPSK 1/2 | 2 of 5, and one not found | 7 to 14 dB; the damaged ones 7 and 9 dB |
| | DBPSK 1/2 | 4 of 5 | 5 to 9 dB; the damaged one 7 dB |

DQPSK 3/4 and D8PSK 3/4 have *run* only in simulation, D8PSK 3/4 also in headless browsers (Chromium and
WebKit), whose microphone was given the page's own output. From 18:34 to 18:37 500 bytes went right at
DBPSK 1/2 (3 of 3, 11 to 18 dB) and DQPSK 1/2 (1 of 1, 17 dB, 192 of 8076 bits corrected), and lines of
DQPSK 1/2 from 3.0, 6.0, 8.3, 9.0 and 12.8 kHz too, at 13 to 21 dB.

**Pictures** ([picture.js](../../tools/letters/phone/picture.js)): at most 320 x 240, 4000 bytes and 6 s
of sound in the mode of the Speed slider, and none at the speeds of the letters; in
frames of up to 500 bytes. Each holds a run of 16 x 16 pixel units of a baseline JPEG and where it belongs,
so a lost frame leaves its place blank; the tables, the same for each, are not sent. *Seen* on
31 December 2026, with an earlier format, DQPSK 1/2 from 14.4 kHz: 4 of 8 parts arrived, at 11 to 14 dB; the
damaged ones had 8 to 9 dB.

**The loudest clean volume**: the page plays a sound with a period of 4096 samples, tones in groups with
gaps between them. What the loudspeaker adds has the same period and falls into the gaps and below the band;
the noise of the room averages out over 8 to 24 periods. Clean is 30 dB below the tones in the gaps and 40 dB
below the band. *Seen*, 31 December 2026, on the Mac at system volume 0 dB, 18 to 21.5 kHz, from -24 to 0 dB: at
most -51 dB in the gaps and -44 dB below the band at any step, and -65 and -62 dB or less from -6 dB up. So the
Mac's volume has no clean limit there, and what holds the SNR of the modem's runs down does not repeat with
the signal. The page's test itself has *run* only with simulated loudspeakers, in Chromium and WebKit. It took the
place of one that heard any sound below 16 kHz as distortion, and gave -24 to -27 dB on the same Mac.

The page is on the web too, in `sound/` beside the emulator ([site.sh](../../emulator/site.sh)). Only
[serve.py](../../tools/letters/phone/serve.py) gives it a log.

Not known yet:

- how fast data could go to the camera, at which distance, and with other sounds in the room;
- whether the converter's input has a filter: without one, sound above 24 kHz appears mirrored below;
- how loud the camera's tones are beside the Mac's, whose system volume comes on top.

## What our drivers do about what is not known

- **USB, one queue for endpoints 1 and 2**: the driver stops 2, waits for the time of a packet, and
  looks for one before it empties the queue. It leaves endpoint 0 on after a packet, unlike the
  stock firmware. The disk counts on getting all the data asked for, and on the computer's reset if
  not.
- **Image converter**: the H92 SDK insists on pictures that start at a multiple of 64; the chip needs
  no more than 4.
- **Scaler**: no setting that reads RGB565 is known, so `Images::scale` converts the picture to 4:2:0 first. That way has
  *run* only.
- **Display**: the H92 SDK gives it a new address between two pictures.
- **Memory card**: [sdc.rs](../../sdk/gpcv2247f/src/sdc.rs) follows
  [the sequences](../hardware/soc/sd.md#sequences). The file system also reads back each block of
  its own that it writes, and writes it again if it is wrong.
- **Restart to the stock firmware's disk**: `CHANGES` in [rt.rs](../../sdk/h92/src/rt.rs) has
  [the words](firmware.md#words-of-the-restart). The H92 SDK does not silence the sound.
  Without the stock firmware in the flash it brings a loader of its own.
- **Image sensor**: [camera_writes.py](../../tools/camera_writes.py) makes
  [the H92 SDK's table](../../sdk/h92/src/sensor/stock.rs) of the stock firmware's writes.

## How the H92 SDK reads them

[keys.rs](../../sdk/h92/src/keys.rs) looks at the input every 4 ms. A look is the median of 5
readings, and of 15 above 3550. Three looks must agree, within 8 near the shutter, else 20. Four
are asked for where the way to one value leads past another. The keys are then those whose
calculated value, with the battery's of the moment, is nearest; keys that were already held count
for more. The shutter with right counts as the shutter alone. Each time the shutter is held alone,
its own value is corrected.

*Seen* on one camera, on USB, battery value 511: each single key but the power key; the shutter with
the projector's key, left and the check mark, either key first; left with right, left with the check
mark, projector with right. Each was reported as itself, with no other key in between. While a thumb
went from the shutter to right with the projector's key held, 6 of 7 passes gave these two keys
only; one ended with the check mark for 57 ms, and whether the thumb touched that key is not known.
Right is reported only once the shutter is let go.
