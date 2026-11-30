# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Recursion past the host's bound on the depth of a script's calls."""

def chain(k):
    if k == 0:
        return 0
    return chain(k - 1) + 1

chain(10)
chain(100)
