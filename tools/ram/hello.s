@ First code of ours on the H92: answers one more USB command, F1F1, and leaves all the others to the stock firmware.
@ The pointer at 0xBBBC4 leads here in place of the dispatcher at 0x10700: r0 = the first two bytes of the command.
@ Position-independent. No access to the flash. Taken from the K27's hello.s. Build: python3 tools/ram/build.py
        .syntax unified
        .arm
        .equ    STATE, 0xbbb6c          @ the disk code's state; the command block starts at +0x3f
        .equ    STOCK, 0x10700          @ stock dispatcher
        .equ    SEND, 0x5cfd0           @ send(buffer, length)
        .equ    LEN, 24
entry:  ldr     r1, =0xf1f1
        cmp     r0, r1
        ldrne   pc, =STOCK
        push    {r4, r5, r6, lr}
        ldr     r4, =STATE
        adr     r5, reply
        ldr     r0, [r5, #4]            @ calls so far
        add     r0, r0, #1
        str     r0, [r5, #4]
        ldrb    r0, [r4, #0x41]         @ the argument, most significant byte first
        ldrb    r1, [r4, #0x42]
        orr     r0, r1, r0, lsl #8
        ldrb    r1, [r4, #0x43]
        orr     r0, r1, r0, lsl #8
        ldrb    r1, [r4, #0x44]
        orr     r0, r1, r0, lsl #8
        mul     r1, r0, r0              @ something only this code computes
        add     r1, r1, #92
        str     r1, [r5, #8]
        adr     r0, entry
        str     r0, [r5, #12]
        mrs     r0, cpsr
        str     r0, [r5, #16]
        str     sp, [r5, #20]
        mov     r0, #1                  @ as the stock FD28 does (0x10598)
        strb    r0, [r4, #0x2c]
        mov     r0, #0
        strb    r0, [r4, #0x54]
        str     r0, [r4, #0x1c]
        mov     r0, r5
        mov     r1, #LEN
        ldr     r2, =SEND
        mov     lr, pc
        bx      r2
        ldr     r0, [r4, #0x18]         @ bytes still due to the host
        sub     r0, r0, #LEN
        str     r0, [r4, #0x18]
        pop     {r4, r5, r6, lr}
        bx      lr
        .ltorg
reply:  .ascii  "H92!"
        .word   0, 0, 0, 0, 0
