# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single narrow NMOS leaf fixture with stated single cuts on d and s."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = p().w, l = p().l, fingers = p().fingers)
