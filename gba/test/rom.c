/* A cartridge for the tests of this port, made only of this file. It tries what games rely on, writes what it found to
 * its battery-backed RAM as text, and then shows a picture that the keys change:
 *
 *   - red at the left edge if something failed, else green; blue at the right edge; black between them
 *   - a white square of 16 x 16 that the four directions move, from (112, 72)
 *   - the bottom 16 lines: a colour for the button that is held
 *   - a tone of 512 Hz while A is held, from the console's own generator; one of 1024 Hz by DMA while B is held
 *
 * Its header has no logo: the port does not ask for one. */
typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef volatile u16 v16;
typedef volatile u32 v32;

#define IO16(a) (*(v16 *)(0x04000000 + (a)))
#define IO32(a) (*(v32 *)(0x04000000 + (a)))
#define PALETTE ((v16 *)0x05000000)
#define VRAM ((v16 *)0x06000000)
#define OAM ((v16 *)0x07000000)
#define EWRAM ((v32 *)0x02000000)
#define IWRAM ((v32 *)0x03000000)
#define SRAM ((volatile u8 *)0x0E000000)

/* The kinds of save that a cartridge has are found by such a text */
__attribute__((used, section(".rodata.kind"), aligned(4))) const char kind[] = "SRAM_V113";

__asm__(".section .start,\"ax\"\n.arm\n.global _start\n_start:\n"
        "b 1f\n.space 0xAE\n.byte 0x96\n.space 0x0D\n"
        "1: mov r0, #0x12\nmsr cpsr_c, r0\nldr sp, =0x03007FA0\n"
        "mov r0, #0x1F\nmsr cpsr_c, r0\nldr sp, =0x03007F00\n"
        "ldr r0, =start\nbx r0\n.pool\n"
        /* The BIOS calls this at an interrupt, in ARM state */
        ".global handler\nhandler:\n"
        "mov r0, #0x04000000\nldr r1, [r0, #0x200]\nand r1, r1, r1, lsr #16\n"
        "add r2, r0, #0x200\nstrh r1, [r2, #2]\n"
        "ldr r2, =0x03007FF8\nldrh r3, [r2]\norr r3, r3, r1\nstrh r3, [r2]\n"
        "ldr r2, =0x03000100\ntst r1, #1\nldrne r3, [r2]\naddne r3, r3, #1\nstrne r3, [r2]\n"
        "tst r1, #8\nldrne r3, [r2, #4]\naddne r3, r3, #1\nstrne r3, [r2, #4]\nbx lr\n.pool\n"
        /* A routine that the test copies to the RAM: r0 = r0 * 3 + 1 */
        ".global tripled\ntripled:\nadd r0, r0, r0, lsl #1\nadd r0, r0, #1\nbx lr\n"
        /* Loads and stores of several registers, flags and a long multiplication: 0 if all is right */
        ".global several\nseveral:\nstmdb sp!, {r4-r9, lr}\n"
        "ldr r9, =0x02000400\nmov r1, #1\nmov r2, #2\nmov r3, #3\nmov r4, #4\n"
        "mov r0, r9\nstmia r0!, {r1-r4}\nsub r5, r0, r9\ncmp r5, #16\nmovne r0, #1\nbne 9f\n"
        "ldmdb r0!, {r5-r8}\ncmp r5, #1\ncmpeq r6, #2\ncmpeq r7, #3\ncmpeq r8, #4\ncmpeq r0, r9\nmovne r0, #2\nbne 9f\n"
        "mvn r1, #0\nmvn r2, #0\numull r3, r4, r1, r2\ncmp r3, #1\ncmneq r4, #2\nmovne r0, #3\nbne 9f\n"
        "smull r3, r4, r1, r2\ncmp r3, #1\ncmpeq r4, #0\nmovne r0, #4\nbne 9f\n"
        "adds r1, r1, #1\nadc r2, r1, #0\ncmp r2, #1\nmovne r0, #5\nbne 9f\n"
        "movs r1, #1, 2\nmovs r1, r1, rrx\nmov r0, #0\n"
        "9: ldmia sp!, {r4-r9, lr}\nbx lr\n.pool\n.text\n");
extern void handler(void);
extern const u32 tripled[3];
u32 several(void);

/* Calls of the BIOS */
static u32 divide(u32 a, u32 b, u32 *rest) {
    register u32 r0 __asm__("r0") = a, r1 __asm__("r1") = b;
    __asm__ volatile("swi 6" : "+r"(r0), "+r"(r1) : : "r2", "r3", "memory");
    *rest = r1;
    return r0;
}
static u32 root(u32 a) {
    register u32 r0 __asm__("r0") = a;
    __asm__ volatile("swi 8" : "+r"(r0) : : "r1", "r2", "r3", "memory");
    return r0;
}
static void copy_set(const void *from, volatile void *to, u32 how) {
    register const void *r0 __asm__("r0") = from;
    register volatile void *r1 __asm__("r1") = to;
    register u32 r2 __asm__("r2") = how;
    __asm__ volatile("swi 0xB" : "+r"(r0), "+r"(r1), "+r"(r2) : : "r3", "memory");
}
static void unpack(const void *from, volatile void *to) {
    register const void *r0 __asm__("r0") = from;
    register volatile void *r1 __asm__("r1") = to;
    __asm__ volatile("swi 0x11" : "+r"(r0), "+r"(r1) : : "r2", "r3", "memory");
}
static void wait_picture(void) {
    __asm__ volatile("swi 5" : : : "r0", "r1", "r2", "r3", "memory");
}

static u32 place;
static u32 failed;
static void put(char c) { SRAM[place++] = (u8)c; }
static void say(const char *what, int right) {
    while (*what) put(*what++);
    put(' ');
    put(right ? 'o' : 'N');
    put(right ? 'k' : 'O');
    put('\n');
    if (!right) failed++;
}

static void try_all(void) {
    u32 rest;
    say("divide", divide(1000003, 1000, &rest) == 1000 && rest == 3);
    say("root", root(1000000) == 1000);
    EWRAM[0] = 0x11223344;
    EWRAM[1] = 0x55667788;
    copy_set((void *)EWRAM, EWRAM + 8, 2 | 1 << 26);
    say("copy", EWRAM[8] == 0x11223344 && EWRAM[9] == 0x55667788);
    /* LZ77: "ABAB..." 16 bytes: two plain ones, then 14 from 2 back */
    static const u8 packed[] __attribute__((aligned(4))) = { 0x10, 16, 0, 0, 0x20, 'A', 'B', 0xB0, 1, 0, 0, 0 };
    unpack(packed, EWRAM + 16);
    say("unpack", EWRAM[16] == 0x42414241 && EWRAM[19] == 0x42414241);
    /* A load from between two words turns the word round; 32 bits in the mirror of a memory */
    u32 turned;
    __asm__ volatile("ldr %0, [%1, #0]" : "=l"(turned) : "l"((u32)EWRAM + 1) : "memory");
    say("unaligned", turned == 0x44112233);
    say("mirror", *(v32 *)0x02040000 == 0x11223344 && *(v16 *)0x02FC0002 == 0x1122);
    *(volatile u8 *)0x05000021 = 0x7C;
    say("byte to palette", PALETTE[16] == 0x7C7C);
    /* Code in RAM, changed after it has run */
    u32 (*const run)(u32) = (u32(*)(u32))(IWRAM + 0x200);
    for (int i = 0; i < 3; i++) IWRAM[0x200 + i] = tripled[i];
    int right = run(5) == 16;
    IWRAM[0x201] = 0xE2800002; /* add r0, r0, #2 */
    right = right && run(5) == 17;
    say("changed code", right);
    say("several", !several());
    /* DMA, at once and with the same source */
    EWRAM[32] = 0xCAFE0042;
    IO32(0xD4) = (u32)&EWRAM[32];
    IO32(0xD8) = (u32)&EWRAM[40];
    IO32(0xDC) = 0x85000010;
    say("dma", EWRAM[40] == 0xCAFE0042 && EWRAM[55] == 0xCAFE0042 && EWRAM[56] != 0xCAFE0042);
    /* Interrupts: pictures and a timer of 1024 cycles */
    *(v32 *)0x03007FFC = (u32)handler;
    IWRAM[0x40] = IWRAM[0x41] = 0;
    IO16(4) = 8;
    IO16(0x200) = 1 | 8;
    IO16(0x208) = 1;
    IO32(0x100) = (0x10000 - 1024) | 0xC0u << 16;
    wait_picture();
    const u32 before = IWRAM[0x41];
    for (int i = 0; i < 4; i++) wait_picture();
    const u32 ticks = IWRAM[0x41] - before;
    IO32(0x100) = 0;
    IO16(0x200) = 1;
    say("pictures", IWRAM[0x40] == 5);
    /* 4 x 280896 / 1024 = 1097 */
    say("timer", ticks > 1080 && ticks < 1115);
    say(failed ? "all" : "all is well", !failed);
}

__attribute__((aligned(4))) static const u32 wave[8] = {
    0x40404040, 0x40404040, 0xC0C0C0C0, 0xC0C0C0C0, 0x40404040, 0x40404040, 0xC0C0C0C0, 0xC0C0C0C0,
};

__attribute__((used)) void start(void) {
    /* How often the cartridge was started, kept from one time to the next, comes after the text */
    volatile u8 *const starts = SRAM + 0x1000;
    const u8 n = *starts == 0xFF ? 1 : *starts + 1;
    IO16(0) = 0x80;
    /* Nobody has cleared the RAM */
    place = failed = 0;
    try_all();
    *starts = n;

    /* Background 0: tiles 0 (nothing), 1 to 3 (one colour each). Two columns at the left, two at the right */
    PALETTE[0] = 0;
    PALETTE[1] = failed ? 0x001F : 0x03E0;
    PALETTE[2] = 0x7C00;
    for (int t = 0; t < 4; t++)
        for (int i = 0; i < 16; i++) VRAM[t * 16 + i] = (u16)(t * 0x1111);
    for (int y = 0; y < 20; y++)
        for (int x = 0; x < 30; x++) VRAM[0x2000 + y * 32 + x] = (u16)(y >= 18 ? 3 : x < 2 ? 1 : x >= 28 ? 2 : 0);
    IO16(8) = 8 << 8 | 1;
    /* One sprite */
    for (int i = 0; i < 64; i++) VRAM[0x8000 + i] = 0x1111;
    PALETTE[0x101] = 0x7FFF;
    for (int i = 0; i < 128; i++) OAM[i * 4] = 0x200;
    IO16(0) = 0x1140;

    /* Sound: channel 2; and channel A of direct sound, by DMA 1 with timer 0 */
    IO16(0x84) = 0x80;
    IO16(0x80) = 0x2277;
    IO16(0x82) = 0x0B0E;
    int x = 112, y = 72;
    u32 before = 0;
    for (;;) {
        wait_picture();
        const u32 keys = ~IO16(0x130) & 0x3FF;
        if (keys & 0x10 && x < 224) x++;
        if (keys & 0x20 && x) x--;
        if (keys & 0x40 && y) y--;
        if (keys & 0x80 && y < 144) y++;
        OAM[0] = (u16)y;
        OAM[1] = (u16)(x | 0x4000);
        OAM[2] = 0;
        /* A, B, Select, Start, R, L */
        static const u16 colours[10] = { 0x7FFF, 0x03FF, 0x7FE0, 0x7C1F, 0, 0, 0, 0, 0x01FF, 0x7E10 };
        u16 colour = 0;
        for (int i = 0; i < 10; i++)
            if (keys & 1u << i) colour |= colours[i];
        PALETTE[3] = colour;
        if ((keys ^ before) & 1) {
            IO16(0x68) = keys & 1 ? 0xF080 : 0;
            IO16(0x6C) = keys & 1 ? 0x8000 | (2048 - 256) : 0x8000;
        }
        if ((keys ^ before) & 2) {
            IO32(0xC4) = 0;
            IO32(0x100) = 0;
            if (keys & 2) {
                /* 16 samples a turn at 16384 a second */
                IO32(0xBC) = (u32)wave;
                IO32(0xC0) = 0x040000A0;
                IO32(0xC4) = 0xB6400000;
                IO32(0x100) = (0x10000 - 1024) | 0x80u << 16;
            }
        }
        before = keys;
    }
}
