# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal schematic for pdk_packages_test: two disconnected ports."""

ports([inp("a", no_connect = True), out("y", no_connect = True)])
