# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of MIM capacitors, C1 and C2, drawn from rows of capacitor
units by pair_units.stk.star: their top plates on `top` and their bottom plates
on `bn` and `bp`, with `vss` for the substrate tie (`no_connect`), declaring
`symmetric(part("C1"), part("C2"))` and `parasitic_symmetry()`. Each capacitor's multiplier
is the count of places naming it across `p().upper` and `p().lower`. Where two
distinct rows each hold both capacitors, the pair also declares
`common_centroid([part("C1"), part("C2")])` so the matching test verifies their common
centroid."""

def _count(pattern, name):
    return len([w for w in pattern.split() if w == name])

upper = p().upper
lower = p().lower
m1 = _count(upper, "C1") + _count(lower, "C1")
m2 = _count(upper, "C2") + _count(lower, "C2")
m3 = _count(upper, "C3") + _count(lower, "C3")
m = max(m1, m2)

ports([inout("top"), inout("bn"), inout("bp"), ground("vss", no_connect = m3 == 0)])

capacitor(
    "C1",
    "mim",
    a = net("top"),
    b = net("bn"),
    w = p().unit_width,
    l = p().unit_length,
    multiplier = m,
)
capacitor(
    "C2",
    "mim",
    a = net("top"),
    b = net("bp"),
    w = p().unit_width,
    l = p().unit_length,
    multiplier = m,
)

if m3 > 0:
    capacitor(
        "C3",
        "mim",
        a = net("top"),
        b = net("vss"),
        w = p().unit_width,
        l = p().unit_length,
        multiplier = m3,
    )

ms = _count(upper, "CS") + _count(lower, "CS")
if ms > 0:
    capacitor(
        "CS",
        "mim",
        a = net("bn"),
        b = net("bp"),
        w = p().unit_width,
        l = p().unit_length,
        multiplier = ms,
    )

paired = [symmetric(part("C1"), part("C2")), parasitic_symmetry()]
if (
    lower and
    upper != lower and
    _count(upper, "C1") > 0 and
    _count(upper, "C2") > 0 and
    _count(lower, "C1") > 0 and
    _count(lower, "C2") > 0
):
    paired.append(common_centroid([part("C1"), part("C2")]))
intents(paired)
