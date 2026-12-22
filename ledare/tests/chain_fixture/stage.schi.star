# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The stage of Ledare's shared chain fixture: two NMOS in one row, M1's
drain driving M2's gate by the stage's own net x, each `w` wide. Its layout
is its stick diagram, stage.stk: its input's pin an m3 column from M1's
gate down to its bottom edge, its output's one from M2's drain up to its
top edge, both a via's pad wide, and its ground the tap's rail from edge to
edge, under a parent's tracks over it on m4."""

ports([inp("a"), out("y"), ground("vss")])

nmos("M1", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = p().w, l = p().l)
nmos("M2", "core", d = net("y"), g = net("x"), s = net("vss"), b = net("vss"), w = p().w, l = p().l)
