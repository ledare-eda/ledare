# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An NMOS and a PMOS of gf180mcuD's 6 V devices (`thick_oxide`) at the
class's least finger width, 300 nm, each of two fingers whose sources,
at both its ends, are on its body (narrow_butted.stk)."""

ports([inp("gn"), inp("gp"), out("dn"), out("dp"), supply("vdd"), ground("vss")])

nmos("MN", "thick_oxide", d = net("dn"), g = net("gn"), s = net("vss"), b = net("vss"), w = 600, l = 700, fingers = 2)
pmos("MP", "thick_oxide", d = net("dp"), g = net("gp"), s = net("vdd"), b = net("vdd"), w = 600, l = 700, fingers = 2)
