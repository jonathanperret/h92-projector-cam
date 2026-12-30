@ What an access costs: the time of 64 accesses of one kind, in a loop that runs from the cache. The
@ argument selects the kind of access. Results: first the status: 1 done, 0 timer F is in use, 0x10
@ unknown argument, 0x11 the cache is not as the stock firmware sets it (R_CACHE_CTRL = 3), 0x12
@ timer G or the flash is in use. Then the CPU cycles of the whole loop, a multiple of 2, and those
@ of the same loop run a second time, with what the first left in the cache.
@
@ Arguments 0 to 15. The cost of one access is (cycles - cycles of argument 0) / 64.
@ - 0: no access, the loop alone.
@ - 1: a read of a line that the cache has. 2: a read of a new line each time; the second loop finds
@   them all in the cache. 3: a read through 0xA0000000.
@ - 4: a write to a line that the cache has. 5: a write to a line that it has not, a new one each
@   time. 6: a write through 0xA0000000.
@ - 7: a read of the internal RAM. 8: a read of R_CACHE_CTRL. 9: a read of a peripheral,
@   R_TIMERF_PRELOAD. 10: no access, but a multiplication by 0x12345678.
@ - 11: a write to the internal RAM, 0xF8000400. 12: a write to a peripheral, R_TIMERG_PRELOAD, with
@   timer G stopped. 13: a write to R_CACHE_CFG. All three write the value that is there.
@ - 14: a read of R_SYSTEM_PLLEN.
@ - 15: a read of the flash through 0xB0000000, 16 bytes further each time. A third number: CTRL of
@   the flash controller. For other distances see readahead.s and readahead2.s.
@ Argument 16: what does a fetch from the internal RAM cost? Runs 64 instructions without effect
@   there, twice, then from the cache: three numbers. A fetch takes 1 + (second - third) / 67
@   cycles: 64, the return, and the two after it. First and second 0: the internal RAM did not keep
@   the code, and nothing was run.
@ Arguments 0x100 + n, n from 0 to 64: how many writes does the write buffer take? n writes with
@   nothing between, each to a new line, then some 200 cycles without any. While the buffer takes
@   them, one more write costs 2 cycles; from the n on where it costs more, the buffer is full.
@ Arguments 0x200 + n: the same through 0xA0000000. The camera's values are in
@ docs/hardware/soc/clocks-power.md.
        .include "example.inc"
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    DRAIN_WRITE_BUFFER, 0x10
        .equ    INVALID_RANGE_SIZE, 0x1c
        .equ    INVALID_RANGE_ADDR, 0x20
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    TIMES, 64
        .equ    CFG, 0x04
        .equ    G, 0x20                         @ timer G, after timer F
        .equ    SRAM, 0xf8000400                @ of the internal RAM, which the stock firmware does not use
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    SPIFC, 0xc0010000
        .equ    FLASH_LOCK, 0xb8278             @ the stock firmware's semaphore for the flash: at +0 its kind, 3, at +8 the count
        .macro  far reg, at:vararg              @ adr, for a label too far for it
        ldr     \reg, =\at - 9f - 8
9:      add     \reg, pc, \reg
        .endm
example:
        push    {lr}
        cmp     r6, #16
        bls     2f
        bic     r0, r6, #0xff
        cmp     r0, #0x100
        cmpne   r0, #0x200
        bne     1f
        and     r0, r6, #0xff
        cmp     r0, #TIMES
        bls     2f
1:      mov     r0, #0x10
        b       no
2:
        ldr     r10, =R_CACHE_CTRL
        ldr     r0, [r10]
        and     r0, r0, #7
        cmp     r0, #3
        movne   r0, #0x11
        bne     no
        ldr     r4, =R_TIMERF_CTRL
        ldr     r7, [r4]
        tst     r7, #1 << 13                    @ running?
        movne   r0, #0
        bne     no
        cmp     r6, #12
        bne     1f
        ldr     r0, [r4, #G]
        tst     r0, #1 << 13
        movne   r0, #0x12
        bne     no
1:      ldr     r0, =0x12345678
        str     r0, operand
        ldr     r8, [r4, #PRELOAD]
        push    {r7, r8}
        mov     r0, #0
        str     r0, [r4, #PRELOAD]
        irq_off r11
        far     r7, buffer                      @ r7 the address, r8 the step
        mov     r8, #0
        cmp     r6, #2
        cmpne   r6, #5
        moveq   r8, #16
        cmp     r6, #3
        cmpne   r6, #6
        orreq   r7, r7, #UNCACHED
        moveq   r8, #16
        cmp     r6, #7
        moveq   r7, #0xf8000000
        cmp     r6, #8
        moveq   r7, r10
        cmp     r6, #9
        addeq   r7, r4, #PRELOAD
        cmp     r6, #10
        bhi     more
        adr     r9, loops
        add     r9, r9, r6, lsl #5
ready:  mov     r2, #1                          @ once for nothing, to have the loop in the cache
        bl      time
        mov     r1, #1
        str     r1, [r10, #DRAIN_WRITE_BUFFER]
        mov     r1, #TIMES * 16
        str     r1, [r10, #INVALID_RANGE_SIZE]
        far     r0, buffer
        orr     r1, r0, #1 << 31
        orr     r1, r1, #1                      @ invalidate
        str     r1, [r10, #INVALID_RANGE_ADDR]
        cmp     r6, #1
        cmpne   r6, #4
        ldreq   r1, [r0]
        mov     r2, #TIMES
        bl      time
        str     r0, [r5, #4]
        mov     r2, #TIMES
        bl      time
        str     r0, [r5, #8]
back:   irq_back r11
        pop     {r7, r8}
        str     r8, [r4, #PRELOAD]
        str     r7, [r4]
        mov     r0, #1
no:     str     r0, [r5]
        pop     {lr}
        bx      lr
time:   push    {lr}                            @ cycles that r2 turns of the loop at r9 take
        mov     r0, #0
        str     r0, [r4]
        str     r0, [r4, #UPCOUNT]
        ldr     r0, =0x2060                     @ run, source B 6 (always on), source A 0 (clock / 2)
        str     r0, [r4]
        mov     r3, r7
        ldr     r1, operand
        ldr     r12, [r4, #UPCOUNT]
        mov     lr, pc
        bx      r9
        ldr     r0, [r4, #UPCOUNT]
        sub     r0, r0, r12
        lsl     r0, r0, #1
        mov     r1, #0
        str     r1, [r4]
        pop     {lr}
        bx      lr
more:   cmp     r6, #0x100
        bhs     burst
        cmp     r6, #16
        beq     inside
        cmp     r6, #15
        beq     window
        cmp     r6, #12
        ldrlo   r7, =SRAM
        addeq   r7, r4, #G + PRELOAD
        addhi   r7, r10, #CFG
        cmp     r6, #14
        ldreq   r7, =R_SYSTEM_PLLEN
        ldrne   r1, [r7]                        @ what is there is written again
        strne   r1, operand
        adreq   r9, reading
        adrne   r9, writing
        b       ready
window: ldr     r1, =FLASH_LOCK                 @ no other task has the flash, and the controller serves the window
        ldr     r1, [r1]
        cmp     r1, #0
        beq     1f
        ldrb    r0, [r1]
        cmp     r0, #3
        ldrheq  r0, [r1, #8]
        cmpeq   r0, #1
        bne     1f
        ldr     r1, =SPIFC
        ldr     r1, [r1]
        str     r1, [r5, #12]
        and     r1, r1, #1 << 8
        ldr     r0, [r5, #12]
        and     r0, r0, #1
        cmp     r0, r1, lsr #8                  @ ready 1, commands 0
        movhi   r7, #0xb0000000
        movhi   r8, #16
        adrhi   r9, reading
        bhi     ready
1:      mov     r0, #0x12
        irq_back r11
        pop     {r7, r8}
        str     r8, [r4, #PRELOAD]
        b       no
burst:  tst     r6, #0x200
        orrne   r7, r7, #UNCACHED
        mov     r8, #16
        and     r6, r6, #0xff
        adr     r9, sled
        bl      time                            @ once for nothing, all of it
        add     r9, r9, #TIMES * 4
        sub     r9, r9, r6, lsl #2
        bl      time
        str     r0, [r5, #4]
        bl      time
        str     r0, [r5, #8]
        b       back
inside: ldr     r9, =SRAM
        far     r3, buffer                      @ 65 words of code here and there, what was there at +512
        add     r12, r3, #512
        ldr     r1, =0xe1a00000                 @ mov r0, r0
        mov     r2, #0
1:      ldr     r0, [r9, r2]
        str     r0, [r12, r2]
        cmp     r2, #TIMES * 4
        ldreq   r1, =0xe12fff1e                 @ bx lr
        str     r1, [r3, r2]
        str     r1, [r9, r2]
        add     r2, r2, #4
        bne     1b
        mov     r2, #0
2:      ldr     r0, [r9, r2]
        ldr     r1, [r3, r2]
        cmp     r0, r1
        bne     3f
        cmp     r2, #TIMES * 4
        add     r2, r2, #4
        bne     2b
        bl      time
        str     r0, [r5, #4]
        bl      time
        str     r0, [r5, #8]
        far     r9, buffer
        bl      time
        bl      time
        str     r0, [r5, #12]
3:      ldr     r9, =SRAM
        far     r12, buffer + 512
        mov     r2, #0
4:      ldr     r0, [r12, r2]
        str     r0, [r9, r2]
        cmp     r2, #TIMES * 4
        add     r2, r2, #4
        bne     4b
        b       back
operand:
        .word   0
        .ltorg
        .macro  turns access:vararg
        .balign 32
1:      \access                                 @ the access under test
        add     r3, r3, r8                      @ its address, and the step
        subs    r2, r2, #1                      @ 64 iterations
        bne     1b
        bx      lr
        .endm
        .balign 32
loops:  turns
        turns   ldr r0, [r3]
        turns   ldr r0, [r3]
        turns   ldr r0, [r3]
        turns   str r0, [r3]
        turns   str r0, [r3]
        turns   str r0, [r3]
        turns   ldr r0, [r3]
        turns   ldr r0, [r3]
        turns   ldr r0, [r3]
        turns   mul r0, r2, r1
reading:
        turns   ldr r0, [r3]
writing:
        turns   str r1, [r3]
        .balign 32
sled:   .rept   TIMES
        str     r1, [r3], r8
        .endr
        mov     r2, #64
1:      subs    r2, r2, #1
        bne     1b
        bx      lr
        .balign 32
buffer: .space  TIMES * 16
