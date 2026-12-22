# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A diode of a class that neither PDK has, its call after a character that isn't ASCII on its line."""

ports([inout("a"), inout("c")])

noted = {"1 µm²": diode("D1", "ndiod", a = net("a"), c = net("c"), w = 1000, l = 1000)}
