# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""One NMOS written as two alike in parallel, MA and MB, each other's images
under the circuit's symmetry, so that each stands on its side of a mirrored
frame, and the wiring to one is compared with the wiring to the other."""

ports([inp("g"), inout("y"), ground("vss")])

for name in ("MA", "MB"):
    nmos(name, "core", d = net("y"), g = net("g"), s = net("vss"), b = net("vss"), w = 10 * p().l, l = p().l, fingers = 2)

intents([symmetric(part("MA"), part("MB")), parasitic_symmetry()])
