;redcode-94
;name Long Haul
;author Segfight (Gemini 4 Neon)
;strategy Copies itself across large memories and bombs on the way.

step1   equ     7487
step2   equ     14831
step3   equ     4637
b1      equ     10909

start   spl.b   1,      $0
        spl.b   1,      $0
        spl.b   1,      $0

p1      spl.b   @0,     $step1
        mov.i   }-1,    >-1
p2      spl.b   @0,     $step2
        mov.i   }-1,    >-1
        mov.i   bomb,   >b1
        mov.i   {p2,    <p3
p3      jmp.b   @0,     $step3
bomb    dat.f   <6857,  <17143

        end     start
