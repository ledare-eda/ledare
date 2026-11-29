# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The logic blocks' own figures for their devices' transients, in place of
those that hold DC, each with its reason (`LOGIC_TRANSIENT_FIGURES`;
decisions/verification.md, "A block may hold its devices' transients to a
figure of its own, ...").

It holds data and simple composition, as a .bzl file of blocks' values does
(decisions/blocks.md, "A .bzl file of blocks' values holds data and simple
composition, never sizing logic").
"""

load("//blocks:users.bzl", "USERS")

# Who may load it: the packages of //blocks:users.
visibility(USERS)

# The logic blocks' own figure for the transients of their core devices on
# each PDK, in place of the figures that hold them at DC, which the
# inverter, the buffer and inverter_x3 give (`transient_figures`), each the
# blocks' measured worst rounded up with a margin, as each reason says: on
# gf180mcuD 1.040 of the figure (inverter_x3's `MN: V_GS`) and 2.7 % of a
# 5 ns period past it (the inverter's and the buffer's `V_GD`), on sky130A
# 1.085 (the buffer's `X1:MN: V_GS`) and 3.5 % of a 2 ns period (the
# inverter's and the buffer's `V_GD`), with their inputs from copies of the
# gate that they drive. The forward bias isn't a quantity that it holds:
# each block lists the node that puts it past its figure in its exceptions
# file.
_LOGIC_DECIDED = "decisions/verification.md, \"A block may hold its devices' transients to a figure of its own, ...\""

LOGIC_TRANSIENT_FIGURES = {
    "gf180mcuD": {
        "core": {
            "duty": 0.05,
            "peak": 1.05,
            "why": "1.05 of GF180MCU's 3.63 V DC maximum for at most 5 % of each period is the logic blocks' measured worst rounded up with a margin: 1.04 of it, past it for at most 2.7 % of a period, at 1.1 of the supply alone, where the supply is the maximum itself, and at most 3.44 V at 3.3 V, with their inputs driven from copies of the gate that they drive; it is the block's judgment, not GF's figure, and no lifetime was computed: GF180MCU's design manual allows a gate past its DC maximum periodically, at a duty cycle that TDDB lifetime at that duty cycle sets and that it doesn't quantify (14.1.4.2), and asks that the voltage across a FET not exceed Vddmax \"for any significant amount of time\" (14.1.4.1), its words for V_DS, and the block takes these as within them (" + _LOGIC_DECIDED + ")",
        },
    },
    "sky130A": {
        "core": {
            "duty": 0.05,
            "peak": 1.1,
            "why": "1.10 of the 1.95 V where SKY130's models of its 1.8 V devices are valid, and of Ledare's rough estimate of their gate-to-body voltage at the same figure, for at most 5 % of each period is the logic blocks' measured worst rounded up with a margin: 1.085 of it, past it for at most 3.5 % of a period, at 1.083 of the supply, and at 1.8 V at most 1.009 of it for 0.41 % of a period, with their inputs driven from copies of the gate that they drive; it is the block's judgment, not SkyWater's figure, and no lifetime was computed: the models are used up to a tenth past their validated range, for at most a twentieth of each period, which the block takes as still giving results that mean something, where SkyWater gives no figure for a transient and no limit for these devices' life (" + _LOGIC_DECIDED + ")",
        },
    },
}
