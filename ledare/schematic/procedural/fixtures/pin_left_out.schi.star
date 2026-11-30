# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A device's pin left out."""

ports([inp("a"), out("b"), ground("vss")])
nmos("M1", "core", d = "b", g = "a", s = "vss", w = 1000, l = 180)
