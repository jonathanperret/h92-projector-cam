@ A tone of 440 Hz for half a second through the loudspeaker, with fades of 16 ms. Argument: 1.
@ 16000 samples a second, triangle wave: 400 samples are 11 periods, so three buffers of 400 are enough: one with the
@ fade in, one played 18 times, one with the fade out, which ends with 48 zeros.
@ R_DAC_PGA's volume is set to 6 meanwhile, the lowest of the ten steps of the stock firmware's Setting menu (6 to 63),
@ and the samples go to 12000 where the stock firmware's button sound goes to 16198: so this is never louder
@ than a button at the lowest step.
@ The registers are written as the stock firmware does for each of its sounds (0x63D74), and as it leaves them after
@ one (0x63DAC). It moves no pin for a sound, so the amplifier needs none from us.
@ The DMA channel comes from the stock firmware's own driver, since its tasks share the channels through its table:
@ 0x1ADDC takes one and starts it, 0x1AE14 gives it the next buffer, 0x1AF70 gives it back. Its interrupt handler
@ (0x19E2C) sets our byte at the end of each buffer. The queue of 16 samples in the output leaves 1 ms to go on.
@ Interrupts stay on but for a few instructions, and the audio task goes on feeding the watchdog. If that task begins
@ a sound of its own meanwhile, the timer and the output are left to it at the end, and it stops them itself.
@ Result:
@ - 1 when done; 2 time ran out, 3 the stock firmware began a sound, 4 the DMA failed, 5 no DMA channel, in all four
@   with ours ended.
@   Nothing changed: 0x10 unknown argument, 0x11 a sound is playing, 0x12 timer D, the CPU clock, timer 4 or the output
@   is not as expected, 0x13 called with interrupts or the change of task off, or in the first 500 ticks;
@ - before: R_DAC_CHA_CTRL; R_DAC_CHB_CTRL; R_DAC_PGA; timer 4's control in 15:0 and preload in 31:16;
@ - buffers ended in 7:0, DMA channel in 15:8, ticks of 10 ms in 23:16;
@ - time from the end of the first buffer to the end of the last, in units of 256 cycles, 562500 a second at 144 MHz.
        .include "example.inc"
        .equ    R_DAC_CHA_CTRL, 0xc00e0000
        .equ    CHB_CTRL, 0x20
        .equ    PGA, 0x2c
        .equ    VOLUME, 6
        .equ    R_TIMERE_CTRL, 0xc0020080       @ timer 4: twice the sample rate
        .equ    PRELOAD, 0x08
        .equ    RATE, 0x10000 - 72000000 / 32000
        .equ    TIMERD, 0x20                    @ from timer 4 down
        .equ    UPCOUNT, 0x10
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d            @ bits 5:0
        @ the stock firmware's
        .equ    OS, 0xb52bc             @ a byte each: interrupts under way, locks on task changes
        .equ    TICKS, 0x30             @ 10 ms each
        .equ    FIRST_TICKS, 500
        .equ    PLAYER, 0xccb6c         @ byte 0 of its player: 0 when it plays nothing
        .equ    PLAYER_DMA, 0xccb22     @ its DMA channel: 0xFF for none
        .equ    DMA_START, 0x1addc      @ (transfer, queue for its end or 0): 0 when started
        .equ    DMA_NEXT, 0x1ae14       @ (transfer): the same
        .equ    DMA_FREE, 0x1af70       @ (transfer)
        .equ    CHANNEL, 14             @ in a transfer, see the end
        .equ    ENDED_AT, 16
        .equ    ENDED, 20
        .equ    TURNS, 2000000
        .equ    SAMPLES, 400            @ in a buffer
        .equ    BUFFERS, 20
        .equ    STEP, 120               @ 12000 / 100, a quarter of a period being 100 steps

        .macro  call function
        ldr     r2, =\function
        mov     lr, pc
        bx      r2
        .endm
example:
        push    {lr}
        ldr     r4, =R_DAC_CHA_CTRL
        ldr     r7, =R_TIMERE_CTRL
        ldr     r8, =OS
        mov     r3, #0x10
        cmp     r6, #1
        bne     out
        ldr     r0, [r4]
        str     r0, [r5, #4]
        ldr     r0, [r4, #CHB_CTRL]
        str     r0, [r5, #8]
        ldr     r0, [r4, #PGA]
        str     r0, [r5, #12]
        ldr     r0, [r7]
        lsl     r0, r0, #16
        ldr     r1, [r7, #PRELOAD]
        lsl     r1, r1, #16
        orr     r0, r1, r0, lsr #16
        str     r0, [r5, #16]

        mov     r3, #0x13
        mrs     r0, cpsr
        tst     r0, #0x80
        bne     out
        ldrh    r0, [r8]
        cmp     r0, #0
        bne     out
        ldr     r0, [r8, #TICKS]
        cmp     r0, #FIRST_TICKS
        bls     out
        bl      quiet
        bne     out
        mov     r3, #0x12
        ldr     r0, =R_SYSTEM_PLLEN
        ldr     r0, [r0]
        and     r0, r0, #0x3f
        cmp     r0, #MHZ144
        bne     out
        ldr     r0, [r7, #-TIMERD]
        bic     r0, r0, #1 << 15        @ overflow flag
        ldr     r1, =0x2061             @ run, no interrupt, source B 6 (always on), source A 1 (clock / 256)
        cmp     r0, r1
        bne     out
        ldr     r0, [r7, #PRELOAD - TIMERD]
        cmp     r0, #0
        bne     out
        ldr     r0, [r7]                @ timer 4 as the stock firmware leaves it: stopped, clock / 2
        bic     r0, r0, #1 << 15
        cmp     r0, #0x60
        bne     out
        ldr     r0, [r4]
        and     r0, r0, #0x7800         @ interrupt off; channel, reference voltage and signed samples on
        cmp     r0, #0x3800
        bne     out
        ldr     r0, [r4, #PGA]
        tst     r0, #1 << 8             @ mute, or a change under way
        bne     out

        @ the three buffers
        adr     r6, buffers
        mov     r1, #0                  @ sample
        mov     r2, #0                  @ phase, 0 to 399
fill:   cmp     r2, #100
        movls   r0, r2
        rsbhi   r0, r2, #200
        cmp     r2, #300
        subhi   r0, r2, #400            @ -100 to 100
        mov     r3, #STEP
        mul     r9, r0, r3
        rsb     r0, r1, #1152           @ 48 less than the samples there are
        cmp     r0, r1
        movgt   r0, r1
        cmp     r0, #256
        movgt   r0, #256
        cmp     r0, #0
        movlt   r0, #0                  @ loudness, 0 to 256
        mul     r3, r9, r0
        asr     r3, r3, #8
        strh    r3, [r6], #2
        add     r2, r2, #11
        cmp     r2, #400
        subhs   r2, r2, #400
        add     r1, r1, #1
        cmp     r1, #3 * SAMPLES
        blo     fill
        sub     r6, r6, #3 * SAMPLES * 2

        irq_off r12
        bl      quiet                   @ again: interrupts were on
        beq     go
        irq_back r12
        b       out
go:     ldr     r0, [r4, #PGA]
        bic     r0, r0, #0x3f
        orr     r0, r0, #VOLUME
        str     r0, [r4, #PGA]
        ldr     r0, [r4, #CHB_CTRL]
        orr     r0, r0, #0xc00          @ one channel for both, set up as A
        str     r0, [r4, #CHB_CTRL]
        ldr     r0, =RATE               @ 0xF736: 32000 overflows per second
        str     r0, [r7, #PRELOAD]
        ldr     r0, =0x2060             @ run, source B 6 (always on), source A 0 (clock / 2)
        str     r0, [r7]                @ start timer 4
        ldr     r0, [r4]
        orr     r0, r0, #0xf            @ bits 3:0 = 0xF and bit 6 = 0, as the stock
        bic     r0, r0, #0x40           @ firmware does for each sound
        str     r0, [r4]
        irq_back r12

        adr     r11, transfer
        str     r6, [r11]
        add     r0, r11, #ENDED
        str     r0, [r11, #ENDED_AT]
        mov     r0, #0
        strb    r0, [r11, #ENDED]
        mov     r0, #0xff
        strb    r0, [r11, #CHANNEL]
        ldr     r10, [r8, #TICKS]
        mov     r9, #0                  @ buffers ended
        mov     r0, r11
        mov     r1, #0
        call    DMA_START
        mov     r3, #5
        cmp     r0, #0
        bne     stop
next:   ldr     r2, =TURNS
wait:   ldrb    r0, [r11, #ENDED]
        cmp     r0, #0
        bne     ended
        ldr     r0, [r8, #TICKS]
        sub     r0, r0, r10
        cmp     r0, #60
        mov     r3, #2
        bhs     stop
        subs    r2, r2, #1
        bne     wait
        b       stop
ended:  mov     r3, #4
        cmp     r0, #1
        bne     stop
        mov     r0, #0
        strb    r0, [r11, #ENDED]
        add     r9, r9, #1
        cmp     r9, #BUFFERS
        beq     played
        cmp     r9, #BUFFERS - 1
        add     r0, r6, #SAMPLES * 2
        addeq   r0, r0, #SAMPLES * 2
        str     r0, [r11]
        mov     r0, r11
        call    DMA_NEXT
        mov     r3, #4
        cmp     r0, #0
        bne     stop
        bl      time
        b       next
played: bl      time
        ldr     r0, =100000             @ about 3 ms, for the samples in the queue: zeros
1:      subs    r0, r0, #1
        bne     1b
        mov     r3, #1

stop:   push    {r3}
        ldrb    r0, [r11, #CHANNEL]
        orr     r9, r9, r0, lsl #8
        ldr     r0, [r8, #TICKS]
        sub     r0, r0, r10
        and     r0, r0, #0xff
        orr     r9, r9, r0, lsl #16
        str     r9, [r5, #20]
        irq_off r12
        ldr     r0, =PLAYER
        ldrb    r0, [r0]
        ldr     r1, =PLAYER_DMA
        ldrb    r1, [r1]
        cmp     r0, #0
        cmpeq   r1, #0xff
        movne   r0, #3
        strne   r0, [sp]
        bne     1f                      @ the stock firmware's sound now
        ldr     r0, [r5, #16]
        bic     r1, r0, #0xff000000
        bic     r1, r1, #0xff0000
        orr     r1, r1, #1 << 15        @ clears the overflow flag
        str     r1, [r7]                @ timer 4 stops
        ldr     r0, [r4]
        orr     r0, r0, #0x40
        bic     r0, r0, #0xf
        str     r0, [r4]
        ldrh    r0, [r5, #18]
        str     r0, [r7, #PRELOAD]
        ldr     r0, [r5, #4]
        str     r0, [r4]
        ldr     r0, [r5, #8]
        str     r0, [r4, #CHB_CTRL]
1:      irq_back r12
        ldrb    r0, [r11, #CHANNEL]
        cmp     r0, #4
        bhs     2f                      @ no channel
        mov     r0, r11
        call    DMA_FREE
2:      irq_off r12
        ldr     r0, [r4, #PGA]          @ the volume last, unless the stock firmware has changed it
        and     r1, r0, #0x3f
        cmp     r1, #VOLUME
        ldreq   r1, [r5, #12]
        andeq   r1, r1, #0x3f
        biceq   r0, r0, #0x3f
        orreq   r0, r0, r1
        streq   r0, [r4, #PGA]
        irq_back r12
        pop     {r3}
out:    str     r3, [r5]
        pop     {lr}
        bx      lr

        @ "equal" when nothing plays: timer 4 stopped, the player idle, no DMA channel of its own
quiet:  mov     r3, #0x11
        ldr     r0, [r7]
        tst     r0, #1 << 13
        bxne    lr
        ldr     r0, =PLAYER
        ldrb    r0, [r0]
        cmp     r0, #0
        ldreq   r0, =PLAYER_DMA
        ldrbeq  r0, [r0]
        cmpeq   r0, #0xff
        bx      lr
time:   ldr     r0, [r7, #UPCOUNT - TIMERD]     @ adds the time since the last call, but for the first
        ldr     r1, last
        str     r0, last
        cmp     r9, #1
        bxeq    lr
        sub     r0, r0, r1
        lsl     r0, r0, #16
        ldr     r1, [r5, #24]
        add     r1, r1, r0, lsr #16
        str     r1, [r5, #24]
        bx      lr
        .ltorg
last:   .word   0
transfer:                               @ as the driver wants it
        .word   0                       @ source
        .word   R_DAC_CHA_CTRL + 4      @ destination, R_DAC_CHA_DATA
        .word   SAMPLES
        .byte   2                       @ bytes in a unit
        .byte   0                       @ time limit: none
        .byte   0xff                    @ channel, filled in by the driver
        .byte   0
        .word   0                       @ address of the byte that tells the end
        .byte   0                       @ which is this one: 1 done, 0xFF failed
        .balign 4
buffers:.space  3 * SAMPLES * 2
