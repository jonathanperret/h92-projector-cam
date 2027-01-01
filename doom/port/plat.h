/* What the files of the H92 port share. */
#ifndef PLAT_H
#define PLAT_H
#include <stdbool.h>
#include <stdint.h>

#include "doomdef.h"

/* A set of the engine's virtual keys, KEYD_A to KEYD_SELECT. */
#define KBIT(k) (1u << ((k) - KEYD_A))

/* Looks at the camera's buttons. To be called every few milliseconds: a button counts when it was seen three times. */
void plat_poll(void);
/* Milliseconds since the start. */
uint32_t plat_ms(void);

/* i_system_h92.c: a text screen, for loading and for problems, with the controls below it. */
void plat_status(const char *title, const char *line);
/* Changes of the engine's virtual keys, as events. */
void plat_post_keys(uint16_t keys);

/* input_h92.c: waits for OK to be pressed, at most `ms`. */
bool plat_wait_ok(uint32_t ms);

/* wad.c: the game data. Both wait for a card if there is none. plat_load_map: what a map of the episode, 1 to 9, needs,
 * in the place of the last one's. */
void plat_load_wad(void);
void plat_load_map(int map);

/* i_sound_h92.c: ends all sounds. Their data is about to go. */
void plat_sound_stop(void);

/* storage.c: the file doom1.wad. 0 or a problem of h92.h; H92_NOT_FOUND if there is no such file. */
int wad_open(void);
uint32_t wad_length(void);
int wad_read(uint32_t at, void *to, uint32_t length);
void wad_close(void);
/* The path of a file beside it. */
const char *wad_beside(const char *name);

/* saves.c: the saved games and the settings. */
void plat_load_saves(void);
void plat_sram_read(void *to, unsigned size, unsigned offset);
void plat_sram_write(const void *from, unsigned size, unsigned offset);
/* Whether the last plat_sram_write is on the card. */
bool plat_saved(void);

/* tour.c, in a build that plays by itself */
uint16_t tour_keys(void);
void place_player(void);
#endif
