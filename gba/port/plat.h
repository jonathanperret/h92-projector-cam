/* What the files of the camera's side share, and what the engine calls. */
#ifndef PLAT_H
#define PLAT_H
#include <h92.h>
#include <stdbool.h>
#include <stdint.h>

/* files.c. The games and what they save are in the folder ROMS/GBA. */
/* Finds the games; their number. Waits for a card. */
int plat_find_games(void);
const char *plat_game_name(int game);
/* The path of a game, and of the file with its saved data. */
const char *plat_game_path(int game);
void plat_load_save(int game);
/* To be called for each picture: writes the saved data a moment after the game has. `now`: at once. */
void plat_keep_save(bool now);

/* For a game that does not fit in the free memory: gets more, if there is any to get. Before plat_rom_buffer. */
void plat_make_room(int game);
/* The memory for the cartridge: as much as there is, but for a reserve. */
uint8_t *plat_rom_buffer(unsigned *size);

/* state.c. The whole console at one moment, in ROMS/GBA/NAME.state: one for each game. Between two pictures only.
 * NULL if it went well, or what to tell the player. */
void plat_find_state(int game);
const char *plat_save_state(void);
const char *plat_load_state(void);

/* keys.c */
/* Looks at the camera's keys: to be called every few milliseconds. The engine does it while it runs. */
void plat_poll(void);
/* A key that has gone down since the last call, or 0. */
int plat_key(void);
/* Forgets what has been pressed until now; keys that are held do nothing in the game until they are let go. */
void plat_forget_keys(void);
/* Gives the game its keys, for the next picture. False: the player has ended the game. */
bool plat_give_keys(void);

/* screen.c */
/* Draws the engine's picture, 240 x 160, larger: 320 x 212. False if the one before still waits for the panel, which
 * takes 50 a second: this one is left out. */
bool plat_draw(const uint16_t *from);
/* Sends a picture that waits, once the panel is free. plat_poll does it too. */
void plat_present(void);
/* Black, on both of the H92 SDK's pictures. */
void plat_clear(void);

/* sound_h92.c */
void plat_start_sound(void);
/* Takes what the engine has made of sound. */
void plat_take_sound(void);
/* No sound while the game stands still. */
void plat_pause_sound(bool on);
#endif
