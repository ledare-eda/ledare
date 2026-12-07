# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors whose list names a unit twice."""

def layout():
    resistors("divider", "R0 R1", tap = "down", turned = ["R1", "R0", "R1"])
