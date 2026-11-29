# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block whose spec reads its requirements: a measurement's declaration
takes a level from them, and a test a limit (required.bench,
required.spec). No devices: two ports, which nothing in the module
connects."""

ports([inp("a", no_connect = True), out("y", no_connect = True)])
