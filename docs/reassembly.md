# Putting the camera back together

The [teardown photos](../photos/teardown-01-shells-split.jpg) in reverse, replaced by photos of the
reassembly where there is one (from picture 2 on). Yellow marks are screws,
blue marks are parts and plugs. The positions are *seen* in the photos; what is *inferred* says so.
Pictures 1 to 8 are all turned the same way: lens up, battery socket on the left, USB socket on the
right. What no photo shows is listed [at the end](#what-the-photos-do-not-show).

Screws counted: 4 for the board, 4 for the projector unit, 6 for the tray, 2 for the battery strap,
2 for the fan, 2 for each blue cap, 1 for each button board. Lengths were not noted: keep each group
apart, and do not force a screw.

## Before you start

- Unplug USB **and the battery**, and take away the wire used on the flash's pin.
- Take the card out, and make sure that it holds no `xno_upgrade.bin`: with that file the camera
  flashes itself again at the next start on battery ([next steps](next-steps.md)).

## Flat cables: the ZIF sockets

The camera, the projector panel and the main screen have flat cables in ZIF sockets (*zero insertion
force*): the cable slides in freely, and a black lid then clamps it. Never push or pull a cable
while the lid is down.

![An empty ZIF socket, and one with its cable](../photos/reassembly/zif-sockets.jpg)

Above, the empty socket of the projector panel; below, the main screen's with its cable in.

The board prints 下接翻盖 beside each: contacts at the bottom, flip-up lid. So:

1. **Open.** Lift the free edge of the black lid gently with a fingernail or a plastic tool. It
   turns up on its hinge and stays on the socket. It is fragile: do not pull it off.
2. **Turn the cable the right way.** Its bare contacts face **down**, to the board. It comes from
   the lid's side, not from the side of the soldered contacts. The numbers printed on the cable
   match those on the board: 1 beside 1, and 22 beside 22 (20 for the camera).
3. **Insert.** Slide it in straight, without force, until it stops. The edge of the cable must be
   parallel to the socket: a slanted cable can connect the wrong contacts.
4. **Close.** Hold the cable in place, and turn the lid down until it is flat along its whole
   length.
5. **Check.** A very light tug must not move the cable. If it slips or sits askew, open and start
   again.

To take a cable out: lift the lid first, then slide the cable out. Do all this with the battery and
USB unplugged. How the lid moves is common to such sockets, not read in a data sheet of these.

## Cables, in order

| | Cable | Socket | Step |
|---|---|---|---|
| 1 | **Loudspeaker** | 喇叭, under the board | 1, before the board goes in |
| 2 | Camera, flat | 摄像头 | 2: still plugged in; check it before the projector unit covers it |
| 3 | Projector panel, flat | 投影屏 | 4 |
| 4 | Lamp | 投影灯 | 4 |
| 5 | Fan | 风扇 | 6 |
| 6 | Main screen, flat | 主屏 | 6 |
| 7 | Button boards, red and black wires | `KEY1`, `KEY2` | 6 |
| 8 | **Battery** | 电池 | 7, last |

The microphone's wires are soldered.

## 1. Loudspeaker cable

![Loudspeaker and the underside of the board](../photos/reassembly/1-speaker.jpg)

The loudspeaker was never taken out of the shell: only its cable was unplugged. **Plug the cable
into the socket 喇叭 on the underside of the board**, before the board goes in: it cannot be reached
afterwards. The board is shown from below, so its USB socket is on the left.

## 2. Board

![The board in the shell](../photos/reassembly/2-board.jpg)

1. Lower the board, processor side up, over the four pegs E1 to E4. The USB-C socket goes to its
   opening in the shell. Do not pinch the loudspeaker's wires.
2. Push the microphone into its slotted holder on the shell's wall, by S2, wires towards the board
   (picture below).
3. Screw S1 to S4. The photo was taken before the screws went in; S3 is under the red wires.
4. Leave E1 to E4 empty: they are for the projector unit. The two small holes beside the wide notch
   had no screws either.

**Check that the camera's flat cable is fully in and its lid is down**: the projector unit covers
its socket. The cable leaves on the side of the battery socket.

![The microphone in its holder](../photos/reassembly/2-microphone.jpg)

## 3. Projector unit

![The projector unit in the shell](../photos/reassembly/3-engine.jpg)

1. Blow the dust off the glass and the lenses, and do not touch them.
2. Set the unit on the board, lens to the front. Bring the camera's cable out between the unit and
   the shell, on the battery side. Keep the wires and flat cables from under the unit.
3. Screw E1 to E4, through the unit into the pegs. E2 and E3 are between
   the lens plates; move the camera's cable aside to reach E4. What look like two more screws on the
   right are reflections in the wall.

In the photo the outer lens is off (it goes back in
[step 8](#8-outer-lens-and-a-try-before-closing)), and the lamp is not plugged in yet.

## 4. Projector panel and lamp

![The sockets of the board](../photos/reassembly/4-connectors.jpg)

The photo shows the board alone, to make the sockets visible. Only two are used now; the others wait
for their parts, in steps 6 and 7.

1. **Projector panel** (投影屏): the flat cable from the projector unit, in a
   [ZIF socket](#flat-cables-the-zif-sockets). It folds round and enters from the rear, 1 on the
   left and 22 on the right. It comes first, while no wires are in the way of the lid.
2. **Lamp** (投影灯): the thick red and black wires from the heat sink, red at `+`. The projector unit
   partly covers this socket (picture 3). Lift the flat cable aside gently to reach it, without
   pulling on it.

## 5. Tray

![The tray on the projector unit](../photos/reassembly/5-tray.jpg)

Check the glass for dust once more: the tray closes the optics. Put it on, and screw T1 to T6.

## 6. Fan and main screen

![The fan on the tray](../photos/reassembly/6-fan.jpg)

1. Plug the fan into its socket (风扇, picture 4), red at `+`. The projector panel's cable passes over
   the socket: lift it aside gently.
2. Set the fan over the heat sink, the side with the open blades and the smooth hub up, its wires
   leaving at the corner by F1. Screw F1 and F2; the two other corners had no screw.
3. Turn the blades with a finger: no wire may touch them.

B1 and B2 are the posts for the battery's strap, in the next step.

![The main screen on its cable](../photos/reassembly/6-screen.jpg)

4. **Main screen** (主屏): plug in its flat cable, in the other
   [ZIF socket](#flat-cables-the-zif-sockets) of 22 contacts. It enters from the lens side, 22 on
   the left and 1 on the right, then folds back over the socket. The screen stands across the rear,
   face outwards, behind the fan and the tray. Its adhesive sticks to the bottom of the blue case:
   plug in and check the cable first, then place the screen and press on its frame, not on the
   glass.
5. **Button boards**: plug them on the red wires (`KEY1`) and the black wires
   (`KEY2`), if they are not there yet.

## 7. Battery

![The battery in the tray](../photos/reassembly/7-battery.jpg)

1. Move the camera's cable out of the tray. Lay the battery in it, wires towards the fan and out on
   the side of the battery socket. The photo was taken before the strap went on.
   A weak adhesive holds the battery to the tray: place it right the first
   time, then press it down gently with a flat hand. To take it off again, peel it slowly, without
   bending the battery or prying with metal.
2. **Plug in the battery** (电池). The board prints `-` and `+` beside the socket: check that the
   black wire is at `-` and the red at `+`.
3. Check now that the camera starts, with the power button: bottom left, seen from the rear. Leave
   the projector off until step 8, and switch the camera off again.

![The strap over the battery](../photos/reassembly/7-strap.jpg)

4. Put the strap across the battery, from B1 beside the lens to B2, and screw both. The camera's
   cable and the fan's wires stay out from under it. The strap must hold the battery without
   pressing into it.
5. Arrange the cables as in the photo, clear of the fan's blades.

## 8. Outer lens, and a try before closing

![The outer lens on the projector unit](../photos/reassembly/8-lens.jpg)

If the outer lens was taken off, as in [this photo](../photos/engine-in-lower-shell.jpg), put it
back now, to try the projector. It can also come off and go back with the shells closed, as long
as the blue ring is off. It **screws in**: wipe off dust and fingerprints, set it straight in the
front ring of the projector unit, and turn it by hand, without force. If it binds at once, back it
out and start again. It is also the focus: turning it makes the projected picture sharp.

Start the camera, and check the screen, the buttons, the sound and the camera's picture. Then switch
the projector on for a few seconds only, and **check that the fan turns**. If it does not, switch
off and look at its plug: the lamp is meant to be cooled. Switch the camera off before going on.

## 9. Closing the case

![The camera in the upper shell](../photos/reassembly/9-camera.jpg)

This is a view from the front, with the lens towards you.

1. Push the camera into its slot at the front of the upper shell, lens forward and cable inwards. It
   must not turn or lean.
2. Lower the upper shell onto the other, watching the **two flat cables**. A pinch or a sharp crease
   can break them:
   - **Camera sensor**: it runs from the camera, over the battery, and down between the tray and the
     shell on the battery side. Its slack folds in a loose loop above the battery, not across the
     edge of the shell.
   - **Main screen**: at the rear, it wraps round the edge of the screen on the USB side and goes in
     through the opening beside it (picture below). The two shells meet around the screen: keep the
     cable inside the opening, not between the shells or under the screen's frame.

   Keep the battery's and the fan's wires out of the seam too. The button boards stay out at the
   rear.
3. Press the shells together until the clips meet all round. If a gap stays, open and look for a
   cable: do not force it. Then try the camera's picture and the main screen again.

![The shells together, from the USB side](../photos/reassembly/9-shells.jpg)

4. Check that a USB-C plug goes into its slot.

![The blue cap on the USB side, with its cover open](../photos/reassembly/9-cap.jpg)

5. Put the blue cap on the end of the grip on the USB side, with its opening over the USB-C socket
   and its hinge towards the front. Open its cover and drive in the two screws, C1 and C2. They go
   into the two holes of the end panel, one in each shell, so they also hold the shells together
   (*inferred*). Check the USB-C plug again, then close the cover.

![The blue cap on the memory card side, with its cover open](../photos/reassembly/9-cap-card.jpg)

6. Put the other blue cap on the memory card side in the same way, with screws C3 and C4. The two
   caps look alike: this one has a memory card symbol moulded above its lower screw, and a smaller
   opening. Check that the card goes in, then close the cover.

![The rear, with the screen in its recess](../photos/reassembly/9-rear.jpg)

7. At the rear, check that the main screen sits flat in its recess, with its cable free in the
   opening on the right.
8. Fold the wires in, and lay the button boards in their rims, buttons outwards: `KEY1` (red wires)
   on the left, `KEY2` (black wires) on the right. The notch at the top of each board fits the peg,
   with the tab outwards. Fix each board with one screw in its **tab**, K1 and K2.

   **On `KEY2`, do not put the screw in the hole at the bottom of the board: the microphone is
   behind it.** That hole stays empty.

![The button boards, each held by one screw in its tab](../photos/reassembly/9-buttons.jpg)

![The rear part, almost on, seen from above](../photos/reassembly/9-rear-part.jpg)

9. Fit the rear part, with the window over the screen and the power key at the bottom left, seen
   from the rear. Clips hold it: along the top edge there is one in the middle and one at each
   end. The slots along the bottom edge are probably for clips too (*inferred*). Line the clips up
   with their slots, then press along the edges until no gap is left. Do not press on the window.
10. Press each of the six keys: it must click and come back up.

![The inside of the blue ring, beside the outer lens](../photos/reassembly/9-ring.jpg)

The blue ring is in two parts: the outer part, and an inner sleeve that turns in it and has three
forks. The outer lens has three small pins on its edge. The pins probably sit in the forks, so that
turning the sleeve turns the lens and sets the focus (*inferred*).

11. Check that the outer lens and the camera are clean, and that the lens is back in the projector
    unit ([step 8](#8-outer-lens-and-a-try-before-closing)).
12. Turn the sleeve until its three forks line up with the three pins of the lens (*inferred*).
13. Put the ring on the front. It fits only one way round: the camera window, at its narrow end,
    goes over the camera. The outer part is probably pushed straight on until it clicks, not
    turned (*inferred*). Do not press on the camera.
14. Turn the sleeve gently both ways: the lens must turn with it. If it does not, take the ring
    off and line up the forks again.

## What the photos do not show

- The inside of the rear part, and its bottom edge.
- How the lens's pins, the ring's forks and the projector unit work together.
- Any other screws between the two shells. The front corners of the shell have two holes that could
  take some (*inferred*).

Photograph these while closing the case, to complete this page.
