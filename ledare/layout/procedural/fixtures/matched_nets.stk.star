# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic's pair of outp, which `fail` shows."""

outputs = matched_nets(net("outp"))

def layout():
    fail("%s and %s, capacitance %s, resistance %s" % (
        outputs.a,
        outputs.b,
        outputs.capacitance,
        outputs.resistance,
    ))
