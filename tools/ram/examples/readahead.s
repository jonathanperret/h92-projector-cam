@ Does the CPU get the first word of a line before the line fill ends, and does the flash controller
@ read further than it was asked? Times two reads of the flash with a wait between them, and 32
@ reads in a row in several orders. Only reads the flash, through its windows. The argument selects
@ the reads: bits 23:16 the kind, 0 to 5, and bits 15:0 a number.
@
@ - Kinds 0 to 4: a read, n + 1 iterations of an empty loop, 4 cycles each, a second read; n, up to
@   1000, is in bits 15:0. The kind says which word the second one reads:
@   through the cache at 0x30000000, the first word being in a line that the cache does not have: 0
@   the same word, 1 the last word of its line, 2 the first word of the next line;
@   past the cache at 0xB0000000: 3 the next word, 4 a word 0x10000 further.
@   Six numbers: cycles of the first read; from its end to the start of the second; of the second;
@   and the same three for another address. If more cycles pass between the two than the loop takes,
@   something else waited.
@ - Kind 5, 0x50000 + order: 32 reads past the cache, of 0 the same word, 1 consecutive words
@   upwards, 2 downwards, 3 words 16 bytes apart, 4 words 0x1C710 bytes apart. Four numbers: cycles
@   of the 32, with their loop; the same from another address; the loop with a read that hits each
@   time; CTRL of the flash controller. One read takes (first - third) / 32 + 3 cycles, 3 being
@   those of a hit.
@
@ These numbers come after the status: 1 done, 0 timer F is in use, 0x10 unknown argument, 0x11 the
@ cache is not as the stock firmware sets it (R_CACHE_CTRL = 3, R_CACHE_CFG = 0), 0x12 the flash is
@ in use.
@ The camera: the first word comes before the line fill ends, and the flash controller reads on by
@ itself; the numbers are in docs/hardware/soc/clocks-power.md.
@ Cycles are a multiple of 2, and those of one read include some 9 of the measurement. Before each
@ first read the flash is left alone for 5120 cycles. Interrupts are off for less than 0.5 ms.
@ The code must stay under 0x800 bytes: the lines under test are in the sets from 0x800 on. The test
@ in emulator/tests/examples.rs checks it.
        .include "example.inc"
        .include "window.inc"
        .equ    ORDERS, 5                       @ the kind that is not a pair
example:
        push    {lr}
        lsr     r9, r6, #16
        bic     r6, r6, r9, lsl #16
        cmp     r9, #ORDERS
        movlo   r0, #1000
        moveq   r0, #4
        movhi   r0, #0
        cmpls   r6, r0
        movhi   r0, #0x10
        bhi     no
        window_open
        adr     lr, 2f
        cmp     r9, #ORDERS
        beq     orders
        b       pairs
2:      window_close

pairs:  push    {lr}
        add     r0, r6, r9                      @ a page of the flash for each n, not the one of the call before
        ldr     r8, =0x30010800
        add     r8, r8, r0, lsl #12
        cmp     r9, #3
        orrhs   r8, r8, #0x80000000             @ past the cache
        adr     r0, second
        ldr     r0, [r0, r9, lsl #2]
        push    {r0, r8}
        mov     r7, r5                          @ twice with a line of the memory, to have the code in the cache
        mov     r9, r5
        mov     r12, #1
        bl      pair
        mov     r12, #1
        bl      pair
        pop     {r7, r8}                        @ r7 from the first to the second, r8 the first
        add     r9, r8, r7
        mov     r7, r8
        mov     r12, r6
        bl      pair
        stmib   r5, {r0, r1, r2}
        ldr     r0, =0x200040                   @ another line, in another set
        add     r7, r7, r0
        add     r9, r9, r0
        mov     r12, r6
        bl      pair
        add     r3, r5, #16
        stm     r3, {r0, r1, r2}
        pop     {lr}
        bx      lr
second: .word   0, 12, 16, 4, 0x10000
        .balign 16
pair:   timed_pair

orders: push    {lr}
        str     r8, [r5, #16]                   @ CTRL
        mov     r9, #0
        mov     r7, r5                          @ twice with a word of the memory: the code is then in the cache, and this the loop's own time
        bl      row
        mov     r7, r5
        bl      row
        str     r0, [r5, #12]
        adr     r0, steps
        ldr     r9, [r0, r6, lsl #2]
        ldr     r7, =0xb0010000
        bl      row
        str     r0, [r5, #4]
        ldr     r7, =0xb0040000
        bl      row
        str     r0, [r5, #8]
        pop     {lr}
        bx      lr
steps:  .word   0, 4, -4, 16, 0x1c710
        .balign 16
row:    timed_row
        .ltorg
