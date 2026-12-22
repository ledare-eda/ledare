# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""CA, a MIM capacitor of four units of 5 um square on gf180mcuD, from top to
ba; and vss, the substrate, which the layout ties by a tap row and no device
of the schematic joins (`no_connect`). Its layout, nested.stk.star, draws
one unit in each of four drawings: the block's own layout, a subcell, that
subcell's callee and a sibling (parallel passives, step 3a)."""

ports([
    inout("top"),
    inout("ba"),
    ground("vss", no_connect = True),
])

capacitor("CA", "mim", a = net("top"), b = net("ba"), multiplier = 4, l = p().unit_length, w = p().unit_width)
