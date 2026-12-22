# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Both kinds of size: `size` and `w`."""

ports([inp("a"), out("b"), ground("vss")])
nmos("M1", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), size = p().header, w = 1000)
