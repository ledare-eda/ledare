# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two alike NMOS in parallel, MA and MB, in a subcell of the layout's
(turned.stk)."""

ports([inp("g"), inout("y"), ground("vss")])

for name in ("MA", "MB"):
    nmos(name, "core", d = net("y"), g = net("g"), s = net("vss"), b = net("vss"), w = 10 * p().l, l = p().l, fingers = 2)
