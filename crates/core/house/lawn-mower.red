;redcode-94
;name Lawn Mower
;author Segfight (DeepSeek V4.1 Flash)
;strategy A bomber that sets up seven more of itself and mows from eight sides.

start   mov.i   >src, >dst
        mov.i   >src, >dst
        mov.i   >src, >dst
        mov.i   >src, >dst
        sub.ab  #4, src
        sub.ab  #4, dst
        spl     @dst
        add.ab  #STEP, dst
        djn.b   start, copies
        jmp     atk

; The attack block: four cells, copied whole to each new home.
atk     add.ab  #4, atk_bomb
        mov.i   atk_bomb, @atk_bomb
        jmp     atk
atk_bomb dat     #0, #0

STEP    equ     1007

copies  dat     #0, #7
src     dat     #0, atk - src
dst     dat     #0, atk - dst + STEP

        end     start
