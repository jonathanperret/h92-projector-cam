// What the sound device (a plug-in of macOS's sound server) and the program `display` agree on.
#pragma once

// The device listens here, on this computer only. It is there for macOS while a program is connected, and sends the program
// what macOS plays on it: samples, signed, 16 bits, low byte first, one channel, nothing between.
#ifndef H92_SOUND_PORT
#define H92_SOUND_PORT 18578
#endif
#define H92_SOUND_RATE 48000
