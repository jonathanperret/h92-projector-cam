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
@ Argument 4: all 1024 tags, just after the whole cache was invalidated, read by code in the program's page: how many are valid; of the
@   invalid ones, how many hold the page of the code that reads them; the page of argument 5's code; 0; anything else; the last of these.
@ Argument 5: the same, read by a copy of that code six pages below. If the second value is nearly 1024 in both, an invalid line's tag reads
@   as the page of the code that asks; if the second is so in one and the third in the other, the tags keep what was there last.
@ Argument 6: R_CACHE_ACCESS_COUNT, in bits 15:0, and R_CACHE_HIT_COUNT, in 31:16, for a loop of 16 turns with nothing more; with a write
@   that hits; a write that misses; a read through 0xA0000000; a write through it; a read of a peripheral, R_TIMERF_PRELOAD. 16 more than the
@   first value: that access is counted; the same: it is not.
@ The camera gives 17 1007 0 0 0 0 for argument 4 and 16 0 1008 0 0 0 for argument 5: the invalid tags hold the page of the program, which
@   invalidated them, whoever reads them. For argument 6: 88 accesses; 16 more for each of the two writes, none for the others; 87 hits, as
@   the code that measures misses once, then 104 for the write that hits and 88 for the others.
@ Result: 1 when done, 0x10 unknown argument, 0x11 the cache is not as the stock firmware sets it (R_CACHE_CTRL = 3); then the values.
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
        .equ    R_TIMERF_PRELOAD, 0xc00200a8
example:
        push    {lr}
        cmp     r6, #6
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
        bl      kept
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
        cmp     r6, #4
        blo     tags
        adreq   r7, all
        beq     2f
        cmp     r6, #6
        beq     counts
        adr     r0, all                         @ a copy of `all` in the free page
        mov     r1, r4
        adr     r2, all_end
1:      ldr     r3, [r0], #4
        str     r3, [r1], #4
        cmp     r0, r2
        blo     1b
        mov     r7, r4
2:      bl      invalidate
        adr     r1, example
        lsr     r1, r1, #12                     @ the two pages, as in a tag
        lsr     r0, r4, #12
        cmp     r6, #4
        moveq   r2, r1
        moveq   r3, r0
        movne   r2, r0
        movne   r3, r1
        mov     lr, pc
        bx      r7
        b       done
done:   bl      invalidate
        bl      kept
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

kept:   adr     r8, example                     @ r8 = saved, too far for one adr
        ldr     r0, 1f
        add     r8, r8, r0
        bx      lr
1:      .word   saved - example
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

all:    push    {r4, r5, r9, r11, lr}           @ no access to the memory from here on, but for the tags
        mov     r9, r2                          @ page of this code
        mov     r12, r3                         @ the other
        mov     r2, #0                          @ valid
        mov     r3, #0                          @ this page
        mov     r4, #0                          @ the other
        mov     r6, #0                          @ 0
        mov     r7, #0                          @ others
        mov     r8, #0                          @ the last of them
        ldr     r0, [r10, #CFG]
        orr     r0, r0, #4
        str     r0, [r10, #CFG]
        mov     r0, #VALID_LOCK_TAG
1:      ldr     r1, [r0], #16
        tst     r1, #1 << 19
        addne   r2, r2, #1
        bne     2f
        cmp     r1, r9
        addeq   r3, r3, #1
        beq     2f
        cmp     r1, r12
        addeq   r4, r4, #1
        beq     2f
        cmp     r1, #0
        addeq   r6, r6, #1
        addne   r7, r7, #1
        movne   r8, r1
2:      tst     r0, #0x1000                     @ the next way
        addne   r0, r0, #0x100000
        subne   r0, r0, #0x1000
        tst     r0, #0x400000
        beq     1b
        ldr     r0, [r10, #CFG]
        bic     r0, r0, #4
        str     r0, [r10, #CFG]
        mov     r1, r4
        pop     {r4, r5, r9, r11, lr}
        str     r2, [r5, #4]
        str     r3, [r5, #8]
        str     r1, [r5, #12]
        str     r6, [r5, #16]
        str     r7, [r5, #20]
        str     r8, [r5, #24]
        bx      lr
all_end:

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

counts: ldr     r1, [r4]                        @ for the write that hits
        adr     r12, loops
        add     r6, r5, #4
        mov     r3, r4
        bl      count
        bl      count
        add     r3, r4, #WAY                    @ never read
        bl      count
        mov     r3, r9
        bl      count
        bl      count
        ldr     r3, =R_TIMERF_PRELOAD
        bl      count
        b       done
count:  push    {lr}                            @ the loop at r12, once for nothing, to have it in the cache, then counted
        mov     r2, #16
        mov     lr, pc
        bx      r12
        ldr     r7, [r10, #ACCESS_COUNT]
        ldr     r8, [r10, #HIT_COUNT]
        mov     r2, #16
        mov     lr, pc
        bx      r12
        ldr     r0, [r10, #ACCESS_COUNT]
        ldr     r2, [r10, #HIT_COUNT]
        sub     r0, r0, r7
        sub     r2, r2, r8
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        orr     r0, r0, r2, lsl #16
        str     r0, [r6], #4
        add     r12, r12, #32
        pop     {lr}
        bx      lr
        .ltorg
        .macro  sixteen access:vararg
        .balign 32
1:      \access
        subs    r2, r2, #1
        bne     1b
        bx      lr
        .endm
        .balign 32
loops:  sixteen mov r0, r0
        sixteen str r1, [r3]
        sixteen str r1, [r3]
        sixteen ldr r1, [r3]
        sixteen str r1, [r3]
        sixteen ldr r1, [r3]
        .balign 4
saved:  .space  5 * SETS * 16
