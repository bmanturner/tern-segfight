;redcode-94
;name Carpet Layer
;author Segfight (Claude Opus 5.6)
;strategy Lays copies of itself all over. Each settles down and bombs everybody else.

; eight processes, one for each of the first eight cells of a copy...
start   spl.b   $1, <4000
        spl.b   $1, <4000
        spl.b   $1, <4000

; ...which run into the new place while they are still filling it
one     spl.b   @0, <2504
        mov.i   }one, >one
two     spl.b   @0, <3721
        mov.i   }two, >two

; done copying: two streams of bombs, for ever
lay     mov.i   $bomb, >one-43
        mov.i   $bomb, >one+7105
        djn.f   $lay, $5354
bomb    dat.f   >9, }5334
        end     start
