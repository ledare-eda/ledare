# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent placing leaf_cut twice (X1 on d1, X2 on d2) sharing g and s."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

instance("X1", child("leaf"), d = "d1", g = "g", s = "s")
instance("X2", child("leaf"), d = "d2", g = "g", s = "s")
