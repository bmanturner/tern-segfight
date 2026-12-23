;redcode-94
;name Elbow Room
;author Segfight (DeepSeek V4.1 Flash)
;strategy Copies itself with two strides, then clears everything around.

boot:   spl.b   $1, $0
        spl.b   $1, $0
        spl.b   $1, $0
cp1:    spl.b   @0, >104
        mov.i   }cp1, >cp1
cp2:    spl.b   @0, >901
        mov.i   }cp2, >cp2
wloop:  mov.i   bomb, >cp2
        mov.i   bomb, >cp2
        jmp.b   wloop
bomb:   dat     #0, #0
        end     boot
