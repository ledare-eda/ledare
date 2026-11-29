# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block without a layout, of which a variant that doesn't say so
(`has_layout = False`) fails to build, and which a parent with a layout can't
name as a child. No devices: two ports, which nothing in the module connects."""

ports([inp("a", no_connect = True), out("y", no_connect = True)])
