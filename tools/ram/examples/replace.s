@ Which way does a line fill replace? What cache.s leaves open, on the same 16 sets.
@ In each set, lines A, B, C, D are read with the cache invalidated before. Result of arguments 0 to 2: of 16 sets, those where A, B, C, D
@   are still there at the end, asked in this order.
@ Argument 0: A is read again, C invalidated by its address, then E is read. 16 16 0 16 an invalid way is filled first; 16 0 0 16 the way
@   after the last used one, valid or not.
@ Argument 1: A is written, then E is read. 16 0 16 16 a write that hits is a use of the way; 0 0 0 0 it is not.
@ Argument 2: A is read again, then E and F. 16 0 0 16 a line fill is a use of the way; 16 0 16 16 only a hit is.
@ Argument 3: of 8 lines, those that come into the cache when the last instruction of the line before, a return, is run; the same when the
@   return is the first instruction of the line before. 8 0: the CPU's fetches of the two instructions ahead bring lines in.
@ The camera gives 16 16 0 16; 16 0 16 16; 16 0 16 16; 8 0.
@ Argument 4: is the line fill of a fetch a use of the way? As argument 2 on 8 of the sets, but E is brought in by running a return at +0x8
@   of the line before it: one word of E is fetched, and no more. Of 8 sets, those where A, B, C, D are still there: 8 0 0 8 it is a use,
@   8 0 8 8 it is not. The fifth value: the sets where E is there when F is not read; if it is not 8, E did not come in, and the first four
@   say nothing.
@ Argument 5: the same with the return at +0xC: two words of E are fetched, and the second hits. 8 0 0 8 8 if a fetch that hits is a use,
@   whatever argument 4 gives. The emulator lets the CPU fetch only one of the two.
@ The camera gives 8 0 8 8 8 for argument 4 and 8 0 0 8 8 for argument 5.
@ Result: 1 when done, 0x10 unknown argument, 0x11 the cache is not as the stock firmware sets it (R_CACHE_CTRL = 3); then the values.
@ Uses 6 x 256 bytes from 0x5400 below the program's page, in the free part of the heap that tools/run_ram.py checks, and puts them back.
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
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!
        mov     r3, r0
        ldr     r1, [r0, r12]!                  @ D
        cmp     r6, #1
        ldrne   r1, [r4, r7]                    @ A
        moveq   r1, #1
        streq   r1, [r4, r7]
        bhs     2f
        mov     r1, #16
        str     r1, [r10, #INVALID_RANGE_SIZE]
        orr     r1, r3, #GO
        orr     r1, r1, #1
        str     r1, [r10, #INVALID_RANGE_ADDR]  @ C
2:      ldr     r1, [r0, r12]!                  @ E
        cmp     r6, #2
        ldreq   r1, [r0, r12]                   @ F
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
