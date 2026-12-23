# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A mirrored row of resistors that lays one of a pair across and not its mirror image."""

def layout():
    resistors("divider", "R0 | R1", tap = "down", turned = {part("R0"): 90})
