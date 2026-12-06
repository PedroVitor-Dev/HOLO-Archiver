// Original freestanding AArch64 program for the HOLO differential tests.
// x0: turns, x1: binary64 input bits. Return (bits((2 * x) * x) XOR score).
.text
.globl _start
_start:
    stp x29, x30, [sp, #-64]!
    add x29, sp, #0
    str x0, [sp, #24]
    str x1, [sp, #32]
    str xzr, [sp, #16]
loop:
    ldr x0, [sp, #24]
    cbz x0, finish
    bl tick
    ldr x2, [sp, #16]
    add x2, x2, x0
    str x2, [sp, #16]
    ldr x0, [sp, #24]
    subs x0, x0, #1
    str x0, [sp, #24]
    b.ne loop
finish:
    ldr d0, [sp, #32]
    fadd d1, d0, d0
    fmul d0, d1, d0
    fmov x0, d0
    ldr x1, [sp, #16]
    adr x9, adjust
    blr x9
    ldp x29, x30, [sp], #64
    ret
tick:
    add x0, x0, #7
    ret
.org 0x100
adjust:
    eor x0, x0, x1
    ret
