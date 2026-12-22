# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Mixed child-plus-device schematic splitting two-finger `MN` across two rows."""

ports([inp("al"), out("yl"), out("yr"), supply("vdd"), ground("vss")])

instance("XL", child("buf"), a = net("al"), y = net("yl"), vdd = net("vdd"), vss = net("vss"))
pmos("MP", "core", d = net("yr"), g = net("yl"), s = net("vdd"), b = net("vdd"), w = p().buf.inv.wp, l = p().buf.inv.l, fingers = 1)
nmos("MN", "core", d = net("yr"), g = net("yl"), s = net("vss"), b = net("vss"), w = 2 * p().buf.inv.wn, l = p().buf.inv.l, fingers = 2)
