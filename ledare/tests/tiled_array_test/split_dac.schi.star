# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A DAC's bit split into two capacitors beside the bit below it: C6, nine
units from top to b6, and C7_0 and C7_2, nine each, in parallel from top to
b7, one precise group, as a SAR DAC's bit is drawn in two halves; and vss,
the substrate under them, which the layout ties by a tap row and no device
of the schematic joins (`no_connect`). Its layout, split_dac.stk.star, deals
the 27 units over three tiles of one row each, the three capacitors'
centroids and second moments alike."""

ports([
    inout("top"),
    inout("b6"),
    inout("b7"),
    ground("vss", no_connect = True),
])

unit = dict(l = p().unit_length, w = p().unit_width)
capacitor("C6", "mim", a = net("top"), b = net("b6"), multiplier = 9, **unit)
capacitor("C7_0", "mim", a = net("top"), b = net("b7"), multiplier = 9, **unit)
capacitor("C7_2", "mim", a = net("top"), b = net("b7"), multiplier = 9, **unit)

intents([precise_match([part("C6"), part("C7_0"), part("C7_2")])])
