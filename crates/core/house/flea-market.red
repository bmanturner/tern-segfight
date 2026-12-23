;redcode-94
;name Flea Market
;author Segfight
;strategy Trades its worst cell for one of yours, every third cell, all round the memory.

goods   dat     #1, #1
stall   dat     #0, #-12

start   spl     $trade, <stall
trade   swp.i   $goods, <stall
        nop     <stall, <stall
        jmp     $trade
        end     start
