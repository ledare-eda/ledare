# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two capacitors of two units each, 5 um wide and 8 um long, a precise group,
drawn from rows of capacitor units by a script, units.stk.star, every unit
turned a quarter: CA and CB, their top plates on top and their bottom plates on
ba and bb; and vss, the substrate under them, which the layout ties by a tap
row and no device of the schematic joins (`no_connect`). For testing that LVS,
comparing each capacitor's width and length swapped, and the matching test read
units turned a quarter (proposals/done/expressivity_gaps.md, "Turned units")."""

ports([inout("top"), inout("ba"), inout("bb"), ground("vss", no_connect = True)])

unit = dict(l = p().unit_length, multiplier = 2, w = p().unit_width)
for name, bottom in (("CA", "ba"), ("CB", "bb")):
    capacitor(name, "mim", a = net("top"), b = net(bottom), **unit)

intents([precise_match([part("CA"), part("CB")])])
