# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Mixed child-plus-device schematic with internal net `yl` driving `MP` and `MN`."""

ports([inp("al"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("buf"), a = "al", y = "yl", vdd = "vdd", vss = "vss")
pmos("MP", "core", d = "yr", g = "yl", s = "vdd", b = "vdd", w = p().buf.inv.wp, l = p().buf.inv.l, fingers = 1)
nmos("MN", "core", d = "yr", g = "yl", s = "vss", b = "vss", w = p().buf.inv.wn, l = p().buf.inv.l, fingers = 1)
