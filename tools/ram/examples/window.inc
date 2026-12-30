@ The common part of readahead.s and readahead2.s, which time reads of the flash through its windows; after example.inc. It only reads the flash
@ and its controller. window_open goes on with interrupts off, timer F ready, the whole cache invalid, r4 = R_TIMERF_CTRL, r8 = CTRL of the
@ flash controller, r10 = R_CACHE_CTRL, r11 = the state of the interrupts; or it ends the example with result 0, 0x11 or 0x12. window_close
@ puts all back and ends it with 1. Both use the labels `no`, `back` and `busy`. `lr` was pushed before.
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    CFG, 0x04
        .equ    DRAIN_WRITE_BUFFER, 0x10
        .equ    INVALID_BANK, 0x18
        .equ    GO, 1 << 31
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    SPIFC, 0xc0010000
        .equ    FLASH_LOCK, 0xb8278             @ the stock firmware's semaphore for the flash: at +0 its kind, 3, at +8 the count
        .equ    TIMES, 32
        .macro  window_open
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
        ldr     r1, =FLASH_LOCK                 @ no other task has the flash, and the controller serves the window
        ldr     r1, [r1]
        cmp     r1, #0
        beq     busy
        ldrb    r0, [r1]
        cmp     r0, #3
        ldrheq  r0, [r1, #8]
        cmpeq   r0, #1
        bne     busy
        ldr     r1, =SPIFC
        ldr     r8, [r1]
        ldr     r0, =0x101
        and     r1, r8, r0
        cmp     r1, #1                          @ ready, no commands
        bne     busy
        ldr     r4, =R_TIMERF_CTRL
        ldr     r0, [r4]
        tst     r0, #1 << 13                    @ running?
        movne   r0, #0
        bne     back
        ldr     r1, [r4, #PRELOAD]
        push    {r0, r1}
        mov     r0, #0
        str     r0, [r4, #PRELOAD]
        mov     r0, #1                          @ invalidate the whole cache; it writes through, so nothing is lost
        str     r0, [r10, #DRAIN_WRITE_BUFFER]
        mov     r0, #GO
        orr     r0, r0, #1
        mov     r1, #4
1:      str     r0, [r10, #INVALID_BANK]
        add     r0, r0, #1 << 2
        subs    r1, r1, #1
        bne     1b
        .endm
        .macro  window_close
        mov     r0, #0
        str     r0, [r4]
        pop     {r0, r1}
        str     r1, [r4, #PRELOAD]
        str     r0, [r4]
        mov     r0, #1
back:   irq_back r11
no:     str     r0, [r5]
        pop     {lr}
        bx      lr
busy:   mov     r0, #0x12
        b       back
        .endm
        .macro  start                           @ timer F from 0, then 5120 cycles without an access to the flash
        mov     r0, #0
        str     r0, [r4]
        mov     r0, #0x2000                     @ run, source B 6 (always on), source A 0 (clock / 2)
        orr     r0, r0, #0x60
        str     r0, [r4]
        mov     r3, #1280
1:      subs    r3, r3, #1
        bne     1b
        .endm
@ r0, r1, r2 = cycles of a read of the word at r7; from its end to the next; of a read of the word at r9, r12 + 1 turns of the loop later
        .macro  timed_pair
        start
        ldr     r0, [r4, #UPCOUNT]
        ldr     r1, [r7]                @ the first read
        ldr     r1, [r4, #UPCOUNT]      @ its end
1:      subs    r12, r12, #1            @ the wait, 4 cycles per iteration
        bpl     1b
        ldr     r2, [r4, #UPCOUNT]      @ the end of the wait
        ldr     r3, [r9]                @ the second read
        ldr     r3, [r4, #UPCOUNT]      @ its end
        sub     r3, r3, r2
        sub     r2, r2, r1
        sub     r0, r1, r0
        lsl     r0, r0, #1
        lsl     r1, r2, #1
        lsl     r2, r3, #1
        bx      lr
        .endm
@ r0 = cycles of 32 reads, from r7 on in steps of r9
        .macro  timed_row
        start
        mov     r3, #TIMES
        ldr     r0, [r4, #UPCOUNT]
1:      ldr     r1, [r7]
        add     r7, r7, r9
        subs    r3, r3, #1
        bne     1b
        ldr     r1, [r4, #UPCOUNT]
        sub     r0, r1, r0
        lsl     r0, r0, #1
        bx      lr
        .endm
