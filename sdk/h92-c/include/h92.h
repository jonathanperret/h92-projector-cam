/* The H92 projector camera for programs in C. The library behind this header is the Rust SDK (../README.md).
 *
 * The program is `int main(void)`. It has the whole camera: the stock firmware does not run beside it. When it returns,
 * the camera restarts with the program in its flash; so it does at any time when the power key is held for 3 seconds.
 *
 * There are no threads. Call these functions from the program only, never from an interrupt (the `fill` of a sound). What is wrong and can be
 * noticed (a bad address, a block freed twice, a failed assert) stops the program with a message on the screen; a key
 * then restarts the camera. */
#ifndef H92_H
#define H92_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* ---- Screen: 320 x 240 pixels of 16 bits (5 red, 6 green, 5 blue). The projector shows the same picture. */

enum { H92_WIDTH = 320, H92_HEIGHT = 240 };

/* A colour from red, green and blue, 0 to 255 each. */
#define H92_RGB(r, g, b) ((uint16_t)(((r) & 0xF8) << 8 | ((g) & 0xFC) << 3 | ((b) & 0xFF) >> 3))

/* What is drawn stays in memory until h92_show or h92_swap sends it. Both return at once unless the picture before is
 * still on its way. False: the screen did not answer, which should not happen.
 * h92_show keeps the picture, to go on drawing on it. h92_swap goes on with an older one: for programs that draw each
 * picture whole, and faster. */
bool h92_show(void);
bool h92_swap(void);
/* Pictures start with the panel's refresh, so that none is shown half old, half new: 49.76 a second at most. With false
 * they do not, and 62 a second can be sent. */
void h92_screen_in_step(bool on);

/* These are clipped to the screen; a width or height below 0 is nothing. */
void h92_clear(uint16_t colour);
void h92_fill(int x, int y, int width, int height, uint16_t colour);
/* Text from its top left corner, in letters of 6 x 13 or, `large`, 10 x 20. "\n" starts a new line. */
void h92_text(int x, int y, const char *text, uint16_t colour, bool large);
/* A picture held in rows, from its top left corner; `pitch` is the number of pixels from a row to the next. */
void h92_draw(int x, int y, int width, int height, const uint16_t *pixels, size_t pitch);
/* The same with 8 bits a pixel, looked up in a palette of 256 colours. */
void h92_draw_indexed(int x, int y, int width, int height, const uint8_t *pixels, size_t pitch,
                      const uint16_t *palette);

/* A whole picture held in rows, 320 x 240. The chip's image converter does it, in 2.7 ms, if the picture starts at a
 * multiple of 64 bytes: aligned_alloc(64, ...) or _Alignas(64). False: the converter did not answer. */
bool h92_draw_rows(const uint16_t *rows);

/* The picture in memory, for direct access. The panel is mounted a quarter turn round, so the pixels go UP THE COLUMNS:
 * (x, y) is at h92_at(x, y). Going up or down a column is therefore the fast way to draw. The address changes with each
 * h92_show and h92_swap. */
uint16_t *h92_frame(void);
static inline size_t h92_at(int x, int y) { return (size_t)(x * H92_HEIGHT + H92_HEIGHT - 1 - y); }

/* The screen's light. Without it the projector still shows the picture. */
void h92_screen_light(bool on);
/* All colours inverted, on the projector too, until switched back. */
void h92_screen_invert(bool on);

/* ---- Projector and LED */

/* The lamp and its fan. Do not look into the lens. */
void h92_projector(bool on);
bool h92_projector_is_on(void);
/* The blue LED below the power button. */
void h92_led(bool on);

/* ---- Keys. Of the five beside the power key only ONE is seen at a time. */

enum {
    H92_KEY_NONE = 0,
    H92_KEY_PROJECTOR = 1, /* left, top: a projection screen. Up, in games */
    H92_KEY_LEFT = 2,      /* left, middle: a triangle */
    H92_KEY_POWER = 3,     /* left, bottom. Held for 3 seconds, it always restarts the camera */
    H92_KEY_SHUTTER = 4,   /* right, top: a camera. Down, in games */
    H92_KEY_RIGHT = 5,     /* right, middle: a triangle */
    H92_KEY_OK = 6,        /* right, bottom: a check mark */
};
typedef struct {
    int key;
    bool pressed;     /* false: let go */
    uint32_t held_ms; /* how long it was held, when it is let go */
} h92_event;

/* What has changed since the last call; false: nothing. Call it often, at least every 20 ms: it never waits. The keys
 * are looked at only here and in the two functions that wait. */
bool h92_key_event(h92_event *event);
/* The key that is held, as of the last h92_key_event, and for how long. */
int h92_key_held(void);
uint32_t h92_key_held_ms(void);
/* Waits until a key is pressed; until none is held. */
int h92_key_wait(void);
void h92_key_wait_released(void);

/* ---- Sound: up to 12 voices at a time, mixed in an interrupt every 10 ms. What is started is heard within 30 ms.
 *
 * Samples are signed, 16 bits, one channel. A volume is 256 as recorded, up to 1024. Each start gives the voice's
 * number, or 0 if none was free; after the end of the sound the number is good for nothing and does no harm. */

/* 0, silent, to 10; 5 at first. */
void h92_sound_volume(int step);
/* Samples a second of the output, 8000 to 48000; 16000 at first. 0 changes nothing. Gives the rate there is then. */
uint32_t h92_sound_output_rate(uint32_t rate);
/* A sine; does not wait for its end. */
uint32_t h92_sound_tone(uint32_t hz, uint32_t ms);
/* The samples are not copied: they must stay until the sound is over. */
uint32_t h92_sound_play(const int16_t *samples, size_t count, uint32_t rate, int volume, bool looping);
/* Sound made on the way. `fill` is called IN AN INTERRUPT, every 10 ms, with a block of zeros to fill at the output's
 * rate; false: that was the last one. It must be quick, and may call nothing of this header. The program must be ready
 * for it to come between any two of its instructions. */
uint32_t h92_sound_stream(bool (*fill)(int16_t *samples, size_t count, void *data), void *data);
/* Ends within 8 ms: at once would click. Samples may be freed once h92_sound_is_playing says false. */
void h92_sound_stop(uint32_t voice);
void h92_sound_stop_all(void);
/* A rate of 0 leaves it as it is. */
void h92_sound_set(uint32_t voice, uint32_t rate, int volume);
bool h92_sound_is_playing(uint32_t voice);
/* The part of the processor's time that mixing takes, in thousandths, over the last second. */
uint32_t h92_sound_load(void);

/* ---- Time */

/* Since the start. h92_millis starts again from 0 after 49 days. */
uint64_t h92_micros(void);
uint32_t h92_millis(void);
void h92_sleep_ms(uint32_t ms);
void h92_sleep_us(uint32_t us);

/* ---- Battery */

/* As measured when no key was held: 495 and more is full, below 415 the stock firmware switches off. */
int h92_battery_raw(void);
/* In the stock firmware's steps, 0 to 5; -1 when it is empty: switch off. */
int h92_battery_level(void);
/* Whether a charger or a computer is on USB. */
bool h92_external_power(void);

/* ---- The rest */

/* A text to the serial port; printf (stdio.h) goes there too. In the emulator it is the standard output. */
void h92_print(const char *text);
/* A random number of 32 bits from the hardware. */
uint32_t h92_random(void);
/* Bytes of the heap that are free: malloc (stdlib.h) has all the memory that the program leaves, of 8 MiB. */
size_t h92_heap_free(void);

/* The camera starts again with the program in its flash. */
_Noreturn void h92_restart(void);
/* With a charger or a computer on USB the camera restarts instead. */
_Noreturn void h92_power_off(void);
/* Stops with a message on the screen. */
_Noreturn void h92_panic(const char *message);

#endif
