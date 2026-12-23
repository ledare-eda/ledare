# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of MIM capacitors C1 (bn..top) and C2 (bp..top), two units
each, with parasitic symmetry, beside an unpaired MIM capacitor CB
(cb_a..cb_b) and a no-connect ground port vss. The Step 9 dual-axis fixture
(`subcell_mirror_y_both_axes_caps.stk.star`) draws C1 and C2 in a subcell
mirrored both left to right (`C1 | C2`, `C2 | C1`) and top to bottom
(`mirrored_fill()` + `images = [("upper", "lower")]`), verifying its parent
strip keeps both `axis_x` and `twice_axis_y`."""

ports([
    inout("top"),
    out("bn"),
    out("bp"),
    inout("cb_a"),
    inout("cb_b"),
    ground("vss", no_connect = True),
])

capacitor("C1", "mim", a = net("top"), b = net("bn"), multiplier = 2, w = 5000, l = 5000)
capacitor("C2", "mim", a = net("top"), b = net("bp"), multiplier = 2, w = 5000, l = 5000)
capacitor("CB", "mim", a = net("cb_a"), b = net("cb_b"), w = 5000, l = 5000)

intents([symmetric(part("C1"), part("C2")), parasitic_symmetry()])
