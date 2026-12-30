@ The common part of the examples of docs/hardware/examples.md, included first. Command 0xF1F1 + argument (4 bytes, most significant first,
@ first byte 0) calls `example` with r6 = the argument and r5 = the address of seven words, all 0, that are sent back after "H92E".
@ The argument is one number of 24 bits that selects which variant of the test to run, or gives it a value; each program's head says which.
@ `example` may change every register but sp, and returns with `bx lr`. Loaded and called like ../hello.s, by tools/examples.py.
        .syntax unified
        .arm
        .equ    STATE, 0xbbb6c          @ the stock USB disk code's state
        .equ    STOCK, 0x10700          @ stock dispatcher
        .equ    SEND, 0x5cfd0           @ send(buffer, length)
        .equ    LEN, 32
        .equ    UNCACHED, 0xa0000000    @ added to an address of the SDRAM: the same memory, without the cache
entry:  ldr     r1, =0xf1f1
        cmp     r0, r1
        ldrne   pc, =STOCK
        push    {r4-r11, lr}
        ldr     r4, =STATE
        ldrb    r6, [r4, #0x43]
        ldrb    r0, [r4, #0x44]
        orr     r6, r0, r6, lsl #8
        ldrb    r0, [r4, #0x42]
        orr     r6, r6, r0, lsl #16
        adr     r5, result
        mov     r0, #0
        mov     r1, #7
clear:  str     r0, [r5, r1, lsl #2]
        subs    r1, r1, #1
        bne     clear
        add     r5, r5, #4
        bl      example
        ldr     r4, =STATE
        mov     r0, #1                  @ as the stock 0xFD28 does (0x10598)
        strb    r0, [r4, #0x2c]
        mov     r0, #0
        strb    r0, [r4, #0x54]
        str     r0, [r4, #0x1c]
        adr     r0, result
        mov     r1, #LEN
        ldr     r2, =SEND
        mov     lr, pc
        bx      r2
        ldr     r0, [r4, #0x18]         @ bytes still due to the host
        sub     r0, r0, #LEN
        str     r0, [r4, #0x18]
        pop     {r4-r11, lr}
        bx      lr
        .ltorg
result: .ascii  "H92E"
        .word   0, 0, 0, 0, 0, 0, 0

        .macro  irq_off save            @ interrupts off; keeps the state in a register
        mrs     \save, cpsr
        orr     r0, \save, #0xc0
        msr     cpsr_c, r0
        .endm
        .macro  irq_back save
        msr     cpsr_c, \save
        .endm
