# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A port `no_connect = True` that connections are on."""

ports([inp("a"), out("b"), ground("vss", no_connect = True)])
nmos("M1", "core", d = net("b"), g = net("a"), s = net("a"), b = net("vss"), w = 1000, l = 180)
nmos("M2", "core", d = net("b"), g = net("a"), s = net("a"), b = net("vss"), w = 1000, l = 180)
