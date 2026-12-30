@ Parts of the cache that the stock firmware never uses, each under its own argument: write back, the flash through the cache, the lockdown
@ command. Each ran three times on the camera, which went on working.
@ Argument 0, write back (bit 2 of R_CACHE_CTRL), on two lines, A in the cache and B not, that hold 1; between the two changes of the mode
@   the program writes nothing but these. Values: R_CACHE_CTRL in the mode, 7 expected; A in the memory after a write of 2: 1 it stayed in the
@   cache, 2 it did not; A in the memory after the command 2 on its range: 2 the command writes the line back; B in the memory after a write
@   of 2: 1 a write that misses brings the line in, 2 it goes to the memory; A read after a write of 3 and the command 1 alone: 2 the write
@   is lost; R_CACHE_CTRL at the end in bits 7:0, 3 expected, and B in the memory then, 2 expected, in bits 15:8.
@ Argument 1, the flash at 0x30000000: cycles of a read of a word, a multiple of 2; of the same again, much less if it is cached; of the next
@   word; of 16 reads, each of a new line; the four tags of the set: how many are that line, valid; of its 4 words, those equal to 0xB0000000's.
@ Argument 2, lockdown, on way 0 of a set: the tag after the command, 0xC0000 + page if locked; 1 if the line is still there after ten
@   others of its set were read, twice each; what unlocks it: 1 the command 1 on its range, 2 on the line, 3 on the way, 4 the stock firmware's
@   start of the cache (0x18158), 5 nothing did; the tag then; the ways of the set that four lines fill after that, 4 expected; the first of
@   these lines, 2 expected: it is what the memory holds.
@ The camera gives 7 1 2 2 2 0x203; 466 560 12 13870 1 4; 0xC07F1 1 1 0x7FE 4 2.
@ Result: 1 when done, 2 when R_CACHE_CTRL is not 3 at the end or the line is still locked, 0 when timer F is in use, 0x10 unknown argument,
@ 0x11 the cache is not as the stock firmware sets it (R_CACHE_CTRL = 3, R_CACHE_CFG = 0), 0x12 the flash is in use; then the values.
@ Uses a line in each of 12 pages from 0xC400 below the program's page, in the free part of the heap that tools/run_ram.py checks, and puts
@ them back.
        .include "example.inc"
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    CFG, 0x04
        .equ    INVALID_LINE, 0x08
        .equ    LOCKDOWN, 0x0c
        .equ    DRAIN_WRITE_BUFFER, 0x10
        .equ    INVALID_BANK, 0x18
        .equ    INVALID_RANGE_SIZE, 0x1c
        .equ    INVALID_RANGE_ADDR, 0x20
        .equ    VALID_LOCK_TAG, 0xf7000000
        .equ    GO, 1 << 31
        .equ    WAY, 0x1000
        .equ    LINES, 12
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    SPIFC, 0xc0010000
        .equ    FLASH_LOCK, 0xb8278             @ the stock firmware's semaphore for the flash: at +0 its kind, 3, at +8 the count
        .equ    FLASH, 0x30001c00               @ in the same set as the lines
example:
        push    {lr}
        cmp     r6, #2
        movhi   r0, #0x10
        bhi     no
        ldr     r10, =R_CACHE_CTRL
        ldr     r0, [r10]
        and     r0, r0, #7
        ldr     r1, [r10, #CFG]
        and     r1, r1, #7
        orr     r0, r0, r1, lsl #3
        cmp     r0, #3
        movne   r0, #0x11
        bne     no
        irq_off r11
        adr     r4, example
        bic     r4, r4, #0xf00
        bic     r4, r4, #0xff
        sub     r4, r4, #0xd000
        add     r4, r4, #0xc00                  @ line A
        orr     r9, r4, #UNCACHED
        bl      kept
        mov     r0, r9
        mov     r12, #LINES
1:      ldm     r0, {r1, r2, r3, r7}            @ keep what is there, then 1 in the first word
        stm     r8!, {r1, r2, r3, r7}
        mov     r1, #1
        str     r1, [r0]
        add     r0, r0, #WAY
        subs    r12, r12, #1
        bne     1b
        ldr     r0, [r9]
        bl      invalidate
        mov     r12, #WAY
        mov     r2, #1
        cmp     r6, #1
        blo     back
        beq     flash
        b       lock
done:   push    {r0}
        bl      invalidate
        bl      kept
        mov     r0, r9
        mov     r12, #LINES
1:      ldm     r8!, {r1, r2, r3, r7}
        stm     r0, {r1, r2, r3, r7}
        add     r0, r0, #WAY
        subs    r12, r12, #1
        bne     1b
        ldr     r0, [r9]
        bl      invalidate
        irq_back r11
        pop     {r0}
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

back:   ldr     r0, [r4]                        @ A is in the cache
        mov     r0, #16
        str     r0, [r10, #INVALID_RANGE_SIZE]
        mov     r1, #2
        mov     r0, #7
        str     r0, [r10]                       @ from here to the end of the mode: no stack, no write but to A and B
        ldr     r3, [r10]
        str     r1, [r4]
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        ldr     r6, [r9]
        orr     r0, r4, #GO
        orr     r0, r0, #2
        str     r0, [r10, #INVALID_RANGE_ADDR]  @ write A back
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        ldr     r7, [r9]
        str     r1, [r4, r12]                   @ B
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        ldr     r8, [r9, r12]
        mov     r0, #3
        str     r0, [r4]
        orr     r0, r4, #GO
        orr     r0, r0, #1
        str     r0, [r10, #INVALID_RANGE_ADDR]  @ invalidate A, not written back
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        ldr     lr, [r4]
        mov     r1, #0x100                      @ leave the mode, as 0x181E8 does: at most 256 tries
1:      mov     r0, #GO
        orr     r0, r0, #2
        str     r0, [r10, #INVALID_BANK]        @ write all four ways back
        orr     r0, r0, #1 << 2
        str     r0, [r10, #INVALID_BANK]
        eor     r0, r0, #3 << 2
        str     r0, [r10, #INVALID_BANK]
        orr     r0, r0, #1 << 2
        str     r0, [r10, #INVALID_BANK]
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        mov     r0, #3
        str     r0, [r10]
        ldr     r0, [r10]
        and     r0, r0, #0xff
        cmp     r0, #3
        beq     2f
        subs    r1, r1, #1
        bne     1b
2:      mov     r1, #GO                         @ and once more out of it
        orr     r1, r1, #2
        str     r1, [r10, #INVALID_BANK]
        orr     r1, r1, #1 << 2
        str     r1, [r10, #INVALID_BANK]
        eor     r1, r1, #3 << 2
        str     r1, [r10, #INVALID_BANK]
        orr     r1, r1, #1 << 2
        str     r1, [r10, #INVALID_BANK]
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        ldr     r1, [r9, r12]
        str     r3, [r5, #4]
        str     r6, [r5, #8]
        str     r7, [r5, #12]
        str     r8, [r5, #16]
        str     lr, [r5, #20]
        orr     r1, r0, r1, lsl #8
        str     r1, [r5, #24]
        cmp     r0, #3
        moveq   r0, #1
        movne   r0, #2
        b       done

flash:  ldr     r1, =FLASH_LOCK                 @ no other task has the flash, and the controller serves the window
        ldr     r1, [r1]
        cmp     r1, #0
        beq     busy
        ldrb    r0, [r1]
        cmp     r0, #3
        ldrheq  r0, [r1, #8]
        cmpeq   r0, #1
        bne     busy
        ldr     r1, =SPIFC
        ldr     r1, [r1]
        ldr     r0, =0x101
        and     r1, r1, r0
        cmp     r1, #1                          @ ready, no commands
        bne     busy
        ldr     r8, =R_TIMERF_CTRL
        ldr     r0, [r8]
        tst     r0, #1 << 13
        movne   r0, #0
        bne     done
        ldr     r1, [r8, #PRELOAD]
        push    {r0, r1}
        mov     r0, #0
        str     r0, [r8, #PRELOAD]
        ldr     r0, =0x2060                     @ run, source B 6 (always on), source A 0 (clock / 2)
        str     r0, [r8]
        mov     r7, r4                          @ once with line A, to have the loop in the cache
timed:  mov     r3, r5
        b       1f
        .balign 16
1:      ldr     r0, [r8, #UPCOUNT]
        ldr     r1, [r7]
        ldr     r2, [r8, #UPCOUNT]
        sub     r2, r2, r0
        lsl     r2, r2, #1
        str     r2, [r3, #4]!
        add     r0, r5, #8
        cmp     r3, r0
        addeq   r7, r7, #4                      @ the third: the next word
        blo     1b
        add     r0, r5, #12
        cmp     r3, r0
        bne     1b
        cmp     r7, #0x10000000
        ldrlo   r7, =FLASH
        blo     timed
        mov     lr, #0
        ldr     r0, [r10, #CFG]
        orr     r0, r0, #4
        str     r0, [r10, #CFG]
        ldr     r2, =VALID_LOCK_TAG + 0xc00
        ldr     r12, =0xb0001                   @ valid, page of FLASH
2:      ldr     r1, [r2]
        cmp     r1, r12
        addeq   lr, lr, #1
        add     r2, r2, #0x100000               @ the next way
        tst     r2, #0x400000
        beq     2b
        ldr     r0, [r10, #CFG]
        bic     r0, r0, #4
        str     r0, [r10, #CFG]
        str     lr, [r5, #20]
        ldr     r7, =FLASH
        orr     r3, r7, #0x80000000
        mov     r12, #0
        mov     lr, #4
3:      ldr     r0, [r7], #4
        ldr     r1, [r3], #4
        cmp     r0, r1
        addeq   r12, r12, #1
        subs    lr, lr, #1
        bne     3b
        str     r12, [r5, #24]
        mov     lr, #16
        ldr     r0, [r8, #UPCOUNT]
4:      ldr     r1, [r7], #16
        subs    lr, lr, #1
        bne     4b
        ldr     r1, [r8, #UPCOUNT]
        sub     r0, r1, r0
        lsl     r0, r0, #1
        str     r0, [r5, #16]
        pop     {r0, r1}
        str     r1, [r8, #PRELOAD]
        str     r0, [r8]
        mov     r0, #1
        b       done
busy:   mov     r0, #0x12
        b       done

lock:   mov     r0, #GO                         @ as 0x17DB8: invalidate the line, drain, lock
        orr     r0, r0, #1
        orr     r0, r0, #0xc00
        str     r0, [r10, #INVALID_LINE]
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        orr     r0, r4, #GO
        str     r0, [r10, #LOCKDOWN]
        bl      tag
        str     r0, [r5, #4]
        mov     r1, #2
        str     r1, [r9]                        @ the line, if it is still there, holds 1
        ldr     r1, [r9]
        mov     r3, #10
        add     r0, r4, #WAY
1:      ldr     r1, [r0]
        ldr     r1, [r0]
        add     r0, r0, #WAY
        subs    r3, r3, #1
        bne     1b
        ldr     r1, [r4]
        cmp     r1, #1
        moveq   r0, #1
        movne   r0, #0
        str     r0, [r5, #8]
        mov     r8, #1
        mov     r0, #16
        str     r0, [r10, #INVALID_RANGE_SIZE]
        orr     r0, r4, #GO
        orr     r0, r0, #1
        str     r0, [r10, #INVALID_RANGE_ADDR]
        bl      locked
        beq     2f
        mov     r8, #2
        mov     r0, #GO
        orr     r0, r0, #1
        orr     r0, r0, #0xc00
        str     r0, [r10, #INVALID_LINE]
        bl      locked
        beq     2f
        mov     r8, #3
        bl      invalidate
        bl      locked
        beq     2f
        mov     r8, #4
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        mov     r0, #0
        str     r0, [r10]                       @ the cache off
        str     r0, [r10, #CFG]
        bl      invalidate
        mov     r0, #3
        str     r0, [r10]
        bl      locked
        movne   r8, #5
2:      str     r8, [r5, #12]
        bl      tag
        str     r0, [r5, #16]
        bl      invalidate
        mov     r0, r4                          @ four lines for the four ways
        ldr     r1, [r0]
        add     r0, r0, #WAY
        str     r1, [r5, #24]
        ldr     r1, [r0]
        add     r0, r0, #WAY
        ldr     r1, [r0]
        add     r0, r0, #WAY
        ldr     r1, [r0]
        ldr     r0, [r10, #CFG]
        orr     r0, r0, #4
        str     r0, [r10, #CFG]
        ldr     r3, =VALID_LOCK_TAG + 0xc00
        mov     r7, #0
3:      ldr     r1, [r3]
        and     r1, r1, #3 << 18
        cmp     r1, #2 << 18                    @ valid, not locked
        addeq   r7, r7, #1
        add     r3, r3, #0x100000
        tst     r3, #0x400000
        beq     3b
        ldr     r0, [r10, #CFG]
        bic     r0, r0, #4
        str     r0, [r10, #CFG]
        str     r7, [r5, #20]
        cmp     r8, #5
        moveq   r0, #2
        movne   r0, #1
        b       done
locked: push    {lr}                            @ equal: way 0 is not locked
        str     r2, [r10, #DRAIN_WRITE_BUFFER]
        bl      tag
        tst     r0, #1 << 18
        pop     {lr}
        bx      lr
tag:    ldr     r0, [r10, #CFG]                 @ of way 0
        orr     r0, r0, #4
        str     r0, [r10, #CFG]
        ldr     r1, =VALID_LOCK_TAG + 0xc00
        ldr     r3, [r1]
        ldr     r0, [r10, #CFG]
        bic     r0, r0, #4
        str     r0, [r10, #CFG]
        mov     r0, r3
        bx      lr
        .ltorg
        .balign 4
saved:  .space  LINES * 16
