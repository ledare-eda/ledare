# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A mirrored row whose halves differ, which the rows' crate refuses at
its word."""

def layout():
    row("pair", "M1 | M2 M0", sd = "up")
