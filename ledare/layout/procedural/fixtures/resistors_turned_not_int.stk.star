# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row of resistors whose turn is no int."""

def layout():
    resistors("divider", "R0 R1", tap = "down", turned = {part("R0"): "half"})
