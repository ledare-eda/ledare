# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`value_in` reads a quantity of `p()` in a unit, as a float, which `fail`
shows."""

fail("\n".join([
    "%r A" % value_in(p().reference_current, "A"),
    "%r uA" % value_in(p().reference_current, "uA"),
    "%r mA" % value_in(p().currents[0], "mA"),
    "supply %r" % p().supply,
]))
