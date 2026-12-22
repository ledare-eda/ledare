# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal layoutless parent placing `//blocks/buffer` as `XBUF`."""

ports([inp("a"), out("y"), supply("vdd"), ground("vss")])

instance("XBUF", child("buffer"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
