# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Two children that hold different modules of one name, as the build's never do."""

ports([inp("a"), out("b"), ground("vss")])

instance("XL", child("left"), a = "a", b = "b", vss = "vss")
instance("XT", child("twin"), a = "a", b = "b", vss = "vss")
