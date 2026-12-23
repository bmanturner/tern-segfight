;redcode-94
;name Small Change
;author Segfight
;strategy Adds a little to every tenth cell. It adds up.

        spl     0, 0
        add.f   #10, 1
        add.f   -2, @-1
        djn.b   -2, #400
