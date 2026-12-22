# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""mc_leaf's matched NMOS pair at the level that its parameters choose, so
that a sweep's variant changes what the pair asks for and not what its
layout, mc_leaf.stk, draws: at `moderate`, the same wiring among it."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

unit = dict(w = p().w, l = p().l, fingers = 1)
nmos("M1", "core", d = net("d1"), g = net("g"), s = net("s"), b = net("s"), **unit)
nmos("M2", "core", d = net("d2"), g = net("g"), s = net("s"), b = net("s"), **unit)

preset = {
    "minimal": minimal_match,
    "moderate": moderate_match,
    "precise": precise_match,
}[p().matching]
intents([symmetric(part("M1"), part("M2")), preset([part("M1"), part("M2")])])
