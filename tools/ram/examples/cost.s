@ What an access to memory costs: 64 times the same one, in a loop that runs from the cache.
@ Argument, and what the loop does each time: 0 nothing more; 1 a read that the cache has; 2 a read of a line that it has not; 3 a read
@ through 0xA0000000; 4 a write to a line that it has; 5 a write to a line that it has not; 6 a write through 0xA0000000; 7 a read of the
@ internal RAM; 8 a read of R_CACHE_CTRL; 9 a read of a peripheral, R_TIMERF_PRELOAD; 10 a multiplication by 0x12345678.
@ Result: 1 when done, 0 when timer F is in use, 0x10 unknown argument, 0x11 the cache is not as the stock firmware sets it
@ (R_CACHE_CTRL = 3); CPU cycles of the whole loop, a multiple of 2; the same a second time, with what the first one left in the cache.
@ Subtract argument 0 and divide by 64. The camera's values are in docs/hardware/soc/clocks-power.md.
        .include "example.inc"
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    DRAIN_WRITE_BUFFER, 0x10
        .equ    INVALID_RANGE_SIZE, 0x1c
        .equ    INVALID_RANGE_ADDR, 0x20
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    TIMES, 64
example:
        push    {lr}
        cmp     r6, #10
        movhi   r0, #0x10
        bhi     no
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
        ldr     r8, [r4, #PRELOAD]
        push    {r7, r8}
        mov     r0, #0
        str     r0, [r4, #PRELOAD]
        irq_off r11
        adr     r7, buffer                      @ r7 the address, r8 the step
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
        adr     r9, loops
        add     r9, r9, r6, lsl #5
        mov     r2, #1                          @ once for nothing, to have the loop in the cache
        bl      time
        mov     r1, #1
        str     r1, [r10, #DRAIN_WRITE_BUFFER]
        mov     r1, #TIMES * 16
        str     r1, [r10, #INVALID_RANGE_SIZE]
        adr     r0, buffer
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
        irq_back r11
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
        ldr     r1, =0x12345678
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
        .ltorg
        .macro  turns access:vararg
        .balign 32
1:      \access
        add     r3, r3, r8
        subs    r2, r2, #1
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
        .balign 32
buffer: .space  TIMES * 16
