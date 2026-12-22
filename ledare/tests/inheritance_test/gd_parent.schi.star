# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent block placing one mirrored `gd_leaf` (`X1`) for Step 5 package-deck
guideline inheritance (`DMF.1_Metal4` on gf180mcuD)."""

ports([supply("vdd"), inout("d"), inp("g")])

instance("X1", child("leaf"), vdd = net("vdd"), d = net("d"), g = net("g"))
