# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A size of the wrong type: a float, where a size is an int of nm."""

ports([inp("a"), out("b")])
capacitor("C1", "mim", a = net("a"), b = net("b"), w = 5000 * 1.5, l = 5000)
