# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block drawn from its stick diagram, parent_drawn.stk, that places the
block drawn from its own diagram, `drawn`, in a row of cells: for testing
that the build draws a diagram that places blocks, its rows' step and its
drawing given the cells that the child's own actions drew, never drawing
the child again (ledare/layout/layout.bzl, `_stick_actions`). It names the
child's target as its child, so the build fills in its parameters from
that target's, as `placing`'s, whose parameters it shares. It has no
layout code of its own."""

ports([inout("d"), inp("g"), ground("s")])

instance("X1", child("drawn"), d = net("d"), g = net("g"), s = net("s"))
