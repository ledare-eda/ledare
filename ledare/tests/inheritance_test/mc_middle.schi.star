# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Middle level placing mc_leaf (X1) for 3-level matched_cuts worsening and
deck-reconciliation tests."""

ports([inout("d1"), inout("d2"), inp("g"), ground("s")])

instance("X1", child("leaf"), d1 = net("d1"), d2 = net("d2"), g = net("g"), s = net("s"))
