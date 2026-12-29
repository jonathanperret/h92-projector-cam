@ flash.inc for the BootROM's USB mode. It goes to 0xF8000640, and the pointer at 0xF80001BC leads to it.
        .equ    STATE, 0xf8000170
        .equ    CDB, STATE+0x33
        .equ    STOCK, 0xf0001731       @ Thumb, as SEND
        .equ    SEND, 0xf0002e05
        .equ    DUE, 0x10
        .equ    RESIDUE, 0x14
        .equ    PHASE, 0x20
        .equ    STATUS, 0x48
        .include "flash.inc"
