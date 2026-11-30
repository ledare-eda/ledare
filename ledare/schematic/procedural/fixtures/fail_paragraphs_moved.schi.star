# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""fail_paragraphs.schi.star's `fail` and its call at other lines and columns,
which golden_test reads beside it."""

def positive(current):
    return current > 0

def check(current):
    if True:
        if not positive(current):
            fail("the reference current is %r A, and no current is.\n\nA bias needs one." % current)

current = value_in(p().reference_current, "A") - 1
checked = check(current)
