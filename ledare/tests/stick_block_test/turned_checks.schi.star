# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, turned_checks.stk, that puts the
sign-off checks that read placed blocks' geometry under children turned a
quarter: `matched`, a matched pair, turned 90, its group's gates running
across in the parent, which the matching test reads where it stands; M5, a
transistor of its own whose source is on a net of its own, `n`, off its
body, between two turned children whose taps are its nearest, which the
source taps' check measures; `drawn_opened` turned 90 below it; and M6, a
transistor of its own in a guard ring right below that child, whose sides'
room the guard rings' check reads among the child's turned shapes. It
names its children's targets, so the build fills in their parameters from
those targets'. It has no layout code of its own."""

ports([
    inout("d"),
    inout("d1"),
    inout("d2"),
    inout("n"),
    inp("g"),
    ground("s"),
])

instance("XM", child("matched"), d1 = "d1", d2 = "d2", g = "g", s = "s")
instance("XT", child("drawn"), d = "d", g = "g", s = "s")

unit = dict(w = p().w, l = p().l)
nmos("M5", "core", d = "d", g = "g", s = "n", b = "s", **unit)
nmos("M6", "core", d = "d", g = "g", s = "s", b = "s", **unit)
