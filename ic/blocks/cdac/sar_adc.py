"""What the SAR ADC that the capacitor array is for states about the blocks
around the array. The specs on both sides of each statement read it here,
so that one side can't change while the other keeps the old number."""

from __future__ import annotations

# The width of the array's column, in meters. The comparator
# (ic/blocks/strongarm, ic/blocks/double_tail) stands on the array's top
# edge: the array joins its inputs at its bottom edge, and the SAR logic its
# outputs at the top (ic/blocks/strongarm, "Pins"). A fully differential DAC
# is two arrays, mirror images either side of the comparator's axis, their
# top plates under its inputs (ic/blocks/dac_comparator). On gf180mcuD the
# preamplifier (ic/blocks/preamp) stands between them. Their specs hold
# them to at most this width, and the array's spec holds the array to at
# least this width, so that the array keeps the room that it gives them.
# It is the array's cell's width when it was set, 37.575 um on sky130A and
# 57.58 um on gf180mcuD (cdac_layout_golden.textproto). A change of the
# array that makes it narrower changes it, and so the room of the blocks
# above.
COLUMN_WIDTH_M = {"sky130A": 37.575e-6, "gf180mcuD": 57.58e-6}

# The load that the switched-capacitor stage in front of the converter
# drives, in farads: the array, which samples the stage's output, and the
# wiring between them. The stage's amplifier is the folded-cascode OTA
# (ic/blocks/folded_cascode) or its alternative, the two-stage Miller OTA
# (ic/blocks/miller_ota); each one's spec checks that the stage settles
# into this load. The array's spec holds the array's capacitance, with its
# top plate's to vss, below it by the wiring's share.
STAGE_LOAD_FARADS = {"sky130A": 1e-12, "gf180mcuD": 2e-12}
