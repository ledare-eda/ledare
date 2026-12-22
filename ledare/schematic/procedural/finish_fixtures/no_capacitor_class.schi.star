# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A capacitor of a class that neither PDK has."""

ports([inout("a"), inout("b")])

capacitor("C1", "mimm", a = net("a"), b = net("b"), w = 6000, l = 6000)
