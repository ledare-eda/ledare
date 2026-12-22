# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A part's name stated twice, the second time by a function's call."""

ports([inp("a"), out("b"), ground("vss")])

def unit(name):
    capacitor(name, "mim", a = net("a"), b = net("b"), w = 5000, l = 5000)

capacitor("C3", "mim", a = net("a"), b = net("vss"), w = 5000, l = 5000)
unit("C2")
unit("C3")
