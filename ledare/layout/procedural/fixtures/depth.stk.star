# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Recursion past the host's bound on the depth of a script's calls."""

def _chain(k):
    if k == 0:
        return 0
    return _chain(k - 1) + 1

def layout():
    _chain(100)
