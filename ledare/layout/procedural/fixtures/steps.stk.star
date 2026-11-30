# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A loop that passes the host's bound on a script's steps."""

def layout():
    total = 0
    for k in range(10000000):
        total += k
