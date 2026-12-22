# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single-finger wide NMOS leaf for contact_coverage inheritance: `cc_leaf_edit`
removes the interior contacts of drain `d`, leaving 2 end contacts with a wide
uncontacted diffusion span (> 0.305 um on gf180mcuD)."""

ports([ground("vss"), inout("d"), inp("g")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("vss"), b = net("vss"), w = p().w, l = p().l, fingers = 1)
