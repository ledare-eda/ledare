# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal single-transistor block declared outside `//ledare:internal` to
verify the public visibility of `ledare_block`, `ledare_variant`,
`spec_of_data`, `descriptor_set`, block protos, built-in measurements, and
user CLI tools."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = p().w, l = p().l, fingers = p().fingers)
