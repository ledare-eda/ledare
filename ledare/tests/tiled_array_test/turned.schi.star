# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""MIM capacitors whose units stand turned in tiles, subcells that draw some
of their units, on gf180mcuD (parallel passives, step 3a): CL, two units 5 um
wide and 8 um long, a quarter turned in one tile and three quarters in
another; CS, four units of 5 um square, one in each of four tiles at the
four turns; CQ, two units 5 by 8 um, a quarter turned in each of two tiles;
CU, one unit 5 by 8 um, upright in a subcell that a wrapper places a quarter
turned; and CN, one unit 5 by 8 um, a quarter turned in a subcell that a
wrapper places a quarter turned. Each its own top and bottom
plates' nets, and vss, the substrate, which the layout ties by a tap row and
no device of the schematic joins (`no_connect`)."""

ports([
    inout("top_l"),
    inout("bl"),
    inout("top_s"),
    inout("bs"),
    inout("top_q"),
    inout("bq"),
    inout("top_u"),
    inout("bu"),
    inout("top_n"),
    inout("bn"),
    ground("vss", no_connect = True),
])

square = p().unit_width
for name, top, bottom, length, units in (
    ("CL", "top_l", "bl", p().unit_length, 2),
    ("CS", "top_s", "bs", square, 4),
    ("CQ", "top_q", "bq", p().unit_length, 2),
    ("CU", "top_u", "bu", p().unit_length, 1),
    ("CN", "top_n", "bn", p().unit_length, 1),
):
    capacitor(name, "mim", a = net(top), b = net(bottom), multiplier = units, w = square, l = length)
