@ How far does the flash controller read on by itself, and what does the distance between two reads
@ cost? Only reads the flash, through 0xB0000000, past the cache, and CTRL, CMD and PARA of its
@ controller, as the stock firmware does before each command (0x15588). The argument selects the
@ reads. Bits 23:22 are the kind.
@
@ For kinds 0, 1 and 2, the other bits say:
@ - 10:0, n: how long to wait after the first read, n + 1 iterations of 4 cycles; up to 1250;
@ - 18:11, d: a distance in words, signed;
@ - 21:19: where in 256 bytes the first word is: 0 at 0x0, 1 at 0x4, 2 at 0x8, 3 at 0xC, 4 at 0xFC.
@
@ - Kind 0: a first read, the wait, one read d words further; then the same for d + 1, d + 2 and d +
@   3, each with a first word of its own, 2 MiB further. Twelve numbers of 16 bits, the lower half
@   of a word first: for each of the four, cycles of the first read, from its end to the second, of
@   the second.
@ - Kinds 1 and 2: a first read, the wait, then 24 reads in a row, the first d words further, and d
@   words from each to the next. Twelve numbers of 16 bits: cycles from the end of a read to the end
@   of the next, for reads 1 to 12 (kind 1; the first from the end of the wait) or 13 to 24 (kind
@   2). For a read that takes no time, some 17 of them are the loop's (inferred).
@ - Kind 3: 32 reads in a row, bits 10:0 words apart, signed; the other bits 0. Six numbers: cycles
@   of the 32, with their loop; the same from another address; the loop with a read that hits each
@   time; CTRL, CMD, PARA. One read takes (first - third) / 32 + 3 cycles, 3 being those of a hit.
@
@ These numbers come after the status: 1 done, 0 timer F is in use, 0x10 unknown argument, 0x11 the
@ cache is not as the stock firmware sets it (R_CACHE_CTRL = 3, R_CACHE_CFG = 0), 0x12 the flash is
@ in use.
@ The camera: a word that the controller does not hold starts a transfer of 8 words, from that word
@ on; see docs/hardware/soc/spi-flash.md.
@ Cycles are a multiple of 2, and those of one read in kind 0 include some 9 of the measurement.
@ Before each first read the flash is left alone for 5120 cycles. Interrupts are off for less than
@ 0.5 ms.
        .include "example.inc"
        .include "window.inc"
        .equ    READS, 24
example:
        push    {lr}
        lsr     r9, r6, #22
        cmp     r9, #3
        beq     1f
        lsl     r0, r6, #21
        lsr     r0, r0, #21
        ldr     r1, =1250
        cmp     r0, r1
        lslls   r0, r6, #10
        lsrls   r0, r0, #29
        cmpls   r0, #4
        b       2f
1:      lsl     r0, r6, #10
        lsr     r0, r0, #21
        cmp     r0, #0
2:      movhi   r0, #0x10
        bhi     no
        window_open
        adr     lr, 2f
        cmp     r9, #3
        beq     rows
        cmp     r9, #0
        beq     pairs
        b       series
2:      window_close

where:  eor     r0, r6, r6, lsr #11             @ r7 = the first word, in a page of the flash that the call before did not read
        and     r0, r0, #0xff
        ldr     r7, =0xb0010000
        add     r7, r7, r0, lsl #12
        lsl     r1, r6, #10
        adr     r0, starts
        ldrb    r0, [r0, r1, lsr #29]
        add     r7, r7, r0
        lsl     r0, r6, #13                     @ r0 = the distance in words
        asr     r0, r0, #24
        bx      lr
starts: .byte   0, 4, 8, 0xc, 0xfc
        .balign 4

pairs:  push    {lr}
        mov     r7, r5                          @ twice with a word of the memory, to have the code in the cache
        mov     r9, r5
        mov     r12, #1
        bl      pair
        mov     r12, #1
        bl      pair
        bl      where
        add     r9, r7, r0, lsl #2
        add     r8, r5, #4
        mov     r6, r6, lsl #21
1:      lsr     r12, r6, #21
        bl      pair
        strh    r0, [r8], #2
        strh    r1, [r8], #2
        strh    r2, [r8], #2
        add     r7, r7, #0x200000
        add     r9, r9, #0x200000
        add     r9, r9, #4
        add     r0, r5, #28
        cmp     r8, r0
        blo     1b
        pop     {lr}
        bx      lr
        .balign 16
pair:   timed_pair

series: push    {r9, lr}
        mov     r7, r5                          @ the same
        mov     r8, #0
        mov     r12, #1
        bl      run
        mov     r7, r5
        mov     r12, #1
        bl      run
        bl      where
        lsl     r8, r0, #2
        lsl     r12, r6, #21
        lsr     r12, r12, #21
        bl      run
        pop     {r9, lr}
        adr     r2, times
        cmp     r9, #2
        addeq   r2, r2, #READS                  @ from the 13th on
        add     r3, r5, #4
        mov     r12, #READS / 2
1:      ldrh    r0, [r2], #2
        ldrh    r1, [r2]
        sub     r1, r1, r0
        lsl     r1, r1, #1
        strh    r1, [r3], #2
        subs    r12, r12, #1
        bne     1b
        bx      lr
        .balign 16
run:    start
        adr     r9, times
        mov     r3, #READS
        ldr     r1, [r7], r8
1:      subs    r12, r12, #1
        bpl     1b
        ldr     r1, [r4, #UPCOUNT]
        strh    r1, [r9], #2
2:      ldr     r1, [r7], r8            @ read, then go d words further
        ldr     r1, [r4, #UPCOUNT]      @ the time at its end
        strh    r1, [r9], #2
        subs    r3, r3, #1              @ 24 reads
        bne     2b
        bx      lr
        .balign 4
times:  .space  READS * 2 + 4

rows:   push    {lr}
        ldr     r0, =SPIFC
        str     r8, [r5, #16]                   @ CTRL
        ldr     r1, [r0, #4]                    @ CMD
        str     r1, [r5, #20]
        ldr     r1, [r0, #8]                    @ PARA
        str     r1, [r5, #24]
        mov     r9, #0
        mov     r7, r5                          @ the same; the second is the loop's own time
        bl      row
        mov     r7, r5
        bl      row
        str     r0, [r5, #12]
        lsl     r9, r6, #21
        asr     r9, r9, #19
        ldr     r7, =0xb0040000
        bl      row
        str     r0, [r5, #4]
        ldr     r7, =0xb0300000
        bl      row
        str     r0, [r5, #8]
        pop     {lr}
        bx      lr
        .balign 16
row:    timed_row
        .ltorg
