# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`max_centre_distance` at the top level, which runs in `layout()`."""

max_centre_distance(None, None, None)

def layout():
    place_rows([rail("ground", net("vss"))])
