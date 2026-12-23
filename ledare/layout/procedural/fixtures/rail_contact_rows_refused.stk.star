# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A tap of no row of contacts, which the rows' crate refuses at its
word."""

def layout():
    rail("ground", net("vss"), contact_rows = 0)
