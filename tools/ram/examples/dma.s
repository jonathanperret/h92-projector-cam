@ Copy 256 bytes with DMA, and see what the cache does to it. Argument: the channel, 0 to 7.
@ Before: the source is written without the cache, read and written again through it; the destination is read through it.
@ Result: 1 when done, 0 when the channel is in use, 2 when the copy does not end; words copied as last written, of 64; words copied as
@ first written; words of the destination that a normal read gets wrong after the copy; R_DMA_INT at the end; reads of it.
        .include "example.inc"
        .equ    R_DMA0_CTRL, 0xd0300000         @ channel n at + n * 0x40, and from 4 on 0x100 further
        .equ    SRC_ADDR, 0x04
        .equ    TAR_ADDR, 0x08
        .equ    TX_COUNT, 0x0c
        .equ    MISC, 0x18
        .equ    R_DMA_INT, 0xd03001fc
        .equ    USED, 0xbc9b4                   @ the stock firmware's table: a byte for each channel, not 0 when taken
        .equ    WORDS, 64
example:
        push    {lr}
        and     r6, r6, #7
        ldr     r4, =R_DMA0_CTRL
        add     r4, r4, r6, lsl #6
        cmp     r6, #4
        addhs   r4, r4, #0x100
        mov     r9, #0x11               @ done and failed: bits n and n + 4
        lsl     r9, r9, r6
        lslhs   r9, r9, #8              @ and from channel 4 on bits n + 8 and n + 12
        irq_off r11
        ldr     r0, =USED
        ldrb    r0, [r0, r6]
        cmp     r0, #0
        ldreq   r0, [r4]
        tsteq   r0, #1
        bne     out
        adr     r7, source
        add     r8, r7, #WORDS * 4      @ destination
        orr     r0, r7, #UNCACHED
        mov     r1, #0x11000000
        bl      fill
        mov     r0, r7
        bl      read
        mov     r1, #0x22000000
        bl      fill                    @ the last value of the source, through the cache
        orr     r0, r8, #UNCACHED
        mov     r1, #0x33000000
        bl      fill
        mov     r0, r8
        bl      read

        mov     r0, #1 << 9             @ reset the channel, clear its flags
        str     r0, [r4]
        ldr     r10, =R_DMA_INT
        str     r9, [r10]
        ldr     r3, [r4, #MISC]
        orr     r0, r3, #0xff0          @ the longest time limit
        str     r0, [r4, #MISC]
        orr     r0, r7, #0x20000000     @ DMA wants the SDRAM's own address
        str     r0, [r4, #SRC_ADDR]
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TAR_ADDR]
        mov     r0, #WORDS              @ 64
        str     r0, [r4, #TX_COUNT]
        ldr     r0, =0x22109            @ words, bursts of 8, interrupt, start: as the BootROM does
        str     r0, [r4]                @ the control register: the copy starts
        mov     r2, #0
poll:   ldr     r1, [r10]
        add     r2, r2, #1
        tst     r1, r9
        bne     over
        cmp     r2, #0x10000
        blo     poll
over:   str     r1, [r5, #16]
        str     r2, [r5, #20]
        and     r1, r1, r9
        bic     r2, r9, r9, lsl #4      @ the lower of the two bits: done, and not failed
        cmp     r6, #4
        lslhs   r12, r2, #0
        cmp     r1, r2
        moveq   r0, #1
        movne   r0, #2
        str     r0, [r5]
        mov     r0, #1 << 9
        str     r0, [r4]
        str     r9, [r10]
        str     r3, [r4, #MISC]

        orr     r0, r8, #UNCACHED
        mov     r1, #0x22000000
        bl      match
        str     r2, [r5, #4]
        mov     r1, #0x11000000
        bl      match
        str     r2, [r5, #8]
        mov     r0, r8
        mov     r1, #0x22000000
        bl      match
        rsb     r2, r2, #WORDS
        str     r2, [r5, #12]
out:    irq_back r11
        pop     {lr}
        bx      lr
fill:   mov     r2, #0                  @ word i = r1 + i
1:      add     r3, r1, r2
        str     r3, [r0, r2, lsl #2]
        add     r2, r2, #1
        cmp     r2, #WORDS
        blo     1b
        bx      lr
read:   mov     r2, #0
1:      ldr     r3, [r0, r2, lsl #2]
        add     r2, r2, #1
        cmp     r2, #WORDS
        blo     1b
        bx      lr
match:  mov     r2, #0                  @ how many words are r1 + i
        mov     r3, #0
1:      ldr     r12, [r0, r3, lsl #2]
        sub     r12, r12, r1
        cmp     r12, r3
        addeq   r2, r2, #1
        add     r3, r3, #1
        cmp     r3, #WORDS
        blo     1b
        bx      lr
        .ltorg
        .balign 32
source: .space  WORDS * 8
