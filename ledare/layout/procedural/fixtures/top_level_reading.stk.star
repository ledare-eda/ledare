# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The reading words at the top level, whose values the program draws by:
the PDK's name, a rule, the schematic's pair of outp and the parameters,
`p()` and `value_in`. `fail` shows them."""

PDK = pdk()
GRID = rules().grid
OUTPUTS = matched_nets(net("outp"))
DUMMIES = int(value_in(p().current, "uA")) // 10

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down", dummies = DUMMIES),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        rail("ground", net("vss")),
    ])
    fail("%s, grid %d, %s and %s, %d dummies" % (PDK, GRID, OUTPUTS.a, OUTPUTS.b, DUMMIES))
