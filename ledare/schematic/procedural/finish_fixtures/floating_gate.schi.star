# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A gate that only a capacitor reaches, which floats."""

ports([inp("in"), out("out"), supply("vdd"), ground("vss")])

capacitor("C1", "mim", a = net("in"), b = net("gate"), w = 6000, l = 6000)
nmos("M1", "core", d = net("out"), g = net("gate"), s = net("vss"), b = net("vss"), w = 1000, l = 500)
pmos("M2", "core", d = net("out"), g = net("gate"), s = net("vdd"), b = net("vdd"), w = 2000, l = 500)
