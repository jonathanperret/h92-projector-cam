@ One reading of the converter: input 0, the battery and five buttons. No argument.
@ Result: 1 when done, 0 when the stock firmware's own reading does not end, 2 when ours does not; the value, 0 to 4095; R_ADC_MADC_CTRL before
@ and at the end of the reading; R_SYSTEM_POWER_CTRL1, whose bit 0 is the power button.
        .include "example.inc"
        .equ    R_ADC_SETUP, 0xc00d0000
        .equ    MADC_CTRL, 0x04
        .equ    MADC_DATA, 0x08
        .equ    ADCRIF, 1 << 15         @ interrupt flag; write 1 to clear
        .equ    RIEN, 1 << 14           @ interrupt enable
        .equ    CNVRDY, 1 << 7          @ over
        .equ    STRCNV, 1 << 6          @ start
        .equ    ERRORS, 3 << 4          @ write 1 to clear; must be 0 at the end
        .equ    R_SYSTEM_POWER_CTRL1, 0xd0000068
example:
        ldr     r0, =R_SYSTEM_POWER_CTRL1
        ldr     r0, [r0]
        str     r0, [r5, #16]
        ldr     r4, =R_ADC_SETUP
        mov     r2, #0x10000
idle:   irq_off r11
        ldr     r7, [r4, #MADC_CTRL]
        tst     r7, #ADCRIF             @ the stock firmware's reading: under way, or not taken yet
        tsteq   r7, #STRCNV
        beq     free
        irq_back r11
        subs    r2, r2, #1
        bne     idle
        bx      lr
free:   str     r7, [r5, #8]
        bic     r8, r7, #RIEN
        bic     r8, r8, #ERRORS
        bic     r8, r8, #7              @ input 0
        orr     r0, r8, #ADCRIF
        orr     r0, r0, #ERRORS
        str     r0, [r4, #MADC_CTRL]    @ clear the flags
        orr     r0, r8, #STRCNV
        str     r0, [r4, #MADC_CTRL]    @ start
        mov     r2, #0x4000             @ reads of the register, at most
poll:   ldr     r1, [r4, #MADC_CTRL]
        tst     r1, #ADCRIF             @ conversion complete?
        bne     over
        subs    r2, r2, #1
        bne     poll
over:   str     r1, [r5, #12]
        ldr     r0, [r4, #MADC_DATA]    @ the result
        lsl     r0, r0, #16
        lsr     r0, r0, #20             @ bits 15:4
        str     r0, [r5, #4]
        cmp     r2, #0
        moveq   r0, #2
        movne   r0, #1
        str     r0, [r5]
        orr     r0, r8, #ADCRIF
        str     r0, [r4, #MADC_CTRL]    @ clear our flag, with the interrupt still off
        bic     r7, r7, #ERRORS
        str     r7, [r4, #MADC_CTRL]    @ the stock firmware's input and interrupt
        irq_back r11
        bx      lr
        .ltorg
