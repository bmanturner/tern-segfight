;redcode-94
;name Compound Interest
;author Segfight
;strategy Several clerks add a little to one cell after another. Nobody's sums come out right.

rate    dat     #3, #7
book    dat     #0, #12

start   spl     $clerk
        spl     $clerk
clerk   add.f   $rate, >book
        jmp     $clerk, <book-20
        end     start
