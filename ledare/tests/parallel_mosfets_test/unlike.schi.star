# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three unlike NMOS in parallel: M2 is twice as wide as M1, and M3 twice as
long."""

ports([inp("g"), inout("y"), ground("vss")])

nmos("M1", "core", d = "y", g = "g", s = "vss", b = "vss", w = 14 * p().l, l = p().l, fingers = 2)
nmos("M2", "core", d = "y", g = "g", s = "vss", b = "vss", w = 28 * p().l, l = p().l, fingers = 2)
nmos("M3", "core", d = "y", g = "g", s = "vss", b = "vss", w = 14 * p().l, l = 2 * p().l, fingers = 2)
