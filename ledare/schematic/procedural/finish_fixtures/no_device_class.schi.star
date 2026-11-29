# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A MOSFET of a class that neither PDK has."""

ports([inp("g"), inout("d"), ground("vss")])

pmos("M1", "core_3v", d = "d", g = "g", s = "vss", b = "vss", w = 1000, l = 500)
