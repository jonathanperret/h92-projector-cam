@ How the cache works, on lines of 16 sets that this program does not use itself.
@ Argument 0: which line does a new one replace? Lines A, B, C, D of a set are read, A again, then a fifth. Result: of 16 sets, those where
@   A, B, C, D are still there, asked in this order: 0 0 0 0 each way in turn, 16 0 0 0 the one not used for longest, 16 16 0 x a tree,
@   some of each at random, 16 0 16 16 the way after the last used one. The camera gives 16 0 16 16.
@ Argument 1: of 16 lines, those that a write brings into the cache; those that 0x20000000 + address does not find when they are there at
@   their address from 0; those stale at 0x20000000 + address after a write at the address from 0; those that stay there when the range of
@   addresses from 0 is invalidated. The camera gives 0 16 16 16.
@ Argument 2: a routine that gives 1 is read as data, then changed to give 2 through 0xA0000000, and called: 1 if code and data share the
@   cache; what it gives once a normal write has changed it to 3; once 0xA0000000 has changed it to 4; once its line was invalidated.
@   The camera gives 1 3 3 4.
@ Argument 3: the tags, at 0xF7000000, of the four ways of a set where only way n holds a line, the first of argument 0; then how much
@   R_CACHE_ACCESS_COUNT and R_CACHE_HIT_COUNT went up by 16 reads of it. No code that the stock firmware runs does this.
@   The camera gives 0x807F8, 0x7FE three times, 0x61, 0x61.
@ Result: 1 when done, 0x10 unknown argument, 0x11 the cache is not as the stock firmware sets it (R_CACHE_CTRL = 3); then the four values.
@ Uses 5 x 256 bytes from 0x5400 below the program's page, in the free part of the heap that tools/run_ram.py checks, and puts them back.
        .include "example.inc"
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    CFG, 0x04
        .equ    DRAIN_WRITE_BUFFER, 0x10
        .equ    INVALID_BANK, 0x18
        .equ    INVALID_RANGE_SIZE, 0x1c
        .equ    INVALID_RANGE_ADDR, 0x20
        .equ    ACCESS_COUNT, 0x40
        .equ    HIT_COUNT, 0x44
        .equ    VALID_LOCK_TAG, 0xf7000000
        .equ    GO, 1 << 31
        .equ    SETS, 16
        .equ    WAY, 0x1000
example:
        push    {lr}
        cmp     r6, #3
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
        mov     r0, r9                          @ keep what is there: 5 x 64 words
1:      mov     r1, #0
2:      ldr     r2, [r0, r1]
        str     r2, [r8], #4
        add     r1, r1, #4
        cmp     r1, #SETS * 16
        blo     2b
        add     r0, r0, #WAY
        sub     r1, r0, r9
        cmp     r1, #5 * WAY
        blo     1b
        bl      invalidate
        cmp     r6, #1
        blo     replace
        beq     writes
        cmp     r6, #2
        beq     code
        b       tags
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
        cmp     r1, #5 * WAY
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
one:    mov     r1, #1                          @ invalidate the line at r0
        str     r1, [r10, #DRAIN_WRITE_BUFFER]
        mov     r1, #16
        str     r1, [r10, #INVALID_RANGE_SIZE]
        orr     r1, r0, #GO
        orr     r1, r1, #1
        str     r1, [r10, #INVALID_RANGE_ADDR]
        bx      lr
set:    mov     r0, r9                          @ first word of each line = r2, in the memory
1:      mov     r1, #0
2:      str     r2, [r0, r1]
        add     r1, r1, #16
        cmp     r1, #SETS * 16
        blo     2b
        add     r0, r0, #WAY
        sub     r1, r0, r9
        cmp     r1, #5 * WAY
        blo     1b
        ldr     r0, [r9]                        @ the writes have arrived
        bx      lr

replace:
        mov     r2, #1
        bl      set
        mov     r12, #WAY
        mov     r7, #0
1:      add     r0, r4, r7
        ldr     r1, [r0]                        @ A
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!
        ldr     r1, [r0, r12]!                 @ D
        ldr     r1, [r4, r7]                    @ A
        ldr     r1, [r0, r12]!                 @ the fifth
        add     r7, r7, #16
        cmp     r7, #SETS * 16
        blo     1b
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

writes: mov     r7, #0
1:      add     r0, r4, r7
        orr     r3, r0, #UNCACHED
        mov     r1, #1
        str     r1, [r3, #4]
        ldr     r2, [r3, #4]
        str     r1, [r0]                        @ brings the line in, or not
        str     r1, [r10, #DRAIN_WRITE_BUFFER]
        ldr     r2, [r3]
        mov     r1, #0
        str     r1, [r3, #4]
        ldr     r2, [r3, #4]
        ldr     r2, [r0, #4]                    @ 1: it did
        ldr     r1, [r5, #4]
        add     r1, r1, r2
        str     r1, [r5, #4]
        bl      one
        mov     r1, #1
        str     r1, [r3]
        ldr     r2, [r3]
        ldr     r2, [r0]                        @ there, with 1
        mov     r1, #2
        str     r1, [r3]
        ldr     r2, [r3]
        orr     r12, r0, #0x20000000
        ldr     r2, [r12]                       @ 2: not found
        ldr     r1, [r5, #8]
        add     r1, r1, r2, lsr #1
        str     r1, [r5, #8]
        mov     r1, #4                          @ now it is there at both addresses, or at the only one
        str     r1, [r0]
        str     r1, [r10, #DRAIN_WRITE_BUFFER]
        ldr     r2, [r3]
        ldr     r2, [r12]                       @ 4: the write is seen
        cmp     r2, #4
        ldr     r1, [r5, #12]
        addne   r1, r1, #1
        str     r1, [r5, #12]
        mov     r1, #8
        str     r1, [r3]
        ldr     r2, [r3]
        bl      one
        ldr     r2, [r12]                       @ 8: invalidated too
        cmp     r2, #8
        ldr     r1, [r5, #16]
        addne   r1, r1, #1
        str     r1, [r5, #16]
        add     r7, r7, #16
        cmp     r7, #SETS * 16
        blo     1b
        b       done

code:   ldr     r7, =0xe3a00001                 @ mov r0, #1
        str     r7, [r9]
        ldr     r1, =0xe12fff1e                 @ bx lr
        str     r1, [r9, #4]
        str     r1, [r9, #8]
        str     r1, [r9, #12]
        ldr     r1, [r9, #12]
        ldr     r1, [r4]
        add     r7, r7, #1
        str     r7, [r9]
        ldr     r1, [r9]
        mov     lr, pc
        bx      r4
        str     r0, [r5, #4]
        add     r7, r7, #1
        str     r7, [r4]
        mov     r1, #1
        str     r1, [r10, #DRAIN_WRITE_BUFFER]
        ldr     r1, [r9]
        mov     lr, pc
        bx      r4
        str     r0, [r5, #8]
        add     r7, r7, #1
        str     r7, [r9]
        ldr     r1, [r9]
        mov     lr, pc
        bx      r4
        str     r0, [r5, #12]
        mov     r0, r4
        bl      one
        mov     lr, pc
        bx      r4
        str     r0, [r5, #16]
        b       done

tags:   ldr     r1, [r4]
        ldr     r7, [r10, #ACCESS_COUNT]
        ldr     r8, [r10, #HIT_COUNT]
        mov     r2, #16
1:      ldr     r1, [r4]
        subs    r2, r2, #1
        bne     1b
        ldr     r0, [r10, #ACCESS_COUNT]
        sub     r0, r0, r7
        str     r0, [r5, #20]
        ldr     r0, [r10, #HIT_COUNT]
        sub     r0, r0, r8
        str     r0, [r5, #24]
        ldr     r7, [r10, #CFG]
        orr     r0, r7, #4
        str     r0, [r10, #CFG]
        ldr     r0, =VALID_LOCK_TAG + 0xc00     @ the set of r4
        ldr     r1, [r0]
        add     r0, r0, #0x100000
        ldr     r2, [r0]
        add     r0, r0, #0x100000
        ldr     r3, [r0]
        add     r0, r0, #0x100000
        ldr     r12, [r0]
        str     r7, [r10, #CFG]
        str     r1, [r5, #4]
        str     r2, [r5, #8]
        str     r3, [r5, #12]
        str     r12, [r5, #16]
        b       done
        .ltorg
        .balign 4
saved:  .space  5 * SETS * 16
