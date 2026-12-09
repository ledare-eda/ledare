# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PMOS of gf180mcuD's 6 V devices (`thick_oxide`), MP1, and an NMOS of
its 3.3 V devices (`core`), MN2: a frame of the two, the substrate's taps
between them (taps_pmos.stk)."""

ports([inp("a1"), inp("a2"), out("y1"), out("y2"), supply("vdd"), ground("vss")])

pmos("MP1", "thick_oxide", d = "y1", g = "a1", s = "vdd", b = "vdd", w = 2000, l = 700)
nmos("MN2", "core", d = "y2", g = "a2", s = "vss", b = "vss", w = 1000, l = 280)
