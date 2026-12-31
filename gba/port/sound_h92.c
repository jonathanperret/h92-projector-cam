/* From the engine's sound to the H92 SDK's: one channel, 16384 samples a second.
 *
 * The program puts samples in a ring once for each picture of the game, the H92 SDK takes them in an interrupt every 10 ms.
 * A game that is too slow makes fewer samples than that takes. They are then played as slowly as they come, with a
 * lower pitch, since a sound with gaps is worse. The ring's level corrects the speed, for the two clocks too. */
#include <stdio.h>

#include "common.h"

#include "plat.h"

enum {
    RATE = 16384,
    RING = 4096,
    WANTED = 900,       /* samples in the ring before a picture's are added */
    AGAIN = 400,        /* after a gap: goes on with this many */
    ONE = 1 << 16,
    FASTEST = ONE + ONE / 160,
    SLOWEST = ONE / 4,
};

static int16_t ring[RING];
static volatile uint32_t written, taken;
static volatile bool silent = true;
static volatile uint32_t speed = ONE;   /* samples of the ring for each that is played */

static bool fill(int16_t *to, size_t n, void *data) {
    static int16_t last;
    static uint32_t part, now = ONE;
    static bool dry;
    (void)data;
    uint32_t at = taken;
    const uint32_t have = written - at;
    now += ((int32_t)speed - (int32_t)now) / 4;
    /* Rather slower than a gap: never past the last sample, since `have` would then be a huge number */
    const uint32_t most = have > 2 ? (have - 2) * ONE / n : 0;
    const uint32_t step = now < most ? now : most;
    if (dry && have >= AGAIN) dry = false;
    if (step < SLOWEST) dry = true;
    if (silent || dry) {
        /* Nothing comes: from the last sample softly to silence */
        for (size_t i = 0; i < n; i++) {
            to[i] = last;
            last -= last / 32;
        }
        return true;
    }
    for (size_t i = 0; i < n; i++) {
        const int32_t a = ring[at % RING], b = ring[(at + 1) % RING];
        to[i] = (int16_t)(a + (((b - a) * (int32_t)(part >> 1)) >> 15));
        part += step;
        at += part >> 16;
        part &= ONE - 1;
    }
    last = to[n - 1];
    taken = at;
    return true;
}

/* Once for each picture: how fast to play what comes. Four pictures of five may be left out, and those take less time, so
 * all is averaged over more than that: else the pitch would waver. */
static void set_speed(uint32_t samples, bool first) {
    enum { PICTURES = 32, LEVELS = 8 };
    static uint32_t before, sum, time;
    static int32_t level;   /* LEVELS times as much */
    const uint32_t now = (uint32_t)h92_micros(), took = now - before;
    before = now;
    if (first || took > 200000) {
        /* As if the last pictures had been in time */
        sum = PICTURES * RATE / 60;
        time = PICTURES * 1000000 / 60;
        level = LEVELS * WANTED;
        speed = ONE;
        return;
    }
    sum += samples - sum / PICTURES;
    time += took - time / PICTURES;
    const uint32_t comes = (uint32_t)((uint64_t)sum * (1000000ull * ONE / RATE) / time);
    const int32_t have = (int32_t)(written - taken);
    level += have - level / LEVELS;
    /* A quarter faster for twice as much as wanted, and slower at once if little is left */
    int32_t more = (level / LEVELS - WANTED) * 64 / WANTED;
    if (more > 64) more = 64;
    if (have < WANTED / 2) more -= (WANTED / 2 - have) * 128 / WANTED;
    const uint32_t goal = comes * (uint32_t)(256 + more) >> 8;
    speed = goal > FASTEST ? FASTEST : goal < SLOWEST ? SLOWEST : goal;
}

void plat_start_sound(void) {
    sound_frequency = RATE;
    sound_freq_bits = 14;
    h92_sound_output_rate(RATE);
    h92_sound_stream(fill, NULL);
}

void plat_pause_sound(bool on) {
    if (on) silent = true;
    else {
        /* Some silence first, for what the first pictures lack */
        taken = written;
        for (int i = 0; i < WANTED; i++) ring[written++ % RING] = 0;
        set_speed(0, true);
        silent = false;
    }
}

void plat_take_sound(void) {
    static s16 samples[2 * 512];
    static uint32_t made;
    u32 n;
    set_speed(made, false);
    made = 0;
    while ((n = sound_read_samples(samples, 512)) != 0) {
        for (u32 i = 0; i < n; i++) {
            /* What does not fit is lost: the program is faster than the sound, which the pace prevents */
            if (written - taken >= RING - 4) return;
            ring[written % RING] = (int16_t)((samples[2 * i] + samples[2 * i + 1]) >> 1);
            written++;
            made++;
        }
    }
}
