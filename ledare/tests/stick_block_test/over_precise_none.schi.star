# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""over_precise's schematic over `precise_kept`, which keeps its own metal off
the pair so that the parent's `same_metal(..., coverage = "none")` holds:
used by `over_precise_none` and `over_precise_script_none`, whose `children`
dict names `:precise_kept` rather than `:precise`."""

ports([
    inout("d1"),
    inout("d2"),
    inp("g"),
    ground("s"),
    inout("a", no_connect = True),
    inout("n", no_connect = True),
])

instance("X1", child("precise"), d1 = net("d1"), d2 = net("d2"), g = net("g"), s = net("s"))
