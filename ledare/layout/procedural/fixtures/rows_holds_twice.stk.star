# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A list of rows that holds one row twice."""

def layout():
    pair = row("pair", "M1 M2", sd = "up")
    place_rows([pair, pair])
