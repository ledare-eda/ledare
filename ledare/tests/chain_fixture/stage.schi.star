# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The stage of Ledare's shared chain fixture: two NMOS in one row, M1's
drain driving M2's gate by the stage's own net x, each `w` wide. Its layout
is its stick diagram, stage.stk: its input's pin an m3 column from M1's
gate down to its bottom edge, its output's one from M2's drain up to its
top edge, both a via's pad wide, and its ground the tap's rail from edge to
edge, leaving m4 open for a parent's tracks over it."""

ports([inp("a"), out("y"), ground("vss")])

nmos("M1", "core", d = "x", g = "a", s = "vss", b = "vss", w = p().w, l = p().l)
nmos("M2", "core", d = "y", g = "x", s = "vss", b = "vss", w = p().w, l = p().l)
