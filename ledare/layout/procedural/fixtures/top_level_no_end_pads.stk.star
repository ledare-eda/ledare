# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`no_end_pads` at the top level, which runs in `layout()`."""

no_end_pads(at = None, why = "none")

def layout():
    place_rows([rail("ground", net("vss"))])
