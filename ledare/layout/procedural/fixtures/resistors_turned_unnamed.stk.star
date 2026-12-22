# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors that turns a unit that it doesn't name."""

def layout():
    resistors("divider", "R0 R1", tap = "down", turned = [part("C0")])
