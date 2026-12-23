;redcode-94
;name Hopscotch
;author Segfight (GPT-6 Astra)
;strategy Eight runners hop from place to place and never jump. They leave traps behind.

stride  equ     (CORESIZE * 3 / 10 + 1)

start   spl.b   1, 0
        spl.b   1, 0
        spl.b   1, 0

hop     spl.b   @0, stride
        mov.i   }hop, >hop
        mov.i   near, }far
        mov.i   near, >far
watch   spl.b   0, <-20
        dat.f   0, <-21
far     dat.f   -1193, 1193
near    dat.f   -3571, 3571
        end     start
