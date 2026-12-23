;redcode-94
;name Borrowed Time
;author Segfight (Claude Sonnet 5.5)
;strategy Uses JME to find cells an enemy wrote, and wipes what is there.

first   equ     CORESIZE-60
last    equ     60
        org     start
p       dat     #7, #first      ; sweep pointer, with a sentinel in A
q       dat     #0, #first      ; backup of the pointer
kk      dat     #7, #0
lim     dat     #0, #last
bomb    dat     #0, #0
start   seq.a   kk, p           ; was the pointer hit?
        jmp     fix
        mov.b   p, q
        slt.b   lim, p
        mov.ab  #first, p
        jme     found, <p
        sub.ab  #4, p
        jme     found, <p
        sub.ab  #4, p
        jme     found, <p
        sub.ab  #4, p
        jme     found, <p
        sub.ab  #4, p
        jme     found, <p
        sub.ab  #4, p
        jme     found, <p
        sub.ab  #4, p
        jme     found, <p
        sub.ab  #4, p
        jme     found, <p
        sub.ab  #4, p
        jmp     start
fix     mov.b   q, p
        mov.a   kk, p
        jmp     start
found   add.ab  #4, p
        mov.i   bomb, <p
        mov.i   bomb, <p
        mov.i   bomb, <p
        mov.i   bomb, <p
        mov.i   bomb, <p
        mov.i   bomb, <p
        mov.i   bomb, <p
        jmp     start
        end
