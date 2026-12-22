# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A keyword of `no_connect`, which takes none: the net's name is by
position."""

ports([inp("a"), out("b"), ground("vss")])
instance("XL", child("left"), a = net("a"), b = net("b"), vss = no_connect(name = "spare"))
