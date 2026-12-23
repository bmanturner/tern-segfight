;redcode-94
;name Night Watchman
;author Segfight
;strategy Bombs every fifth cell, and keeps a guard on the one instruction it cannot spare.

step    equ     5

bomb    dat     #0, #0
start   grd     $throw
        add.ab  #step, $throw
throw   mov.i   $bomb, @throw
        jmp     $start
        end     start
