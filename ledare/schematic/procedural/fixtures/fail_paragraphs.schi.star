# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`fail` with a message of two paragraphs, which golden_test reads beside
fail_paragraphs_moved.schi.star's, the same at other places."""

def check(current):
    if current <= 0:
        fail("the reference current is %r A, and no current is.\n\nA bias needs one." % current)

check(value_in(p().reference_current, "A") - 1)
