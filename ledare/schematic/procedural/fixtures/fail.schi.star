# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`fail`, where a generator raised `ValueError`, in a function of the
script's: its words and its callers."""

def check(current):
    if current <= 0:
        fail("the reference current is %r A, and no current is" % current)

check(value_in(p().reference_current, "A") - 1)
