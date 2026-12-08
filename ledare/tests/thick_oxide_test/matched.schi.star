# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A matched pair of gf180mcuD's 6 V NMOS (`thick_oxide`) on one gate,
interdigitated (matched.stk)."""

ports([inp("g"), out("a"), out("b"), ground("vss")])

nmos("MA", "thick_oxide", d = "a", g = "g", s = "vss", b = "vss", w = 2000, l = 700, fingers = 2)
nmos("MB", "thick_oxide", d = "b", g = "g", s = "vss", b = "vss", w = 2000, l = 700, fingers = 2)

intents([minimal_match(["MA", "MB"])])
