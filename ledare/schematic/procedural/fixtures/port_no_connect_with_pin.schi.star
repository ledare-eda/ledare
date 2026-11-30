# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A port `no_connect = True` that pins are on."""

ports([inp("a"), out("b"), ground("vss", no_connect = True)])
nmos("M1", "core", d = "b", g = "a", s = "a", b = "vss", w = 1000, l = 180)
nmos("M2", "core", d = "b", g = "a", s = "a", b = "vss", w = 1000, l = 180)
