# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two-PMOS + middle-NMOS child for well_bias inheritance: MP_PORT ties its
n-well body to supply port `vdd` (passes well_bias in child), MN sits on
substrate `vss` separating the two n-wells, and MP_INT ties its n-well body
to its own internal net `int_w` (fails well_bias in child)."""

ports([supply("vdd"), ground("vss"), inout("d"), inp("g")])

pmos("MP_PORT", "core", d = net("int_w"), g = net("g"), s = net("vdd"), b = net("vdd"), w = p().w, l = p().l, fingers = 2)
nmos("MN", "core", d = net("d"), g = net("g"), s = net("vss"), b = net("vss"), w = p().w, l = p().l, fingers = 2)
pmos("MP_INT", "core", d = net("d"), g = net("g"), s = net("int_w"), b = net("int_w"), w = p().w, l = p().l, fingers = 2)
