# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS of gf180mcuD's 6 V devices (`thick_oxide`), MN1, in a guard
ring of the substrate's taps, and two of its 3.3 V devices (`core`), MN2
above the ring and MN3 below it, in one frame (ring.stk)."""

ports([inp("a1"), inp("a2"), inp("a3"), out("y1"), out("y2"), out("y3"), ground("vss")])

nmos("MN1", "thick_oxide", d = "y1", g = "a1", s = "vss", b = "vss", w = 1000, l = 700)
nmos("MN2", "core", d = "y2", g = "a2", s = "vss", b = "vss", w = 1000, l = 280)
nmos("MN3", "core", d = "y3", g = "a3", s = "vss", b = "vss", w = 1000, l = 280)
