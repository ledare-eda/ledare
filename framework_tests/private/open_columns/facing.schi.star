# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Three rows of an NMOS each, whose drains of `out` the upper two face each
other with across one wire between them, and the third joins by a column."""

ports([inp("gu"), inp("gl"), inp("gf"), inout("out"), ground("vss")])

nmos("UA", "core", d = net("out"), g = net("gu"), s = net("vss"), b = net("vss"), w = p().w, l = p().upper)
nmos("LA", "core", d = net("out"), g = net("gl"), s = net("vss"), b = net("vss"), w = p().lower_fingers * p().w, l = p().lower, fingers = p().lower_fingers)
nmos("FA", "core", d = net("out"), g = net("gf"), s = net("vss"), b = net("vss"), w = p().far_fingers * p().w, l = p().far, fingers = p().far_fingers)
