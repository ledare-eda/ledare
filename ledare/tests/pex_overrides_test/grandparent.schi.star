# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal layoutless grandparent placing one `parent`."""

ports([inout("d"), inp("g"), ground("s")])

instance("XP", child("parent"), d = net("d"), g = net("g"), s = net("s"))
