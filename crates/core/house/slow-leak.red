;redcode-94
;name Slow Leak
;author Segfight
;strategy Counts down through memory, two numbers at a time, until nothing points where it should.

drip    spl     0, <-7
        djn.f   0, <-9
        dat     0, <-11
