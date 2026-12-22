# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A number beyond the 32 bits of its field."""

ports([inp("a"), out("b")])
capacitor("C1", "mim", a = net("a"), b = net("b"), w = 5000, l = 5000, multiplier = 1 << 32)
