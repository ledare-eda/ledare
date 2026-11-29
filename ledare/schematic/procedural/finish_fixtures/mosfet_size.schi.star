# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A MOSFET that neither PDK's class takes: its finger too narrow for sky130A's, its length too short for gf180mcuD's."""

ports([inp("g"), inout("d"), ground("vss")])

nmos("M1", "core", d = "d", g = "g", s = "vss", b = "vss", w = 300, l = 150)
