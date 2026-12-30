@ The time of two reads of the flash with a wait between them, and of reads in a row in several orders: does the CPU get the first word of a
@ line before the line fill ends, and does the flash controller read further than it was asked? Only reads the flash, through its windows.
@ Argument kind << 16 + n, n up to 1000: a read, n + 1 turns of an empty loop, 4 cycles each, a second read. Kinds: 0 the same word, 1 the last
@   word of its line, 2 the first word of the next line, all through the cache at 0x30000000, with a line that the cache does not have; past
@   the cache at 0xB0000000: 3 the next word, 4 a word 0x10000 further. Values: cycles of the first read; from its end to the start of the
@   second; of the second; the same three for another address. More cycles from one to the other than the loop takes: something else waited.
@ Argument 0x50000 + order: 32 reads past the cache, of 0 the same word, 1 consecutive words upwards, 2 downwards, 3 words 16 bytes apart,
@   4 words 0x1C710 bytes apart. Values: cycles of the 32, with their loop; the same from another address; the loop with a read that hits
@   each time; CTRL of the flash controller.
@ The camera: the first word comes before the line fill ends, and the flash controller reads on by itself; the numbers are in
@   docs/hardware/soc/clocks-power.md.
@ Cycles are a multiple of 2, and those of one read include some 9 of the measurement. Before each first read the flash is left alone for
@ 5120 cycles. Interrupts are off for less than 0.5 ms.
@ Result: 1 when done, 0 when timer F is in use, 0x10 unknown argument, 0x11 the cache is not as the stock firmware sets it
@ (R_CACHE_CTRL = 3, R_CACHE_CFG = 0), 0x12 the flash is in use; then the values.
@ The code must stay under 0x800 bytes: the lines under test are in the sets from 0x800 on. The test in emulator/tests/examples.rs checks it.
        .include "example.inc"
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
        .equ    ORDERS, 5                       @ the kind that is not a pair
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
example:
        push    {lr}
        lsr     r9, r6, #16
        bic     r6, r6, r9, lsl #16
        cmp     r9, #ORDERS
        movlo   r0, #1000
        moveq   r0, #4
        movhi   r0, #0
        cmpls   r6, r0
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
        adr     lr, 2f
        cmp     r9, #ORDERS
        beq     orders
        b       pairs
2:      mov     r0, #0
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

pairs:  push    {lr}
        add     r0, r6, r9                      @ a page of the flash for each n, not the one of the call before
        ldr     r8, =0x30010800
        add     r8, r8, r0, lsl #12
        cmp     r9, #3
        orrhs   r8, r8, #0x80000000             @ past the cache
        adr     r0, second
        ldr     r0, [r0, r9, lsl #2]
        push    {r0, r8}
        mov     r7, r5                          @ twice with a line of the memory, to have the code in the cache
        mov     r9, r5
        mov     r12, #1
        bl      pair
        mov     r12, #1
        bl      pair
        pop     {r7, r8}                        @ r7 from the first to the second, r8 the first
        add     r9, r8, r7
        mov     r7, r8
        mov     r12, r6
        bl      pair
        stmib   r5, {r0, r1, r2}
        ldr     r0, =0x200040                   @ another line, in another set
        add     r7, r7, r0
        add     r9, r9, r0
        mov     r12, r6
        bl      pair
        add     r3, r5, #16
        stm     r3, {r0, r1, r2}
        pop     {lr}
        bx      lr
second: .word   0, 12, 16, 4, 0x10000
        .balign 16
pair:   start
        ldr     r0, [r4, #UPCOUNT]
        ldr     r1, [r7]
        ldr     r1, [r4, #UPCOUNT]
1:      subs    r12, r12, #1
        bpl     1b
        ldr     r2, [r4, #UPCOUNT]
        ldr     r3, [r9]
        ldr     r3, [r4, #UPCOUNT]
        sub     r3, r3, r2
        sub     r2, r2, r1
        sub     r0, r1, r0
        lsl     r0, r0, #1
        lsl     r1, r2, #1
        lsl     r2, r3, #1
        bx      lr

orders: push    {lr}
        str     r8, [r5, #16]                   @ CTRL
        mov     r9, #0
        mov     r7, r5                          @ twice with a word of the memory: the code is then in the cache, and this the loop's own time
        bl      row
        mov     r7, r5
        bl      row
        str     r0, [r5, #12]
        adr     r0, steps
        ldr     r9, [r0, r6, lsl #2]
        ldr     r7, =0xb0010000
        bl      row
        str     r0, [r5, #4]
        ldr     r7, =0xb0040000
        bl      row
        str     r0, [r5, #8]
        pop     {lr}
        bx      lr
steps:  .word   0, 4, -4, 16, 0x1c710
        .balign 16
row:    start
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
        .ltorg
