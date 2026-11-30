# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A statement's word called directly at the top level, which the host
refuses at its call, naming `layout()`."""

leave_open("m3", why = "a parent joins its pins from m4")

def layout():
    pass
