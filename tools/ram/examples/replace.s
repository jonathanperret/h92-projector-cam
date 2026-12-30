@ Which way does a line fill replace? Answers what cache.s leaves open, on the same 16 sets. The
@ argument, 0 to 5, selects one of six tests. Each works on lines A, B, C, D, E and F of the same
@ set, 0x1000 bytes apart, and does the same in several sets. The set has four ways: once A, B, C
@ and D are read, it is full, and E can come in only by replacing one of them.
@
@ Results: first the status: 1 done, 0x10 unknown argument, 0x11 the cache is not as the stock
@ firmware sets it (R_CACHE_CTRL = 3). Then, for arguments 0, 1, 2, 4 and 5, four numbers: in how
@ many of the sets A was still in the cache at the end, in how many B, C, D. All sets behave alike,
@ so each is 0, the line was replaced, or the number of sets. "The way after the last used one" is
@ the rule that cache.s found.
@
@ - Argument 0: is an invalid way filled first? Reads A, B, C, D, then A again, so that B is in the
@   way after the last used one; invalidates C; reads E. Of 16 sets:
@   16 16 0 16: E took the free way of C, and B stayed: yes. This is what the camera gives.
@   16 0 0 16: E replaced B although C's way was free: no.
@ - Argument 1: is a write that hits a use of the way? Reads A, B, C, D, writes A, reads E. Of 16
@   sets:
@   16 0 16 16: E replaced B, the line after A: yes. This is what the camera gives.
@   0 as the first number: E replaced A, the line after D, which was read last: no.
@ - Argument 2: is a line fill a use of the way? Reads A, B, C, D, A again, then E, which replaces
@   B, then F. Of 16 sets:
@   16 0 0 16: F replaced C, the line after E: yes.
@   16 0 16 16: F replaced E, as if only A had been used: no. This is what the camera gives.
@ - Argument 3: do the CPU's fetches of the two instructions ahead bring lines in? Runs a return,
@   the only instruction executed in its line, then looks whether the next line is in the cache. Two
@   numbers, each of 8 lines: with the return as the last word of its line, and as the first.
@   8 0: yes; two words after the first one are still in the same line. This is what the camera
@     gives.
@   0 0: no.
@ - Argument 4: is the line fill of a fetch a use of the way? As argument 2, on 8 sets, but E is
@   brought in by running a return at +0x8 of the line before it: the CPU then fetches one word of
@   E.
@   8 0 0 8: yes. 8 0 8 8: no. This is what the camera gives. A fifth number: the sets where E is in
@   the cache when F is not read. It must be 8; if not, E did not come in, and the first four say
@   nothing. The camera gives 8.
@ - Argument 5: the same with the return at +0xC: the CPU fetches two words of E, and the second
@   hits.
@   8 0 0 8: a fetch that hits is a use, whatever argument 4 gives. This is what the camera gives,
@   with 8 as the fifth number. The emulator lets the CPU fetch only one of the two.
@
@ Uses 6 x 256 bytes from 0x5400 below the program's page, in the free part of the heap that
@ tools/run_ram.py checks, and puts them back.
        .include "example.inc"
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    DRAIN_WRITE_BUFFER, 0x10
        .equ    INVALID_BANK, 0x18
        .equ    INVALID_RANGE_SIZE, 0x1c
        .equ    INVALID_RANGE_ADDR, 0x20
        .equ    GO, 1 << 31
        .equ    SETS, 16
        .equ    WAY, 0x1000
        .equ    LINES, 6
example:
        push    {lr}
        cmp     r6, #5
        movhi   r0, #0x10
        bhi     no
        ldr     r10, =R_CACHE_CTRL
        ldr     r0, [r10]
        and     r0, r0, #7
        cmp     r0, #3
        movne   r0, #0x11
        bne     no
        irq_off r11
        adr     r4, example
        bic     r4, r4, #0xf00
        bic     r4, r4, #0xff
        sub     r4, r4, #0x6000
        add     r4, r4, #0xc00                  @ line A of the first set
        orr     r9, r4, #UNCACHED
        adr     r8, saved
        mov     r0, r9                          @ keep what is there
1:      mov     r1, #0
2:      ldr     r2, [r0, r1]
        str     r2, [r8], #4
        add     r1, r1, #4
        cmp     r1, #SETS * 16
        blo     2b
        add     r0, r0, #WAY
        sub     r1, r0, r9
        cmp     r1, #LINES * WAY
        blo     1b
        bl      invalidate
        cmp     r6, #3
        beq     ahead
        bhi     single
        b       ways
done:   bl      invalidate
        adr     r8, saved
        mov     r0, r9
1:      mov     r1, #0
2:      ldr     r2, [r8], #4
        str     r2, [r0, r1]
        add     r1, r1, #4
        cmp     r1, #SETS * 16
        blo     2b
        add     r0, r0, #WAY
        sub     r1, r0, r9
        cmp     r1, #LINES * WAY
        blo     1b
        bl      invalidate
        irq_back r11
        mov     r0, #1
no:     str     r0, [r5]
        pop     {lr}
        bx      lr

invalidate:                                     @ the whole cache; it writes through, so nothing is lost
        mov     r0, #1
        str     r0, [r10, #DRAIN_WRITE_BUFFER]
        mov     r0, #GO
        orr     r0, r0, #1
        mov     r1, #4
1:      str     r0, [r10, #INVALID_BANK]
        add     r0, r0, #1 << 2
        subs    r1, r1, #1
        bne     1b
        bx      lr
set:    mov     r0, r9                          @ first word of each line = r2, in the memory
1:      mov     r1, #0
2:      str     r2, [r0, r1]
        add     r1, r1, #16
        cmp     r1, #SETS * 16
        blo     2b
        add     r0, r0, #WAY
        sub     r1, r0, r9
        cmp     r1, #LINES * WAY
        blo     1b
        ldr     r0, [r9]                        @ the writes have arrived
        bx      lr

ways:   mov     r2, #1
        bl      set
        mov     r12, #WAY
        mov     r7, #0
1:      add     r0, r4, r7
        ldr     r1, [r0]                        @ A
        ldr     r1, [r0, r12]!                  @ B
        ldr     r1, [r0, r12]!                  @ C
        mov     r3, r0                          @ its address
        ldr     r1, [r0, r12]!                  @ D
        cmp     r6, #1                          @ the argument
        ldrne   r1, [r4, r7]                    @ 0 and 2: read A again
        moveq   r1, #1
        streq   r1, [r4, r7]                    @ 1: write A
        bhs     2f                              @ 1 and 2: C stays valid
        mov     r1, #16
        str     r1, [r10, #INVALID_RANGE_SIZE]
        orr     r1, r3, #GO
        orr     r1, r1, #1
        str     r1, [r10, #INVALID_RANGE_ADDR]  @ 0: invalidate C
2:      ldr     r1, [r0, r12]!                  @ E
        cmp     r6, #2
        ldreq   r1, [r0, r12]                   @ 2: F
        add     r7, r7, #16
        cmp     r7, #SETS * 16
        blo     1b
        mov     r2, #1
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        mov     r2, #0
        bl      set                             @ a line that is still there gives 1, any other 0
        mov     r7, #0
1:      add     r0, r4, r7
        add     r3, r5, #4
        mov     lr, #4
2:      ldr     r1, [r0], r12
        ldr     r2, [r3]
        add     r2, r2, r1
        str     r2, [r3], #4
        subs    lr, lr, #1
        bne     2b
        add     r7, r7, #16
        cmp     r7, #SETS * 16
        blo     1b
        b       done

ahead:  ldr     r3, =0xe12fff1e                 @ bx lr
        mov     r8, #12                         @ where the return is
        add     r12, r5, #4
1:      mov     r7, #0
2:      add     r0, r9, r7
        str     r3, [r0]
        str     r3, [r0, #12]
        mov     r1, #1
        str     r1, [r0, #16]
        ldr     r1, [r0, #16]
        add     r1, r4, r7
        add     r1, r1, r8
        mov     lr, pc
        bx      r1
        mov     r1, #0
        str     r1, [r0, #16]
        ldr     r1, [r0, #16]
        add     r0, r4, r7
        ldr     r1, [r0, #16]                   @ 1: it was there
        ldr     r2, [r12]
        add     r2, r2, r1
        str     r2, [r12]
        add     r7, r7, #32
        cmp     r7, #SETS * 16
        blo     2b
        bl      invalidate
        add     r12, r12, #4
        subs    r8, r8, #12
        beq     1b
        b       done

single: ldr     r3, =0xe12fff1e                 @ bx lr
        cmp     r6, #4
        moveq   r8, #8                          @ where the return is
        movne   r8, #12
        add     r0, r9, #4 * WAY
        add     r0, r0, r8
        mov     r7, #0
1:      str     r3, [r0, r7]                    @ in the line before each E
        add     r7, r7, #32
        cmp     r7, #SETS * 16
        blo     1b
        mov     r3, #1
        bl      five
        mov     r7, #16
1:      add     r0, r4, r7
        add     r3, r5, #4
        mov     lr, #4
2:      ldr     r1, [r0], r12
        ldr     r2, [r3]
        add     r2, r2, r1
        str     r2, [r3], #4
        subs    lr, lr, #1
        bne     2b
        add     r7, r7, #32
        cmp     r7, #SETS * 16
        blo     1b
        bl      invalidate
        mov     r3, #0
        bl      five
        mov     r7, #16
1:      add     r0, r4, #4 * WAY
        ldr     r1, [r0, r7]                    @ E
        ldr     r2, [r5, #20]
        add     r2, r2, r1
        str     r2, [r5, #20]
        add     r7, r7, #32
        cmp     r7, #SETS * 16
        blo     1b
        b       done
five:   push    {lr}                            @ A, B, C, D, A, E by a fetch, and F if r3 is 1; then 0 in the memory
        mov     r2, #1
        bl      set
        mov     r12, #WAY
        mov     r7, #16
1:      add     r0, r4, r7
        ldr     r1, [r0]                        @ A
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!                  @ D
        ldr     r1, [r4, r7]                    @ A
        add     r0, r0, r12                     @ E
        sub     r1, r0, #16
        add     r1, r1, r8
        mov     lr, pc
        bx      r1
        cmp     r3, #1
        ldreq   r1, [r0, r12]                   @ F
        add     r7, r7, #32
        cmp     r7, #SETS * 16
        blo     1b
        mov     r2, #0
        bl      set
        pop     {lr}
        bx      lr
        .ltorg
        .balign 4
saved:  .space  LINES * SETS * 16
