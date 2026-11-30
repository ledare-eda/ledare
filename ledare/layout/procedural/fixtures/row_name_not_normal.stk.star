# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A row's name that Python would read as another, `fix`: not in
Unicode's normal form NFKC, so no diagram's label."""

def layout():
    row("ﬁx", "M1 M2", sd = "up")
