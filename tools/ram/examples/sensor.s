@ Reads the image sensor's registers 0x09, 0x0A and 0x0B over I2C, byte by byte as the stock firmware does (0x1BD9C). Nothing is
@ written to the sensor but the number of the register to read. Argument: 1 to give the sensor its clock meanwhile, 0 not to.
@ Result: 1 when all are read, 0 when the I2C or the argument is not as expected (nothing changed), 2 when the sensor does not
@ acknowledge, 3 when the I2C does not end a step; the values, register 0x09 in bits 7:0, 0x0A in 15:8, 0x0B in 23:16; where it stopped:
@ step in bits 7:0 (1 address to write, 2 register's number, 3 address to read, 4 value, 5 stop), register in 15:8, R_I2C_ICSR in 23:16,
@ and bit 31 when "byte done" was still up before a start; IOC4 in bits 0 to 3 (level, output, direction, attribute), R_I2C_MISC in 15:8;
@ then as found: R_SYSTEM_CTRL, R_SYSTEM_CKGEN_CTRL, R_CSI_TG_CTRL1.
        .include "example.inc"
        .equ    R_I2C_ICCR, 0xc00b0000
        .equ    ICSR, 0x04
        .equ    IDSR, 0x0c
        .equ    IDEBCLK, 0x10
        .equ    TXCLKLSB, 0x14
        .equ    MISC, 0x18
        .equ    INTRPEND, 1 << 4        @ ICCR: byte done; write 1 to go on
        .equ    ACKEN, 1 << 7           @ ICCR: acknowledge
        .equ    NONACK, 1 << 0          @ ICSR
        .equ    BUSY, 1 << 5            @ ICSR: read; written, 1 is a start and 0 a stop
        .equ    MASTER_TX, 0xd0         @ ICSR, with the block on
        .equ    MASTER_RX, 0x90
        .equ    CLOCK, 0x2cf            @ 100 kHz with the CPU at 144 MHz: bits 11:8 in ICCR, 7:0 in TXCLKLSB
        .equ    SENSOR, 0x80
        .equ    FIRST, 0x09
        .equ    LAST, 0x0b
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    R_SYSTEM_CTRL, 0xd000000c
        .equ    SEN_CLK, 0x2900         @ as the stock firmware (0x18F48); 11 is the SDK's SEN_48M_SEL
        .equ    R_SYSTEM_CKGEN_CTRL, 0xd0000058
        .equ    R_CSI_TG_CTRL1, 0xd0500244
        .equ    TG_CLK, 0x4800          @ as the stock firmware (0x18F74, 0x18FA8)
        .equ    TURNS, 0x8000           @ longest wait, over 1 ms; a byte takes 0.09 ms
        .equ    DELAY, 720000           @ turns of 4 cycles: 20 ms, which the stock firmware waits too (0x2EBE8)
example:
        push    {r6, lr}
        ldr     r4, =R_I2C_ICCR
        ldr     r1, =R_IOC_I_DATA       @ then R_IOC_O_DATA, R_IOC_DIR, R_IOC_ATT
        mov     r2, #0
        mov     r3, #0
pins:   ldr     r0, [r1, r3, lsl #2]
        lsr     r0, r0, #4
        and     r0, r0, #1
        orr     r2, r2, r0, lsl r3
        add     r3, r3, #1
        cmp     r3, #4
        blo     pins
        ldr     r7, [r4, #MISC]
        and     r0, r7, #0xff
        orr     r0, r2, r0, lsl #8
        str     r0, [r5, #12]
        ldr     r1, =R_SYSTEM_CTRL
        ldr     r0, [r1]
        str     r0, [r5, #16]
        ldr     r0, [r1, #R_SYSTEM_CKGEN_CTRL - R_SYSTEM_CTRL]
        str     r0, [r5, #20]
        ldr     r1, =R_CSI_TG_CTRL1
        ldr     r0, [r1]
        str     r0, [r5, #24]

        ldr     r3, [r4, #ICSR]
        ldr     r8, [r4]
        cmp     r6, #1
        bhi     out
        and     r2, r2, #0xe
        cmp     r2, #0xe                @ IOC4 a plain output at 1, as the stock firmware leaves it
        bne     out
        tst     r7, #1                  @ the stock firmware has the I2C on its pins, or waits for its interrupt
        tsteq   r8, #1 << 5
        tsteq   r3, #BUSY
        bne     out
        ldr     r9, [r4, #IDEBCLK]
        ldr     r10, [r4, #TXCLKLSB]
        ldr     r2, [r4, #IDSR]
        push    {r2, r3}

        cmp     r6, #0
        beq     setup
        irq_off r11
        ldr     r1, =R_SYSTEM_CTRL
        ldr     r0, [r1]
        orr     r0, r0, #SEN_CLK
        str     r0, [r1]
        ldr     r1, =R_CSI_TG_CTRL1
        ldr     r0, [r1]
        orr     r0, r0, #TG_CLK
        str     r0, [r1]
        irq_back r11
setup:  mov     r0, #1                  @ pins to the I2C, no queue
        str     r0, [r4, #MISC]
        mov     r0, #0
        str     r0, [r4]
        mov     r0, #0x10
        str     r0, [r4, #IDEBCLK]
        mov     r0, #CLOCK & 0xff
        str     r0, [r4, #TXCLKLSB]
        ldr     r0, =DELAY
delay:  subs    r0, r0, #1
        bne     delay

        mov     r6, #FIRST
next:   mov     r12, #1
        mov     r0, #CLOCK >> 8
        mov     r1, #MASTER_TX
        mov     r2, #SENSOR
        bl      start
        bne     failed
        mov     r12, #2
        str     r6, [r4, #IDSR]
        bl      go_on
        bne     failed
        bl      ack
        bne     failed
        mov     r1, #MASTER_TX
        bl      stop
        bne     failed
        mov     r12, #3
        mov     r0, #ACKEN
        orr     r0, r0, #CLOCK >> 8
        mov     r1, #MASTER_RX
        mov     r2, #SENSOR | 1
        bl      start
        bne     failed
        mov     r12, #4
        bl      go_on                   @ without ACKEN: the only byte is the last one
        bne     failed
        ldr     r0, [r4, #IDSR]
        and     r0, r0, #0xff
        sub     r1, r6, #FIRST
        lsl     r1, r1, #3
        ldr     r2, [r5, #4]
        orr     r2, r2, r0, lsl r1
        str     r2, [r5, #4]
        mov     r1, #MASTER_RX
        bl      stop
        bne     failed
        add     r6, r6, #1
        cmp     r6, #LAST
        bls     next
        mov     r0, #1
        str     r0, [r5]
        b       restore

failed: str     r0, [r5]                @ 2 or 3
        ldr     r1, [r4, #ICSR]
        ldr     r0, [r5, #8]
        orr     r0, r0, r12
        orr     r0, r0, r6, lsl #8
        and     r1, r1, #0xff
        orr     r0, r0, r1, lsl #16
        str     r0, [r5, #8]
        cmp     r12, #3
        movlo   r1, #MASTER_TX
        movhs   r1, #MASTER_RX
        bl      stop

restore:
        pop     {r2, r3}
        str     r2, [r4, #IDSR]
        str     r3, [r4, #ICSR]         @ BUSY was 0: no start
        bic     r8, r8, #0x50           @ writing 1 to these flags would clear them
        str     r8, [r4]
        str     r9, [r4, #IDEBCLK]
        str     r10, [r4, #TXCLKLSB]
        str     r7, [r4, #MISC]
        ldr     r6, [sp]
        cmp     r6, #0
        beq     out
        irq_off r11                     @ clears the bits that were 0
        ldr     r1, =R_CSI_TG_CTRL1
        ldr     r2, [r5, #24]
        mov     r3, #TG_CLK
        bic     r3, r3, r2
        ldr     r0, [r1]
        bic     r0, r0, r3
        str     r0, [r1]
        ldr     r1, =R_SYSTEM_CTRL
        ldr     r2, [r5, #16]
        mov     r3, #SEN_CLK
        bic     r3, r3, r2
        ldr     r0, [r1]
        bic     r0, r0, r3
        str     r0, [r1]
        irq_back r11
out:    pop     {r6, lr}
        bx      lr

@ The routines below return with Z set when all went well, or else with r0 = 2, no acknowledge, or 3, no end.
start:  str     r0, [r4]                @ r0 for ICCR, r1 for ICSR, r2 the address
        str     r1, [r4, #ICSR]
        str     r2, [r4, #IDSR]
        ldr     r0, [r4]
        tst     r0, #INTRPEND
        ldrne   r0, [r5, #8]
        orrne   r0, r0, #1 << 31
        strne   r0, [r5, #8]
        ldr     r0, [r4, #ICSR]
        orr     r0, r0, #BUSY
        str     r0, [r4, #ICSR]
        mov     r3, lr
        bl      done
        mov     lr, r3
        bxne    lr
ack:    mov     r2, #TURNS
no_ack: ldr     r0, [r4, #ICSR]
        tst     r0, #NONACK
        bxeq    lr
        subs    r2, r2, #1
        bne     no_ack
        movs    r0, #2
        bx      lr
go_on:  mov     r0, #INTRPEND
        orr     r0, r0, #CLOCK >> 8
        str     r0, [r4]
done:   mov     r2, #TURNS
undone: ldr     r0, [r4]
        tst     r0, #INTRPEND
        bne     ended
        subs    r2, r2, #1
        bne     undone
        movs    r0, #3
        bx      lr
ended:  cmp     r0, r0
        bx      lr
stop:   str     r1, [r4, #ICSR]
        mov     r2, #TURNS
busy:   ldr     r0, [r4, #ICSR]
        tst     r0, #BUSY
        bxeq    lr
        subs    r2, r2, #1
        bne     busy
        mov     r12, #5
        movs    r0, #3
        bx      lr
        .ltorg
