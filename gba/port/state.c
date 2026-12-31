/* Save states: the whole console at one moment, in a file beside the game's.
 *
 * The file is a head and what the engine writes (../engine/savestate.c). The head says which cartridge it is for and has a
 * checksum, so a damaged file or another game's is refused before anything has changed. The saved data of the game, in
 * NAME.sav, is not in it.
 *
 * There is no memory left for the 400 KiB, so they lie where the translated code is, which is made anew after that. */
#include <stdio.h>
#include <string.h>

#include "common.h"

#include "plat.h"

enum { CARTRIDGE_AT = 0xA0, CARTRIDGE = 32, HEAD_VERSION = 1 };

typedef struct {
    char magic[8];
    uint32_t version;               /* of this head; the engine's part has its own */
    uint32_t size, sum;             /* of what follows the head; the checksum is a CRC-32 */
    uint32_t cartridge_size;
    uint8_t cartridge[CARTRIDGE];   /* title, code, maker, version: from the cartridge's own head */
} state_head;

static const char MAGIC[8] = "H92 GBA";
static char path[256];
static uint32_t cartridge_size;
static uint8_t cartridge[CARTRIDGE];

extern u32 rom_cache_watermark;

/* What is below the mark is not made anew. */
static uint8_t *buffer(void) { return rom_translation_cache + ((rom_cache_watermark + 63) & ~63u); }
enum { MOST = sizeof(state_head) + GBA_STATE_MEM_SIZE };
_Static_assert(MOST < ROM_TRANSLATION_CACHE_SIZE / 2, "a state fits beside what the mark protects");

static uint32_t crc32(const uint8_t *p, size_t n) {
    static const uint32_t table[16] = {
        0x00000000, 0x1DB71064, 0x3B6E20C8, 0x26D930AC, 0x76DC4190, 0x6B6B51F4, 0x4DB26158, 0x5005713C,
        0xEDB88320, 0xF00F9344, 0xD6D6A3E8, 0xCB61B38C, 0x9B64C2B0, 0x86D3D2D4, 0xA00AE278, 0xBDBDF21C,
    };
    uint32_t sum = ~0u;
    while (n--) {
        sum ^= *p++;
        sum = sum >> 4 ^ table[sum & 15];
        sum = sum >> 4 ^ table[sum & 15];
    }
    return ~sum;
}

void plat_find_state(int game) {
    h92_file *f;
    strcpy(path, plat_game_path(game));
    if (!h92_file_open(&f, path, H92_READ)) {
        cartridge_size = (uint32_t)h92_file_size(f);
        if (!h92_file_seek(f, CARTRIDGE_AT)) h92_file_read(f, cartridge, sizeof cartridge);
        h92_file_close(f);
    }
    strcpy(path + strlen(path) - 3, "state");
}

static const char *say(const char *what) {
    printf("%s: %s\n", path, what);
    return what;
}

const char *plat_save_state(void) {
    uint8_t *const all = buffer();
    state_head head = { .version = HEAD_VERSION, .cartridge_size = cartridge_size };
    memcpy(head.magic, MAGIC, sizeof MAGIC);
    memcpy(head.cartridge, cartridge, sizeof cartridge);
    head.size = gba_save_state(all + sizeof head);
    head.sum = crc32(all + sizeof head, head.size);
    memcpy(all, &head, sizeof head);
    const int e = h92_card_save(path, all, sizeof head + head.size);
    flush_dynarec_caches();
    if (e) return say(h92_card_text(e));
    say("written");
    return NULL;
}

static const char *take(const uint8_t *all, size_t n) {
    state_head head;
    if (n < sizeof head) return "The state is damaged";
    memcpy(&head, all, sizeof head);
    all += sizeof head;
    if (memcmp(head.magic, MAGIC, sizeof MAGIC)) return "This is not a state";
    if (head.version != HEAD_VERSION) return "It is of another version";
    if (head.cartridge_size != cartridge_size || memcmp(head.cartridge, cartridge, sizeof cartridge))
        return "The state is of another game";
    if (head.size != n - sizeof head || head.sum != crc32(all, head.size)) return "The state is damaged";
    return gba_load_state(all, head.size) ? NULL : "It is of another version";
}

const char *plat_load_state(void) {
    h92_file *f;
    const int e = h92_file_open(&f, path, H92_READ);
    if (e) return say(e == H92_NOT_FOUND ? "No state is saved" : h92_card_text(e));
    const uint64_t size = h92_file_size(f);
    const ptrdiff_t n = h92_file_read(f, buffer(), size < MOST ? (size_t)size : MOST);
    h92_file_close(f);
    const char *const problem = n < 0 ? h92_card_text((int)n) : take(buffer(), (size_t)n);
    flush_dynarec_caches();
    if (problem) return say(problem);
    say("read");
    return NULL;
}
