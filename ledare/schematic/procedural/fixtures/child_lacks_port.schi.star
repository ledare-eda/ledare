# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A connection of a port that the child lacks."""

ports([inp("a"), out("b"), ground("vss")])
instance("XL", child("left"), a = net("a"), b = net("b"), vss = net("vss"), topp = net("a"))
