# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An 8-bit binary-weighted MIM capacitor array with one capacitor a bit, C0 to
C7 of 1 to 128 units and a dummy LSB, CD, of one, 256 units of 5 um square on
gf180mcuD, their top plates on top and their bottom plates on b0 to b7 and
bd, one precise group; and vss, the substrate under them, which the layout
ties by a tap row and no device of the schematic joins (`no_connect`). Its
layout, tiled.stk.star, draws it in four tiles, each a subcell that draws
some units of each bit, the schematic one capacitor a bit whatever the
layout (parallel passives, step 3a)."""

ports([
    inout("top"),
    inout("b0"),
    inout("b1"),
    inout("b2"),
    inout("b3"),
    inout("b4"),
    inout("b5"),
    inout("b6"),
    inout("b7"),
    inout("bd"),
    ground("vss", no_connect = True),
])

unit = dict(l = p().unit_length, w = p().unit_width)
for k in range(8):
    capacitor("C%d" % k, "mim", a = net("top"), b = net("b%d" % k), multiplier = 1 << k, **unit)
capacitor("CD", "mim", a = net("top"), b = net("bd"), multiplier = 1, **unit)

intents([precise_match([part("C%d" % k) for k in range(8)] + [part("CD")])])
