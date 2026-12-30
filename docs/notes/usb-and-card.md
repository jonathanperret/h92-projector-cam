# Over USB, and on the card

First look on 2026-12-29, with the stock firmware, the camera plugged into a Mac. Nothing was
sent to the camera but what macOS sends to a USB disk or a webcam, standard descriptor
requests, and the one vendor command told below.

## The cable

The owner reports: with a USB-C to USB-C cable nothing happens; with a USB-C to USB-A cable and
an A to C adapter the camera is seen. The cause: the camera's socket has no pull-down resistors on
its CC pins (stated as certain by the owner, 2026-12-30; how it was checked is not recorded).
Whether a USB-C charger was tried is not
recorded. For users: [usb.md](../usb.md).

The owner also reports (2026-12-30) that the short USB-A to USB-C cable supplied with the camera is
power-only: it cannot be used to connect to a computer.

## What the camera is over USB

| State | USB ID | What it is | How known |
|---|---|---|---|
| No card | `1b3f:2002` | A UVC webcam, "GENERAL - UVC" | *Seen* (`ioreg`, descriptors read with libusb) |
| A card in | `1b3f:8301` | One mass-storage interface: the card as a disk | *Seen* (`ioreg`) |

With a card in, *seen*:

- Vendor ID `0x1b3f` is Generalplus's; product ID `0x8301`; device release 1.00; USB 2.0,
  high-speed (480 Mbit/s); device class 0, one configuration.
- No manufacturer string. The product string and the serial number string are the same string,
  `eEGENARPLUL-SSMC` (close to the letters of `GENERALPLUS-MSDC`, out of order).
- Interface 0: class 8, subclass 6, protocol `0x50` (mass storage, SCSI, bulk-only), 2
  endpoints.
- SCSI inquiry: vendor `GENPLUS`, product `USB-MSDC DISK A`, revision `1.00`.
- The disk is the whole card: 61071360 blocks of 512 bytes, writable.

Without a card, *seen*:

- `1b3f:2002`, device release 1.00, USB 2.0, high-speed; device class `0xEF`/2/1 (interface
  association); manufacturer string `GENERAL`, product string `GENERAL - UVC`, no serial number.
  One configuration, 225 bytes, bus-powered, 100 mA.
- Interface 0, video control (UVC 1.00, clock 6 MHz): camera terminal 1, selector unit 4,
  processing unit 5 with the brightness control only, output terminal 3; interrupt endpoint
  `0x83`, 64 bytes.
- Interface 1, video streaming: one format, MJPEG, with one frame size, 1280×720 at 30 frames
  per second only (frame interval 333333 × 100 ns), and a 1280×720 still image. Isochronous
  endpoint `0x85` (asynchronous), 256, 512 or 1024 bytes per microframe in alternate settings
  1 to 3.
- No audio interface. No frame has been captured yet.
- A few seconds pass between plugging in and the device showing up.

**The processor is therefore a Generalplus one** (*inferred* from the vendor ID, the inquiry
strings and the `GPEncoder` comment below). Which one is not known.

The K27 print camera, also Generalplus, has the same two IDs: `1b3f:2002` "GENERAL - UVC"
without a card, and `1b3f:8301` with the same inquiry strings in its disk mode, but at full speed
(12 Mbit/s) (*seen on the K27*). Its stock firmware answers vendor SCSI commands from `0xF0` up in
that mode.

**This camera answers the `F0F0` handshake** (*seen* on 2026-12-29, sent once with
[tools/handshake.py](../../tools/handshake.py)): to `F0 F0`, the 7 bytes `EA C1 46 CD 5B CF 2F`, zeros
and `GP`, it gave the 2 bytes `43 47`, the sum of the 7 bytes XOR `0x4750`, then status 0. The
card was mounted again by macOS afterwards. No other vendor command was sent that time.

**The memory-read commands are refused** as shipped (*seen* 2026-12-29): a read of the word at 0
with `FD28`, and of a 512-byte block at 0 with `FF28`, both stall the data stage and return status
`0x01` with sense key `0x02` (NOT READY), ASC/ASCQ `04/01` ("logical unit in process of becoming
ready"). The command is recognized (not an illegal-request sense); the stock firmware gives a
generic not-ready failure, consistent with a closed lock. The stock firmware's code confirms it
(*read*): these commands need a lock word to be 2, the handshake sets it to 1, and nothing in the
stock firmware sets it to 2.

**No over-read leak from the handshake** (*seen* 2026-12-29, [tools/overread.py](../../tools/overread.py)):
asking for 16, 64 or 512 bytes in the handshake's IN transfer gives back only its 2 bytes and a
stall, status 0. The reply is a fixed size, not sized from the host's length.

`F0FF` does not open the lock (*read*). **Since 2026-12-29 the owner's camera runs a patched
firmware** in which the handshake opens it, and `FD28` reads RAM (*seen*):
[firmware.md](firmware.md#unlocking-the-usb-memory-commands). The refusals above
are those of the stock firmware.

Because the IDs are the same, tools made for the K27 take this camera for a K27: do not use them
here. This project has its own broker, [tools/gpbroker.py](../../tools/gpbroker.py), which passes only
commands that read, and word writes to a few RAM addresses.

## What the camera writes to a card

The card: 32 GB, FAT32 with 16384-byte clusters, one MBR partition, blank before it went into the
camera (owner). The volume name `PROJCAM` is presumed to be the owner's. *Seen* after the camera
had it:

| Path | Content |
|---|---|
| `MP3/`, `Myvideo/`, `STORY/`, `VIDEO/` | Empty |
| `PHOTO/PHO00000.JPG` to `PHO00003.JPG` | Four photos, 89 to 230 kB |
| `SYSTEM/forva.bat` | An empty file (0 bytes): the list of favourite photos ([firmware.md](firmware.md#systemforvabat-the-list-of-favourite-photos)) |

- The six folders are dated 2026-04-17 18:10:38, the photos 18:26, `forva.bat` 18:32: the
  camera's clock, which was not set.
- The photos: 1152×864, baseline JPEG, YCbCr 4:2:0. The file starts with the frame header
  (`SOF0`), then a comment `GPEncoder`, two quantization tables, a restart interval, four
  Huffman tables; the scan starts at offset 610. No JFIF and no Exif segment.
- `GPEncoder` is also the comment in the K27's photos.
- No video had been recorded at that first look. On 2026-12-30 `VIDEO/` held `MOV00000.AVI`
  (11.8 MB) and `MOV00001.AVI` (5.1 MB); their content has not been examined.
- macOS added `.Spotlight-V100/` and `.fseventsd/` to the root when it mounted the card.

## A video from elsewhere

On 2026-12-30 a video of 3 min 39 s, made on the computer, was copied to the card as
`VIDEO/MOV00002.AVI`, the first free number. The owner was asked to play it from Album, My videos,
with the projector on, and reports that it was fine (*seen*). The file: AVI, Motion JPEG 640x480
4:2:0 at 30 pictures a second, 16-bit mono sound at 16000 samples a second, 76 MB, made with

```sh
ffmpeg -i IN.mp4 -map_metadata -1 -fflags +bitexact -vf scale=640:480,fps=30 \
  -c:v mjpeg -huffman default -pix_fmt yuvj420p -q:v 4 \
  -c:a pcm_s16le -ar 16000 -ac 1 MOV00002.AVI
```

`scale=640:480` suits a 4:3 picture. `-huffman default` keeps the standard Huffman tables, as a
precaution: whether the camera takes ffmpeg's own was not tried. In the emulator the same file plays
in the projection as well, with the projector switched on in the home menu before Album is opened
(*run*).
