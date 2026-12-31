/* The port's sound (../port/sound_h92.c) on the computer that runs the test, with a game that stops now and then:
 * the sound comes back after each stop. Prints nothing if all is well. */
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

/* In place of plat.h and common.h, which the port's file includes */
#define PLAT_H
#define COMMON_H
typedef uint32_t u32;
typedef int16_t s16;
static u32 sound_frequency, sound_freq_bits, waiting;
static uint64_t micros;
static bool (*play)(int16_t *, size_t, void *);

static uint64_t h92_micros(void) { return micros; }
static void h92_sound_output_rate(u32 rate) { (void)rate; }
static void h92_sound_stream(bool (*fill)(int16_t *, size_t, void *), void *data) { play = fill, (void)data; }
static u32 sound_read_samples(s16 *to, u32 n) {
    if (n > waiting) n = waiting;
    for (u32 i = 0; i < 2 * n; i++) to[i] = 1000;
    waiting -= n;
    return n;
}

#include "../port/sound_h92.c"

enum { BLOCK = 164, PICTURE = 20000 };

static int16_t block[BLOCK];

/* What is played in this time */
static void run(uint32_t time) {
    static uint64_t next;
    const uint64_t end = micros + time;
    for (; next <= end; next += BLOCK * 1000000ull / RATE) {
        micros = next;
        play(block, BLOCK, NULL);
    }
    micros = end;
}

int main(void) {
    static const uint32_t stops[] = {50000, 200000, 1000000};
    int wrong = 0;
    plat_start_sound();
    plat_pause_sound(false);
    for (int i = 0; i < 300; i++) {
        const uint32_t stop = stops[i % 3];
        for (int picture = 0; picture < 50; picture++) {
            run(picture == 0 ? stop : PICTURE);
            waiting += RATE / 60 + 1;
            plat_take_sound();
        }
        if (written - taken > RING || block[BLOCK - 1] != 1000) {
            printf("stop %d of %u us: %u in the ring, plays %d\n", i, stop, written - taken, block[BLOCK - 1]);
            wrong = 1;
        }
    }
    return wrong;
}
