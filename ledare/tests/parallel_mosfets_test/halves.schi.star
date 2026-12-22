# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""One NMOS written as two alike in parallel, MA and MB, each other's images
under the circuit's symmetry, so that each stands on its side of a mirrored
frame."""

ports([inp("g"), inout("y"), ground("vss")])

for name in ("MA", "MB"):
    nmos(name, "core", d = "y", g = "g", s = "vss", b = "vss", w = 10 * p().l, l = p().l, fingers = 2)

intents([symmetric("MA", "MB")])
