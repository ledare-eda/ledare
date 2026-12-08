# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parent mixing its own narrow NMOS M_OWN with a placed leaf_cut X1 on the
same port nets d, g, s."""

ports([inout("d"), inp("g"), ground("s")])

instance("X1", child("leaf"), d = "d", g = "g", s = "s")
nmos("M_OWN", "core", d = "d", g = "g", s = "s", b = "s", w = p().w, l = p().l)
