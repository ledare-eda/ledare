# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent placing a child from another package alongside direct and aliased
references to the same child target in another repository."""

ports([inout("d1"), inout("d2"), inout("d3"), inp("g"), ground("s")])

instance("X1", child("aliased_ext"), d = net("d1"), g = net("g"), s = net("s"))
instance("X2", child("direct_ext"), d = net("d2"), g = net("g"), s = net("s"))
instance("X3", child("local_other_pkg"), d = net("d3"), g = net("g"), s = net("s"))
