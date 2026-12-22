# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Single diode-connected NMOS schematic for straight diode-strap midline authoring tests."""

ports([inp("ibias"), ground("vss")])

nmos("M1", "core", d = net("ibias"), g = net("ibias"), s = net("vss"), b = net("vss"), w = 2 * p().wn, l = p().l, fingers = 2)
