# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""mc_leaf's matched NMOS pair at the level that its parameters choose, so
that a sweep's variant changes what the pair asks for and not what its
layout, mc_leaf.stk, draws: at `moderate`, the same wiring among it."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

unit = dict(w = p().w, l = p().l, fingers = 1)
nmos("M1", "core", d = "d1", g = "g", s = "s", b = "s", **unit)
nmos("M2", "core", d = "d2", g = "g", s = "s", b = "s", **unit)

preset = {
    "minimal": minimal_match,
    "moderate": moderate_match,
    "precise": precise_match,
}[p().matching]
intents([symmetric("M1", "M2"), preset(["M1", "M2"])])
