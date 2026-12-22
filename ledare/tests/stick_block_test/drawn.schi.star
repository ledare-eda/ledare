# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, drawn.stk, for testing the
framework's actions that draw a block's layout from its diagram
(ledare/layout/stick/diagram.py) as a block's BUILD reaches them
(`ledare_block(layout = "drawn.stk")`): one transistor of the width and the
fingers that its parameters give, its source tied to the bulk. It has no
layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = p().w, l = p().l, fingers = p().fingers)
