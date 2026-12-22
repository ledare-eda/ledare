# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A child's port left out of its instance."""

ports([inp("a"), out("b"), ground("vss")])
instance("XL", child("left"), a = net("a"), b = net("b"))
