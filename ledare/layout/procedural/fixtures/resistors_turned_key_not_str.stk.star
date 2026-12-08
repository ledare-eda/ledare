# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors whose dict has a key that is no unit's name."""

def layout():
    resistors("divider", "R0 R1", tap = "down", turned = {"R0": 180, 1: 180})
