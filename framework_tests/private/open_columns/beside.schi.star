# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two rows of three NMOS, each two rows' drains of one net joined by a column
of its own: the outer ones' drains stand apart across by the rows' lengths,
and the middle one's one drain in the lower row stands between its two in the
upper."""

ports([inp("gu"), inp("gl"), inout("a"), inout("b"), inout("c"), ground("vss")])

nmos("UA", "core", d = net("a"), g = net("gu"), s = net("vss"), b = net("vss"), w = p().w, l = p().upper)
nmos("UB", "core", d = net("b"), g = net("gu"), s = net("vss"), b = net("vss"), w = 4 * p().w, l = 500, fingers = 4)
nmos("UC", "core", d = net("c"), g = net("gu"), s = net("vss"), b = net("vss"), w = p().w, l = p().upper)
nmos("LA", "core", d = net("a"), g = net("gl"), s = net("vss"), b = net("vss"), w = p().w, l = p().lower)
nmos("LB", "core", d = net("b"), g = net("gl"), s = net("vss"), b = net("vss"), w = 2 * p().w, l = 500, fingers = 2)
nmos("LC", "core", d = net("c"), g = net("gl"), s = net("vss"), b = net("vss"), w = p().w, l = p().lower)
