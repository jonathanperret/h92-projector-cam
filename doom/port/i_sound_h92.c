/* The engine's sound hooks: eight channels of effects and the music, mixed in one stream of the H92 SDK (h92_sound_stream).
 *
 * The samples are not copied: the effects and the scores are read where wad.c has put them. The effects have the rate of
 * doom1.wad, mostly 11025 a second, and wad_convert.c has made them signed. */
#include <h92.h>
#include <stdio.h>
#include <string.h>

#include "doomtype.h"
#include "i_sound.h"
#include "sounds.h"
#include "w_wad.h"

#include "music_fm.h"
#include "plat.h"

enum { RATE = 16000, BLOCK = 480, NO_LUMP = -1, NOT_ASKED = -2 };
const int snd_samplerate = RATE;

/* Changed by the program with interrupts off, by the interrupt when it mixes. */
static struct channel {
    const int8_t *data; /* NULL: silent */
    uint32_t end;       /* samples */
    uint32_t at, step;  /* 16.16 */
    int volume;         /* 0 to 127 */
} channels[MAX_CHANNELS];

static void mix(struct channel *c, int32_t *sum, unsigned n) {
    const int8_t *const data = c->data;
    const uint32_t step = c->step, end = c->end << 16;
    const int volume = c->volume * 2;
    uint32_t at = c->at;
    for (; n && at < end; n--, at += step) *sum++ += data[at >> 16] * volume;
    c->at = at;
    if (at >= end) c->data = NULL;
}

/* In an interrupt, every 10 ms. */
static bool fill(int16_t *samples, size_t count, void *data) {
    static int32_t sum[BLOCK];
    (void)data;
    if (count > BLOCK) return true;
    bool any = mus_playing();
    for (unsigned i = 0; i < MAX_CHANNELS; i++) any |= channels[i].data != NULL;
    if (!any) return true; /* the block is silent already */
    memset(sum, 0, count * sizeof *sum);
    mus_render(sum, (unsigned)count);
    for (unsigned i = 0; i < MAX_CHANNELS; i++)
        if (channels[i].data) mix(&channels[i], sum, (unsigned)count);
    for (size_t i = 0; i < count; i++) {
        const int32_t s = sum[i];
        samples[i] = (int16_t)(s > 32767 ? 32767 : s < -32768 ? -32768 : s);
    }
    return true;
}

/* Runs a statement with no interrupt in between. */
#define ALONE(...)                               \
    do {                                         \
        const bool on_ = h92_interrupts_off();   \
        __VA_ARGS__;                             \
        h92_interrupts_restore(on_);             \
    } while (0)

static int lumps[NUMSFX];

/* The lump of an effect: 8 bytes of header, with the rate at 2 and the number of samples at 4, then the samples. */
static int lump_of(int id) {
    if (lumps[id] == NOT_ASKED) {
        char name[9] = "DS";
        if (S_sfx[id].name) snprintf(name + 2, 7, "%s", S_sfx[id].name);
        for (char *c = name; *c; c++)
            if (*c >= 'a' && *c <= 'z') *c = (char)(*c - 'a' + 'A');
        lumps[id] = name[2] ? W_CheckNumForName(name) : NO_LUMP;
    }
    return lumps[id];
}

void plat_sound_stop(void) {
    ALONE(memset(channels, 0, sizeof channels));
}

int I_StartSound(int id, int channel, int volume, int separation) {
    (void)separation; /* one loudspeaker */
    if (channel < 0 || channel >= MAX_CHANNELS || id <= 0 || id >= NUMSFX) return -1;
    const int lump = lump_of(id);
    if (lump < 0 || W_LumpLength(lump) <= 8) return -1;
    const uint8_t *const p = W_CacheLumpNum(lump);
    const uint32_t rate = p[2] | (uint32_t)p[3] << 8;
    uint32_t count = p[4] | (uint32_t)p[5] << 8 | (uint32_t)p[6] << 16 | (uint32_t)p[7] << 24;
    if (count > (uint32_t)W_LumpLength(lump) - 8) count = (uint32_t)W_LumpLength(lump) - 8;
    if (!rate || !count || count > 0xFF00) return -1;
    const struct channel c = {(const int8_t *)p + 8, count, 0, (rate << 16) / RATE, volume};
    ALONE(channels[channel] = c);
    return channel;
}

int I_SoundIsPlaying(int channel) {
    return channel >= 0 && channel < MAX_CHANNELS && channels[channel].data;
}

void I_InitSound(void) {
    for (unsigned i = 0; i < NUMSFX; i++) lumps[i] = NOT_ASKED;
    /* The instruments: "#OPL_II#", then 175 of 36 bytes */
    const int lump = W_CheckNumForName("GENMIDI");
    mus_init(lump >= 0 && W_LumpLength(lump) >= 8 + 175 * 36 ? (const uint8_t *)W_CacheLumpNum(lump) + 8 : NULL);
    h92_sound_output_rate(RATE);
    h92_sound_stream(fill, NULL);
}

/* A map's score goes away with the map: P_SetupLevel stops it before. */
void I_PlaySong(int song, int looping) {
    char name[9] = "D_E1M0";
    if (song >= mus_e1m1 && song <= mus_e1m9) name[5] = (char)('1' + song - mus_e1m1);
    else if (song == mus_inter) strcpy(name, "D_INTER");
    else if (song == mus_victor) strcpy(name, "D_VICTOR");
    else if (song == mus_intro || song == mus_introa) strcpy(name, "D_INTROA");
    else name[0] = 0;
    const int lump = name[0] ? W_CheckNumForName(name) : -1;
    if (lump < 0 || W_LumpLength(lump) <= 0) ALONE(mus_stop());
    else ALONE(mus_play(W_CacheLumpNum(lump), (unsigned)W_LumpLength(lump), looping));
}
void I_PauseSong(int song) { (void)song; mus_pause(1); }
void I_ResumeSong(int song) { (void)song; mus_pause(0); }
void I_StopSong(int song) { (void)song; ALONE(mus_stop()); }
void I_SetMusicVolume(int volume) { mus_volume(volume); }
