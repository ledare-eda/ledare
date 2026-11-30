# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A via's one cut, which a script's block states in its parameters."""

def layout():
    via("v", bottom = "m1", top = "m2", cuts = "one")
