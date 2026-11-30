# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A routing word called directly at the top level, which the host refuses
at its call, naming `layout()`."""

ground = junction("ground", layer = "m2")

def layout():
    pass
