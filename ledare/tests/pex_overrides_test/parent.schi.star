# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal layoutless parent placing one `child` transistor."""

ports([inout("d"), inp("g"), ground("s")])

instance("X1", child("child"), d = net("d"), g = net("g"), s = net("s"))
