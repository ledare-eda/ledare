# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A keyword that the word doesn't take."""

ports([inp("a"), out("b")])
capacitor("C1", "mim", a = net("a"), b = net("b"), c = "a", w = 5000, l = 5000)
