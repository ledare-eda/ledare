# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A word that declares, called at the top level with too few arguments: the
host refuses it before its arguments bind, naming `layout()`, not their
arity."""

row("pair")

def layout():
    pass
