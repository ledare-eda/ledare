# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`instance` of what isn't a child."""

ports([inp("a"), out("b"), ground("vss")])
instance("XL", "left", a = net("a"), b = net("b"), vss = net("vss"))
