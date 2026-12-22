# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of MIM capacitors C1 (outn..com) and C2 (outp..com), with
parasitic symmetry, beside an unpaired MIM capacitor CB (cb_a..cb_b) and a
no-connect ground port vss for a substrate tie in the unmirrored neighbour
frame. The Step 9 frame fill fixtures draw C1 and C2 in a mirror_y-only subcell
with no middle rail and no `|` (`subcell_mirror_y_caps.stk` and
`subcell_mirror_y_caps_script.stk.star`)."""

ports([
    inout("com"),
    out("outn"),
    out("outp"),
    inout("cb_a"),
    inout("cb_b"),
    ground("vss", no_connect = True),
])

capacitor("C1", "mim", a = net("outn"), b = net("com"), w = 5000, l = 5000)
capacitor("C2", "mim", a = net("outp"), b = net("com"), w = 5000, l = 5000)
capacitor("CB", "mim", a = net("cb_a"), b = net("cb_b"), w = 5000, l = 5000)

intents([symmetric(part("C1"), part("C2")), parasitic_symmetry()])
