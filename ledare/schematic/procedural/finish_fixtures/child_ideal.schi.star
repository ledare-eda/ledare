# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A testbench placed in a module, as no child of the build's is."""

ports([inout("a"), inout("b")])

instance("XB", child("testbench"), a = net("a"), b = net("b"))
