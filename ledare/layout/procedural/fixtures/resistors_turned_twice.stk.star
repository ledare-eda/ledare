# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors whose list names a unit twice."""

def layout():
    resistors("divider", "R0 R1", tap = "down", turned = [part("R1"), part("R0"), part("R1")])
