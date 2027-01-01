/* The memory card: the games, their saved data, and the pages of games that are larger than the memory. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

#include "common.h"
#include "streams/file_stream.h"

#include "plat.h"

#define FOLDER "ROMS/GBA"
enum { MOST_GAMES = 200, LONGEST = 200 };

static char *games[MOST_GAMES];
static int count;

static bool look(const h92_card_entry *e, void *data) {
    (void)data;
    const size_t n = strlen(e->name);
    /* "._name" is what macOS leaves beside a file */
    if (e->is_folder || e->is_hidden || e->name[0] == '.' || n < 5 || n > LONGEST) return true;
    if (strcasecmp(e->name + n - 4, ".gba")) return true;
    games[count] = strdup(e->name);
    if (games[count]) count++;
    return count < MOST_GAMES;
}

static int order(const void *a, const void *b) {
    return strcasecmp(*(char *const *)a, *(char *const *)b);
}

int plat_find_games(void) {
    const char *said = NULL;
    for (;;) {
        count = 0;
        const int e = h92_card_list(FOLDER, look, NULL);
        if (count) break;
        const char *const text = e && e != H92_NOT_FOUND ? h92_card_text(e) : "No game on the card";
        if (text != said) {
            printf("%s\n", text);
            h92_clear(0);
            h92_text(10, 90, text, 0xFFFF, true);
            h92_text(10, 120, "Games are files NAME.gba in the folder " FOLDER ".", 0xC618, false);
            h92_text(10, 225, "Power: end", 0xC618, false);
            h92_show();
            said = text;
        }
        for (int i = 0; i < 50; i++) {
            if (plat_key() == H92_KEY_POWER) h92_leave_to_disk();
            h92_sleep_ms(10);
        }
    }
    qsort(games, (size_t)count, sizeof *games, order);
    return count;
}

const char *plat_game_name(int game) { return games[game]; }

const char *plat_game_path(int game) {
    static char path[sizeof FOLDER "/" + LONGEST];
    snprintf(path, sizeof path, FOLDER "/%s", games[game]);
    return path;
}

/* ---- Saved data */

static char save_path[sizeof FOLDER "/" + LONGEST];
static u32 changes;     /* the last that was written */
static u32 last_seen;
static int quiet;       /* pictures since the last change */

void plat_load_save(int game) {
    strcpy(save_path, plat_game_path(game));
    strcpy(save_path + strlen(save_path) - 3, "sav");
    memset(gamepak_backup, 0xFF, sizeof gamepak_backup);
    h92_file *f;
    int e = h92_file_open(&f, save_path, H92_READ);
    if (!e) {
        const ptrdiff_t n = h92_file_read(f, gamepak_backup, sizeof gamepak_backup);
        if (n < 0) e = (int)n;
        h92_file_close(f);
    }
    printf("%s: %s\n", save_path, e ? h92_card_text(e) : "read");
    changes = last_seen = gamepak_backup_changes;
}

static size_t save_size(void) {
    switch (backup_type) {
    case BACKUP_EEPROM: return eeprom_size == EEPROM_512_BYTE ? 512 : 8192;
    case BACKUP_FLASH: return flash_bank_cnt == FLASH_SIZE_128KB ? 128 * 1024 : 64 * 1024;
    default: return 32 * 1024;
    }
}

void plat_keep_save(bool now) {
    if (changes == gamepak_backup_changes) return;
    if (last_seen != gamepak_backup_changes) {
        last_seen = gamepak_backup_changes;
        quiet = 0;
    }
    /* A game writes byte by byte, over several pictures */
    if (++quiet < 30 && !now) return;
    const bool fast = h92_cpu_fast(false);
    const int e = h92_card_save(save_path, gamepak_backup, save_size());
    h92_cpu_fast(fast);
    printf("%s: %s\n", save_path, e ? h92_card_text(e) : "written");
    if (!e) changes = gamepak_backup_changes;
    else quiet = -300; /* Tries again later */
}

/* ---- The cartridge. The heap keeps enough for the H92 SDK's own needs and the engine's lists. */

enum { PAGE = 32 * 1024, RESERVE = 160 * 1024 };

void plat_make_room(int game) {
    h92_file *f;
    if (h92_file_open(&f, plat_game_path(game), H92_READ)) return; /* The engine will find that too */
    const uint64_t size = h92_file_size(f);
    h92_file_close(f);
    if (size + RESERVE > h92_heap_free()) printf("%u KiB more memory\n", (unsigned)h92_heap_take_homes() / 1024);
}

uint8_t *plat_rom_buffer(unsigned *size) {
    const size_t left = h92_heap_free();
    size_t n = left > RESERVE ? (left - RESERVE) / PAGE * PAGE : 0;
    if (n > 32 * 1024 * 1024) n = 32 * 1024 * 1024;
    void *p = NULL;
    /* The free memory may be in pieces */
    for (; n >= 1024 * 1024 && !(p = malloc(n)); n -= PAGE) {}
    *size = p ? (unsigned)n : 0;
    printf("%u KiB for the cartridge\n", *size / 1024);
    return p;
}

/* The engine's files are only read: the cartridge, page by page. */
RFILE *filestream_open(const char *path, unsigned mode, unsigned hints) {
    h92_file *f;
    const int e = h92_file_open(&f, path, H92_READ);
    if (e) printf("%s: %s\n", path, h92_card_text(e));
    return e ? NULL : f;
}
int64_t filestream_get_size(RFILE *f) { return (int64_t)h92_file_size(f); }
int64_t filestream_seek(RFILE *f, int64_t to, int whence) { return h92_file_seek(f, (uint64_t)to); }
int filestream_close(RFILE *f) { return h92_file_close(f); }

int64_t filestream_read(RFILE *f, void *to, int64_t length) {
    const uint64_t at = h92_file_position(f);
    const ptrdiff_t n = h92_file_read(f, to, (size_t)length);
    if (n >= 0) return n;
    /* A game cannot go on without its cartridge */
    printf("cartridge: %s, at %u\n", h92_card_text((int)n), (unsigned)at);
    h92_panic("The card has been taken out, or cannot be read.");
}
