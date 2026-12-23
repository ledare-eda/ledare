# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A device's terminal left out."""

ports([inp("a"), out("b"), ground("vss")])
nmos("M1", "core", d = net("b"), g = net("a"), s = net("vss"), w = 1000, l = 180)
