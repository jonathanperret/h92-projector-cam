# DOOM

The first episode of DOOM on the camera and its projector: 320 x 240 pixels, up to 35 pictures a
second (the game's own pace), with sound effects and music. It is
[GBADoom](https://github.com/doomhack/GBADoom) on the camera's [SDK for C](../sdk/h92-c).

⚠️ **Saving a game to a card on the camera can damage the card's file system**, and files can be lost: seen
once, the cause is not found yet. Until it is, use a card that holds nothing you want to keep.

## To play

In the browser, without a camera: choose DOOM on the
[emulator's page](../emulator/README.md#the-web-page).

The game's data is the shareware's, in **version 1.9**: [shareware/doom1.wad](shareware), which is
[not under this repository's licences](shareware/README.md). No other data works, not even DOOM's
full version.

Build the game and copy both files to the card, in this computer's card reader, from the
repository's main folder. It takes what the SDK for C takes; `/Volumes/CARD` is the card's folder:

```sh
python3 doom/build.py
python3 sdk/install.py /Volumes/CARD doom/build/doom.elf doom/shareware/doom1.wad
```

They go to the folder `APPS`, and the game is then in the camera's
[launcher](../sdk/README.md#the-launcher).

With `doom1.wad` in the card's folder `APPS`, the game can also be sent to the camera without the
launcher, or run in the emulator:

```sh
# On the camera:
python3 doom/build.py --run --camera
# In the emulator's window:
python3 doom/build.py --run --card-file doom/shareware/doom1.wad
# In the emulator, only the picture at the end:
python3 doom/build.py --run --card-file doom/shareware/doom1.wad --screen a.ppm --limit 700M
```

| Key | In the game | In a menu |
|---|---|---|
| Projector | Forward, while turning or firing too. A tap goes on by itself | Up |
| Left | Back; stops going forward | Down |
| Shutter, Right | Turn left, right, while going forward, back or firing too | Less or back, more or choose |
| OK | Fire; in front of a door or a switch, use it | Choose |
| Power, a tap | Next weapon | Back |
| Power, 0.6 s | Menu | Close the menu |
| Power and Projector together | Projector on or off | The same |
| Power, 3 s | Ends the game: back to the launcher, or the camera restarts | The same |

With `--wide`, `build.py` makes a version with finer walls and creatures, in 320 columns instead of
160 that are two pixels wide. In the emulator, over all nine maps, a picture takes 12.8 ms to draw
instead of 11.1, and 25.6 instead of 20.3 at most: still 35 pictures a second nearly all the time.
The detail setting in the options then changes nothing.

The camera sees two keys at a time. The tap that keeps the player going leaves both for turning and
firing. He always runs, unless the options say otherwise. The map is in
the menu. A saved game, in `APPS/doom.sav`, holds the map, the weapons and the ammunition, not the
place on the map: it starts at the map's beginning.

## Licence and origin

**All of this folder but [shareware](shareware) is under the GNU General Public License, version 2
or later**: [LICENSE](LICENSE). The MIT licence of the rest of the repository does not apply here.

**A built DOOM**, `doom.elf`, holds this folder's code and the SDK's. The SDK's code is under the
MIT licence, which allows this, but the file as a whole is under the GPL. Who gives it to others
must also give, or offer, the complete source code it was built from, this folder and the SDK,
under the GPL's terms, and keep the licence notices of both.

**The data** in [shareware](shareware) is id Software's and is under neither licence:
[its terms](shareware/README.md). Do not change it, and do not add anything made from it.

| Folder | What it is |
|---|---|
| [engine](engine) | GBADoom, a PrBoom made small for the Game Boy Advance, at commit `7763f5f9adf18f83a59093bc1ab786fe2c36591f` of its repository, with the changes of `vision-print-cam-doom-fork`, branch `doom1-wad`, commit `b3dcf11`: larger pictures, no Game Boy hardware, the original `doom1.wad`. These are marked "Changed for the JT5295 port". What was changed after that is marked "Changed for the H92 port", but for headers left out that are not used |
| [port](port) | The camera's side. `wad.c`, `wad_convert.c`, `music_fm.c`, `tour.c` and the tables come from the same fork; the other files are new |

## For those who change it

- [port/wad.c](port/wad.c) reads from the card what a map needs, and converts it; between two maps
  the old one's data goes.
- [port/i_sound_h92.c](port/i_sound_h92.c) mixes eight effects and the music, played by an
  imitation of the FM sound chip with the instruments of `doom1.wad`, in the SDK's sound interrupt.
- Drawing calls `plat_poll` on its way: the keys must be looked at every few milliseconds.
- `python3 doom/test.py doom/shareware/doom1.wad` tries every key in the emulator, and opens a door;
  with `--tour` the game plays all nine maps by itself; `--wide` tests that version.
- `DOOM_WAD=$PWD/../../doom/shareware/doom1.wad cargo test --release --test doom`, in
  [sdk/tests](../sdk/tests), starts it from the launcher and makes sure that it sends sound to the
  output.
- `build.py --stats` prints pictures a second and the time to draw one. The emulator counts two
  clock cycles for each instruction and has no cache, so times on the camera differ.

The icon, two shotgun shells, was drawn for this port; it is not a picture of the game.
