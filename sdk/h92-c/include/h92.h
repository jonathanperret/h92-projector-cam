/* The H92 projector camera for programs in C. The library behind this header is the H92 SDK (../README.md).
 *
 * The program is `int main(void)`. It has the whole camera: the stock firmware does not run beside it. When it returns,
 * whoever started it comes back: the launcher, or else the camera restarts with the program in its flash. So it does at
 * any time when the power key is held for 3 seconds.
 *
 * There are no threads. Call these functions from the program only, never from an interrupt (the `fill` of a sound,
 * the `call` of a timer).
 * What is wrong and can be noticed (a bad address, a block freed twice, a failed assert) stops the program with a
 * message on the screen; a key then ends it. */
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
/* Whether both would wait now, for the end of the last picture. */
bool h92_screen_is_busy(void);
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
/* A square of 240 x 240 in rows, into the middle of the picture. The chip does it in 1.9 ms, while the program goes on:
 * h92_is_drawing says when it is done. Until then do not change the rows, which start at a multiple of 64 bytes, nor
 * draw, show or swap. False: the rows start elsewhere, or the converter did not answer. */
bool h92_start_square(const uint16_t *rows);
bool h92_is_drawing(void);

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
/* Power and the projector's key, pressed together (at most 0.1 s apart), switch the projector in every app. The app does
 * not get that press: if it has got the projector's key already, that key is let go, and nothing more comes of the two
 * until both are up. A press of Power alone comes 0.1 s late for this, or when it is let go. False: not so, for an app
 * that needs the two keys together. */
void h92_projector_keys(bool on);
/* The blue LED below the power button. */
void h92_led(bool on);

/* ---- Keys. Any two are seen at once, and the power key with them. But for one pair: the shutter with RIGHT counts as the
 * shutter alone. The third of three keys is not seen until another goes up. */

enum {
    H92_KEY_NONE = 0,
    H92_KEY_PROJECTOR = 1, /* left, top: a projection screen. Up, in games */
    H92_KEY_LEFT = 2,      /* left, middle: a triangle. Down, in games */
    H92_KEY_POWER = 3,     /* left, bottom. Held for 3 seconds, it always restarts the camera */
    H92_KEY_SHUTTER = 4,   /* right, top: a camera. Left, in games */
    H92_KEY_RIGHT = 5,     /* right, middle: a triangle. Right, in games */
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
/* The key that is held, the last to go down if there are several, as of the last h92_key_event, and for how long. */
int h92_key_held(void);
uint32_t h92_key_held_ms(void);
/* All that are held, a bit for each: h92_keys_held() & 1 << H92_KEY_LEFT. */
uint32_t h92_keys_held(void);
/* Waits until a key is pressed; until none is held. */
int h92_key_wait(void);
void h92_key_wait_released(void);

/* ---- Sound: up to 12 voices at a time, mixed in an interrupt every 10 ms. What is started is heard within 30 ms.
 *
 * Samples are signed, 16 bits, one channel. A volume is 256 as recorded, up to 1024. Each start gives the voice's
 * number, or 0 if none was free; after the end of the sound the number is good for nothing and does no harm. */

/* 0, silent, to 10. At first the volume chosen in our firmware's settings, or 5 if that firmware is not in the flash. */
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
/* Around a change of several variables that an interrupt reads too, in `fill` or the `call` of a timer: none comes
 * in between. For some microseconds only.
 *     bool on = h92_interrupts_off();  ...  h92_interrupts_restore(on); */
bool h92_interrupts_off(void);
void h92_interrupts_restore(bool on);
/* Ends within 8 ms: at once would click. Samples may be freed once h92_sound_is_playing says false. */
void h92_sound_stop(uint32_t voice);
void h92_sound_stop_all(void);
/* A rate of 0 leaves it as it is. */
void h92_sound_set(uint32_t voice, uint32_t rate, int volume);
bool h92_sound_is_playing(uint32_t voice);
/* The part of the processor's time that mixing takes, in thousandths, over the last second. */
uint32_t h92_sound_load(void);

/* ---- Microphone: signed samples of 16 bits, 8000 to 48000 a second. At 16000 the rate can be off by 0.3 percent, at
 * higher ones by more. */

/* Records `count` samples and waits for the end. False: the microphone did not answer. */
bool h92_mic_record(int16_t *samples, size_t count, uint32_t rate);
/* Records from now on, beside the program, until h92_mic_stop. */
bool h92_mic_start(uint32_t rate);
/* Takes the samples that have come, up to `count`, and says how many. Never waits. New ones come every 10 ms, and up to
 * 4096 are kept: what comes when there is no room is lost, and counted in h92_mic_lost. */
size_t h92_mic_read(int16_t *samples, size_t count);
uint32_t h92_mic_lost(void);
void h92_mic_stop(void);
/* 0 to 31, 15 at first; for the next recording. */
void h92_mic_gain(int gain);

/* ---- Memory card: FAT16, FAT32 and exFAT, with folders and long names in UTF-8.
 *
 * Paths start at the root folder, "GAMES/level 1.bin"; small and capital letters are the same. The card is found by
 * itself, also after a change. Never write to "xno_upgrade.bin" in the root folder: the stock firmware takes it for an
 * update. */

/* The functions that give an int give 0, or one of these. */
enum h92_card_problem {
    H92_NO_CARD = -1, /* none in the slot, or taken out; open files are lost */
    H92_CARD_FAILS = -2,
    H92_NO_FILE_SYSTEM = -3,
    H92_CARD_DAMAGED = -4,
    H92_NOT_FOUND = -5,
    H92_EXISTS = -6,
    H92_BAD_NAME = -7,
    H92_DENIED = -8, /* a folder for a file, a folder not empty, a file that is read only */
    H92_CARD_FULL = -9,
    H92_IN_USE = -10, /* a file is open for reading any number of times, or once for writing */
    H92_TOO_MANY_OPEN = -11, /* 8 */
    H92_NO_MEMORY = -12,
};
/* A few words for the user. */
const char *h92_card_text(int problem);
/* Whether there is a card that can be used. The other functions do the same by themselves. */
int h92_card_mount(void);
/* Whether the card is still the one last used. Fast enough for every picture. */
bool h92_card_is_present(void);

/* A whole file into a block for free(). A 0, not counted in the size, follows the contents. */
int h92_card_load(const char *path, void **data, size_t *size);
/* These are on the card when they return. h92_card_save makes the file or replaces what is in it. */
int h92_card_save(const char *path, const void *data, size_t size);
int h92_card_append(const char *path, const void *data, size_t size);
int h92_card_delete(const char *path); /* a file or an empty folder */
int h92_card_rename(const char *from, const char *to);
int h92_card_create_folder(const char *path);

typedef struct {
    uint64_t size;
    bool is_folder, is_hidden;
    char name[766];
} h92_card_entry;
/* Calls `each` for what a folder holds, "" being the root folder, until it gives false. */
int h92_card_list(const char *folder, bool (*each)(const h92_card_entry *entry, void *data), void *data);
/* What is under this path. `entry` can be NULL, to know only whether there is something. */
int h92_card_look(const char *path, h92_card_entry *entry);

/* A file piece by piece. Pieces of 32 KiB and more, from positions that 512 divides, are the fastest. */
typedef struct h92_file h92_file;
enum h92_file_mode {
    H92_READ = 0,
    H92_EDIT = 1,    /* to read and write a file that exists */
    H92_REPLACE = 2, /* makes it, or empties it */
    H92_APPEND = 3,
};
int h92_file_open(h92_file **file, const char *path, int mode);
/* The number of bytes, less than `size` only at the end of the file; below 0 a problem. */
ptrdiff_t h92_file_read(h92_file *file, void *to, size_t size);
/* What is written is on the card after h92_file_flush or h92_file_close. */
int h92_file_write(h92_file *file, const void *from, size_t size);
int h92_file_seek(h92_file *file, uint64_t to);
uint64_t h92_file_position(const h92_file *file);
uint64_t h92_file_size(const h92_file *file);
int h92_file_flush(h92_file *file);
/* The file is closed even if this gives a problem. */
int h92_file_close(h92_file *file);

/* ---- Flash, only to read */

/* The whole flash, 8 MiB, as memory. */
const uint8_t *h92_flash(size_t *size);
/* 16 bytes that no other camera has. */
bool h92_unique_number(uint8_t to[16]);

/* ---- Time */

/* Since the start. h92_millis starts again from 0 after 49 days. */
uint64_t h92_micros(void);
uint32_t h92_millis(void);
void h92_sleep_ms(uint32_t ms);
void h92_sleep_us(uint32_t us);
/* The processor at 157.5 MHz instead of 144, and the memory as much faster, or back; gives what it was. The datasheet
 * allows 144 MHz at most: on one camera 157.5 MHz worked for minutes, and 171 MHz not at all. Go back to 144 MHz before
 * the card is used. The time, the sound and the pictures keep their pace; timers and the microphone are to be started
 * again. */
bool h92_cpu_fast(bool on);

/* ---- Timers: a function called at a steady pace, beside the program
 *
 * There are three, numbers 0 to 2. `call` is called IN AN INTERRUPT, for the first time after one period, and with
 * `data`. It must be quick, and may call nothing of this header; one that takes longer than a period misses calls. */

/* A period of 1 to 16000000 microseconds. Stops what the timer did before. False: there is no such timer or period. */
bool h92_timer_every(int timer, uint32_t us, void (*call)(void *data), void *data);
/* The same, `hz` times a second. */
bool h92_timer_at_hz(int timer, uint32_t hz, void (*call)(void *data), void *data);
void h92_timer_stop(int timer);

/* ---- Date and time, kept while the camera is off. The stock firmware uses the same clock. */

/* The functions that give an int give 0, or one of these. */
enum h92_clock_problem {
    H92_CLOCK_FAILS = -20,
    H92_NO_YEAR = -21,    /* the stock firmware's settings, with the year in them, are not in the flash */
    H92_WRONG_DATE = -22, /* there is no such date, or the clock cannot hold it: it has 11 years */
};
typedef struct {
    int year, month, day; /* from 1 */
    int hour, minute, second;
    int weekday; /* 0 Monday to 6 Sunday; not looked at when a date is given to a function */
} h92_date;

int h92_clock_now(h92_date *date);
/* For the stock firmware too. */
int h92_clock_set(const h92_date *date);
/* One at a time. It does not switch the camera on: h92_clock_rang says whether it has come since the last call. */
int h92_clock_set_alarm(const h92_date *date);
int h92_clock_clear_alarm(void);
bool h92_clock_rang(void);
/* To calculate with dates: seconds since 1970 began, in the same time zone; -1 for a date that does not exist. */
int64_t h92_date_seconds(const h92_date *date);
h92_date h92_date_from_seconds(int64_t seconds);

/* ---- USB: the camera as a serial port of the computer, without a driver
 *
 * Without any of these functions, every app has a link to the computer from its start:
 * tools/usb_link.py shows what it prints and ends it, tools/remote.py reads its screen and presses
 * its keys. The first call of any of them ends the link and starts the serial port: the computer
 * sees one device go and another come.
 *
 * Nothing here waits for the computer. When the port is opened at 1200 bauds and closed, a loader starts, ready for the
 * next app: tools/run_app.py. */

/* The first call of any of these functions takes a quarter of a second. `print_too`: printf and h92_print go to the
 * computer too; when nobody listens, the last 4 KiB wait. */
void h92_usb_start(bool print_too);
/* Whether a program on the computer has the port open. */
bool h92_usb_is_open(void);
/* Takes what has come, up to `size` bytes, and says how many; the rest waits. */
size_t h92_usb_read(void *to, size_t size);
/* Sends, or keeps for later, as much as there is room for, up to 4 KiB, and says how much. */
size_t h92_usb_write(const void *from, size_t size);
/* The bytes that h92_usb_write would take now. */
size_t h92_usb_room(void);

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
/* For a program that needs more: the heap also gets the place where the menu that started the program waits for its end.
 * Gives how many bytes that is. 0, and no change, unless that menu is the firmware in the flash. The program then ends as
 * always, and the menu comes back where it was, read from the flash: some 0.3 s later. The call takes as long. */
size_t h92_heap_take_homes(void);

/* What the launcher shows for the app; without it, the file's name. At the top of one source file:
 *     H92_ABOUT("Snake");
 *     H92_ABOUT_ICON("Snake", 32, "snake.565");
 * The title has 40 bytes at most. The icon has 32 x 32 pixels; `h92 icon` (sdk/icon.py) makes its file
 * from a picture. The file is looked for in the folders of clang's option -I. */
#define H92_ABOUT(title) H92_ABOUT_(title, "0", "")
#define H92_ABOUT_ICON(title, side, file) H92_ABOUT_(title, #side, ".incbin " #file)
#define H92_ABOUT_(title, side, icon)                                                      \
    static_assert(sizeof(title) <= 41, "a title has 40 bytes at most");                    \
    __asm__(".pushsection .h92.about,\"a\"\n.byte 2f - 1f, " side "\n1: .ascii " #title    \
            "\n2: " icon "\n.popsection")

/* Ends the program, as the return from main does. */
_Noreturn void h92_leave(void);
/* The same if the launcher started the program, or without a cable on USB. Otherwise the computer finds what takes the
 * next app: the stock firmware's disk, or the H92 SDK's loader if the flash holds something else. */
_Noreturn void h92_leave_to_disk(void);
/* The camera starts again with the program in its flash. */
_Noreturn void h92_restart(void);
/* With a charger or a computer on USB the camera restarts instead. */
_Noreturn void h92_power_off(void);
/* Stops with a message on the screen. */
_Noreturn void h92_panic(const char *message);

#endif
