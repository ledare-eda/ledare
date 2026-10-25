"""What the SAR ADC that the capacitor array is for states about the blocks
around the array, per process, as values of their requirements.

Each block's BUILD file loads `SAR_ADC` and puts the values that its spec
checks into its `requirements` (ledare_block) on each of its processes,
so that the specs on both sides of each statement read the same number,
and one side can't change while the other keeps the old one; a process
that the budget lacks is a KeyError naming it:

    requirements = {
        process: {"max_width": SAR_ADC[process]["column_width"]}
        for process in _PARAMETERS_FILES
    },

It holds data only, as a .bzl file of blocks' values does: no sizing
logic (decisions/blocks.md, "A .bzl file of blocks' values holds data
and simple composition, never sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")

# Who may load it: the packages of //ic/blocks:users, which both take from
# users.bzl.
visibility(USERS)

# For each process, in the form of a requirements dict (a Length, a
# Capacitance):
#
# column_width: the width of the array's column. The comparator
# (ic/blocks/strongarm, ic/blocks/double_tail) stands on the array's top
# edge: the array joins its inputs at its bottom edge, and the SAR logic its
# outputs at the top (ic/blocks/strongarm, "Pins"). A fully differential DAC
# is two arrays, mirror images either side of the comparator's axis, their
# top plates under its inputs (ic/blocks/dac_comparator). On gf180mcuD the
# preamplifier (ic/blocks/preamp) stands between them; the resistor-load
# preamplifier (ic/blocks/resistor_preamp) is for the same place on
# sky130A. Their specs hold them to at most this width (their
# requirements' `max_width`), and the array's spec holds the array to at
# least this width (`min_width`), so that the array keeps the room that it
# gives them. It is the array's cell's width when it was set, 37.575 um on
# sky130A and 57.58 um on gf180mcuD (cdac_layout_golden.textproto). A
# change of the array that makes it narrower changes it, and so the room
# of the blocks above.
#
# stage_load: the load that the switched-capacitor stage in front of the
# converter drives: the array, which samples the stage's output, and the
# wiring between them. The stage's amplifier is the folded-cascode OTA
# (ic/blocks/folded_cascode) or its alternative, the two-stage Miller OTA
# (ic/blocks/miller_ota); each one's spec checks that the stage settles
# into this load (their requirements' `load`). The array's spec holds the
# array's capacitance, with its top plate's to vss, below it by the
# wiring's share (its `stage_load`).
SAR_ADC = {
    "gf180mcuD": {
        "column_width": {"um": 57.58},
        "stage_load": {"farads": 2e-12},
    },
    "sky130A": {
        "column_width": {"um": 37.575},
        "stage_load": {"farads": 1e-12},
    },
}
