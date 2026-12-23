# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A rail taller than the placement's reach, 2^53 nm, which the rows'
crate refuses at its word."""

def layout():
    rail("ground", net("vss"), width = 90071992547409920)
