# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A core PMOS of gf180mcuD's (MP4); a frame of a thick-oxide NMOS (MN1)
above a core PMOS of four fingers (MP2); and a thick-oxide PMOS (MP3): each
in a frame of its own, on one supply (side_by_side.stk)."""

ports([inp("a1"), inp("a2"), inp("a3"), inp("a4"), out("y1"), out("y2"), out("y3"), out("y4"), supply("vdd"), ground("vss")])

nmos("MN1", "thick_oxide", d = "y1", g = "a1", s = "vss", b = "vss", w = 1000, l = 700)
pmos("MP2", "core", d = "y2", g = "a2", s = "vdd", b = "vdd", w = 4000, l = 280, fingers = 4)
pmos("MP3", "thick_oxide", d = "y3", g = "a3", s = "vdd", b = "vdd", w = 2000, l = 700)
pmos("MP4", "core", d = "y4", g = "a4", s = "vdd", b = "vdd", w = 2000, l = 280)
