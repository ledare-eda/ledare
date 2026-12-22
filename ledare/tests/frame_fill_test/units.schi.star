# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two symmetric pairs of MIM capacitors of one unit each, 5 um square, C1
and C2 and C3 and C4: each pair's top plates on its own `top` net and its
bottom plates on its own `bn` and `bp`, with `vss` for the substrate ties,
which no device's terminal takes, their parasitics mirrored, each pair as
capacitor_units_test's pair_units.schi.star states `pair_imaged_single`'s.
The frame fill fixture's script draws each pair in a frame of its own,
mirrored top to bottom about the axis that its frame names (axis.stk.star)."""

ports([
    inout("top_a"),
    inout("bn_a"),
    inout("bp_a"),
    inout("top_b"),
    inout("bn_b"),
    inout("bp_b"),
    ground("vss", no_connect = True),
])

capacitor("C1", "mim", a = net("top_a"), b = net("bn_a"), w = 5000, l = 5000)
capacitor("C2", "mim", a = net("top_a"), b = net("bp_a"), w = 5000, l = 5000)
capacitor("C3", "mim", a = net("top_b"), b = net("bn_b"), w = 5000, l = 5000)
capacitor("C4", "mim", a = net("top_b"), b = net("bp_b"), w = 5000, l = 5000)

intents([symmetric(part("C1"), part("C2")), symmetric(part("C3"), part("C4")), parasitic_symmetry()])
