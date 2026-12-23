# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A connection that is neither a net's name nor `no_connect()`: None, as a missed
`dict.get` gives."""

nets = {"d": net("b"), "g": net("a")}
ports([inp("a"), out("b"), ground("vss")])
nmos("M1", "core", d = nets.get("d"), g = nets.get("g"), s = net("vss"), b = nets.get("b"), w = 1000, l = 180)
