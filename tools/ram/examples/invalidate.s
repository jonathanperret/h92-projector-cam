@ Does the CPU see what DMA wrote once the cache lines are invalidated? And does DMA copy what the CPU wrote just before?
@ Argument: the number of words in bits 23:8, 1 to 4096; in 7:0 what to do after the copy: 0 nothing,
@ 1 invalidate each line in the four ways, 2 invalidate the range of addresses, 3 invalidate the four ways whole.
@ The cache never holds the only copy of anything: it writes through (bit 2 of R_CACHE_CTRL is 0, checked). Channel 3. The copy is
@ from 0x700000 to 0x708000, which must be free.
@ Result: 1 when done, 0 when the channel is in use, 2 when the copy does not end, 0x10 unknown argument, 0x11 the cache writes back; of the
@ words, those copied as last written; stale words in a normal read after the command; wrong words through 0xA0000000; R_CACHE_CTRL; time of
@ the command in units of 256 cycles (timer D, only read).
        .include "example.inc"
        .equ    R_DMA3_CTRL, 0xd03000c0
        .equ    SRC_ADDR, 0x04
        .equ    TAR_ADDR, 0x08
        .equ    TX_COUNT, 0x0c
        .equ    MISC, 0x18
        .equ    INT, 0x1fc - 0xc0
        .equ    DONE, 0x88                      @ done and failed: bits 3 and 7
        .equ    USED, 0xbc9b4 + 3               @ the stock firmware's table: not 0 when taken
        .equ    TIMERD_UPCOUNT, 0xc0020070
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    INVALID_LINE, 0x08
        .equ    DRAIN_WRITE_BUFFER, 0x10
        .equ    INVALID_BANK, 0x18
        .equ    INVALID_RANGE_SIZE, 0x1c
        .equ    INVALID_RANGE_ADDR, 0x20
        .equ    GO, 1 << 31
        .equ    MAX, 4096
        .equ    SOURCE, 0x700000
        .equ    TARGET, 0x708000
example:
        push    {lr}
        lsr     r1, r6, #8
        str     r1, words
        and     r6, r6, #0xff
        sub     r1, r1, #1
        cmp     r1, #MAX
        cmplo   r6, #4
        movhs   r0, #0x10
        bhs     no
        ldr     r10, =R_CACHE_CTRL
        ldr     r1, [r10]
        str     r1, [r5, #16]
        tst     r1, #1 << 2
        movne   r0, #0x11
        bne     no
        irq_off r11
        ldr     r4, =R_DMA3_CTRL
        ldr     r0, =USED
        ldrb    r0, [r0]
        cmp     r0, #0
        ldreq   r0, [r4]
        tsteq   r0, #1
        bne     out
        ldr     r7, =SOURCE
        ldr     r8, =TARGET
        mov     r0, r7
        mov     r1, #0x11000000
        bl      fill
        mov     r0, r7
        bl      match                           @ into the cache
        mov     r0, r8
        mov     r1, #0x33000000
        bl      fill
        mov     r0, r8
        bl      match

        ldr     r9, [r4, #MISC]
        mov     r0, #1 << 9                     @ reset the channel, clear its flags
        str     r0, [r4]
        mov     r0, #DONE
        str     r0, [r4, #INT]
        orr     r0, r9, #0xff0                  @ the longest time limit
        str     r0, [r4, #MISC]
        orr     r0, r7, #0x20000000             @ DMA wants the SDRAM's own address
        str     r0, [r4, #SRC_ADDR]
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TAR_ADDR]
        ldr     r0, words
        str     r0, [r4, #TX_COUNT]
        ldr     r12, =0x22109                   @ words, bursts of 8, interrupt, start
        mov     r0, r7
        mov     r1, #0x22000000
        bl      fill                            @ the last value of the source
        str     r12, [r4]                       @ and the copy at once
        mov     r2, #0x100000
poll:   ldr     r1, [r4, #INT]
        tst     r1, #DONE
        bne     over
        subs    r2, r2, #1
        bne     poll
over:   and     r1, r1, #DONE
        cmp     r1, #8
        moveq   r0, #1
        movne   r0, #2
        str     r0, [r5]
        mov     r0, #1 << 9
        str     r0, [r4]
        mov     r0, #DONE
        str     r0, [r4, #INT]
        str     r9, [r4, #MISC]

        ldr     r9, =TIMERD_UPCOUNT
        ldr     r12, [r9]
        mov     r3, #1
        cmp     r6, #0
        beq     finish
        str     r3, [r10, #DRAIN_WRITE_BUFFER]
        cmp     r6, #2
        beq     range
        bhi     ways
        mov     r0, r8                          @ 1: 16 bytes a line, bits 11:4 of the address
line:   ldr     r1, =0xff0
        and     r1, r1, r0
        orr     r1, r1, #GO
        orr     r1, r1, #1                      @ invalidate
        mov     r2, #4
1:      str     r1, [r10, #INVALID_LINE]
        add     r1, r1, #1 << 2                 @ way
        subs    r2, r2, #1
        bne     1b
        add     r0, r0, #16
        ldr     r1, words
        add     r1, r8, r1, lsl #2
        cmp     r0, r1
        blo     line
        b       finish
range:  ldr     r0, words                       @ the size
        lsl     r0, r0, #2                      @ in bytes
        str     r0, [r10, #INVALID_RANGE_SIZE]
        orr     r0, r8, #GO                     @ the address, and bit 31: start
        orr     r0, r0, #1                      @ invalidate
        str     r0, [r10, #INVALID_RANGE_ADDR]
        b       finish
ways:   mov     r1, #GO
        orr     r1, r1, #1
        mov     r2, #4
1:      str     r1, [r10, #INVALID_BANK]
        add     r1, r1, #1 << 2
        subs    r2, r2, #1
        bne     1b
finish: ldr     r0, [r9]
        sub     r0, r0, r12
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        str     r0, [r5, #20]
        mov     r0, r8
        mov     r1, #0x22000000
        bl      match
        ldr     r0, words
        sub     r2, r0, r2
        str     r2, [r5, #8]
        orr     r0, r8, #UNCACHED
        bl      match
        str     r2, [r5, #4]
        ldr     r0, words
        sub     r2, r0, r2
        str     r2, [r5, #12]
out:    irq_back r11
        pop     {lr}
        bx      lr
no:     str     r0, [r5]
        pop     {lr}
        bx      lr
fill:   mov     r2, #0                          @ word i = r1 + i
1:      add     r3, r1, r2
        str     r3, [r0, r2, lsl #2]
        add     r2, r2, #1
        ldr     r3, words
        cmp     r2, r3
        blo     1b
        bx      lr
match:  push    {r4, r7}                          @ how many words are r1 + i
        ldr     r7, words
        mov     r2, #0
        mov     r3, #0
1:      ldr     r4, [r0, r3, lsl #2]
        sub     r4, r4, r1
        cmp     r4, r3
        addeq   r2, r2, #1
        add     r3, r3, #1
        cmp     r3, r7
        blo     1b
        pop     {r4, r7}
        bx      lr
words:  .word   0
        .ltorg
