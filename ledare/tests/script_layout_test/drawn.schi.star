# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its procedural layout, drawn.stk.star, for testing
the framework's actions that draw a block's layout from its script
(ledare/layout/procedural/script_layout.py, the drawing step's script mode,
and ledare/layout/drawers/script_drawer.py, `ScriptLayout`) as a block's
BUILD reaches them (`ledare_block(layout = "drawn.stk.star")`): a matched
pair of transistors of the size that its parameters give, M1 and M2,
symmetric, each its own gate and drain, their sources tied to the bulk. It
has no layout code of its own."""

ports([inp("inp"), inp("inn"), inout("outp"), inout("outn"), ground("vss")])

unit = dict(w = p().w, l = p().l, fingers = p().fingers)
nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("vss"), b = net("vss"), **unit)
nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("vss"), b = net("vss"), **unit)

intents([symmetric(part("M1"), part("M2")), minimal_match([part("M1"), part("M2")])])
