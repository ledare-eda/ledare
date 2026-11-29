# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gate that only a capacitor reaches, which floats."""

ports([inp("in"), out("out"), supply("vdd"), ground("vss")])

capacitor("C1", "mim", a = "in", b = "gate", w = 6000, l = 6000)
nmos("M1", "core", d = "out", g = "gate", s = "vss", b = "vss", w = 1000, l = 500)
pmos("M2", "core", d = "out", g = "gate", s = "vdd", b = "vdd", w = 2000, l = 500)
