# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A script-defined resistor block for testing undrawn children in the schematic view."""

ports([
    port_group("io", [inp("vin"), out("vout")]),
    ground("vss"),
])

symbol(box(
    left = ["vin"],
    right = ["vout"],
    bottom = ["vss"],
    size = (6, 4),
    label = "SCR",
))

resistor("R1", "poly_high", a = "vin", b = "vout", body = "vss", l = p().length)
