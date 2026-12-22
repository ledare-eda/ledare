# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's fixture of two rows' contacts joined on one via by a joint: two
NMOS, MA over MB, whose drains of `out` sink the current that a use drives
into it, their gates on `ga` and `gb`, two nets so that the post-layout
checks tell their fingers apart. Its layout, drains_reached.stk, puts each in
a row of its own, their sources and drains facing each other, so that the
two drains stand apart across, by their lengths, on one wire between the
rows."""

ports([inp("ga"), inp("gb"), inout("out"), ground("vss")])

nmos("MA", "core", d = net("out"), g = net("ga"), s = net("vss"), b = net("vss"), w = p().w, l = p().la)
nmos("MB", "core", d = net("out"), g = net("gb"), s = net("vss"), b = net("vss"), w = p().w, l = p().lb)
