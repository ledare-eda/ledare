# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""What the SAR ADC that the capacitor array is for states about the blocks
around the array, per process, as values of their requirements.

It holds the budgets that one block gives another, such as the column
width that the array gives the comparator, and what the converter states
about each role that two or more blocks fill: the comparator (the
StrongARM, or its alternative, the double tail), the preamplifier in front
of it (one on gf180mcuD, the resistor-load one on sky130A) and the
switched-capacitor stage's amplifier (the folded cascode, or its
alternative, the Miller OTA). It states each on every process, also where
one block alone fills the role, so that the blocks of a role can't drift
apart. What a block chooses itself, such as its costs and its regression
guards, is in its own requirement files.

Each block's BUILD file loads `SAR_ADC` and gives the values that its spec
checks to its requirements on each of its processes, through a
`ledare_values` (ledare/values.bzl) over its requirement files, so that
every spec that a statement concerns reads the same number, and one can't
change while another keeps the old one. A process that the budget lacks is
a KeyError naming it:

    ledare_values(
        name = "values_strongarm_requirements",
        files = _REQUIREMENTS_FILES,
        kind = "requirements",
        message = "blocks.strongarm.StrongArmRequirements",
        values = {
            process: json.encode({"max_width": SAR_ADC[process]["column_width"]})
            for process in _PARAMETERS_FILES
        },
        deps = [":strongarm_proto"],
    )

It holds data only, as a .bzl file of blocks' values does: no sizing
logic (decisions/blocks.md, "A .bzl file of blocks' values holds data
and simple composition, never sizing logic").
"""

load("//blocks:users.bzl", "USERS")

# Who may load it: the packages of //blocks:users, which both take from
# users.bzl.
visibility(USERS)

# For each process, in the form of a requirements dict: each figure a
# ledare.Quantity's dict, `{"unit": "F", "value": 2e-12}`, a fraction's in
# `1`, and a count, the converter's bits, an integer.
#
# Between the blocks:
#
# column_width: the width of the array's column. The comparator
# (blocks/strongarm, blocks/double_tail) stands on the array's top
# edge: the array joins its inputs at its bottom edge, and the SAR logic its
# outputs at the top (blocks/strongarm, "Pins"). A fully differential DAC
# is two arrays, mirror images either side of the comparator's axis, their
# top plates under its inputs (blocks/dac_comparator). On gf180mcuD the
# preamplifier (blocks/preamp) stands between them; the resistor-load
# preamplifier (blocks/resistor_preamp) is for the same place on
# sky130A. Their specs hold them to at most this width (their
# requirements' `max_width`), and the array's spec holds the array to at
# least this width (`min_width`), so that the array keeps the room that it
# gives them. It is the array's cell's width when it was set, 37.575 um on
# sky130A and 57.58 um on gf180mcuD (cdac_layout_golden.txtpb). A
# change of the array that makes it narrower changes it, and so the room
# of the blocks above.
#
# stage_load: the load that the switched-capacitor stage in front of the
# converter drives: the array, which samples the stage's output, and the
# wiring between them. The stage's amplifier is the folded-cascode OTA
# (blocks/folded_cascode) or its alternative, the two-stage Miller OTA
# (blocks/miller_ota); each one's spec checks that the stage settles
# into this load (their requirements' `load`). The array's spec holds the
# array's capacitance, with its top plate's to vss, below it by the
# wiring's share (its `stage_load`).
#
# The comparator, whose clock and smallest input the preamplifier takes
# too:
#
# comparator_clock_period: the comparator's clock, on which it compares the
# DAC's top plates once per bit, resetting while the clock is low and
# deciding while it is high (blocks/strongarm, "Spec"). The comparators
# decide on it, and the preamplifiers settle in half of it, while the
# comparator resets, and recover from a large input within half of it (their
# requirements' `clock_period`). The original SKY130 2 ns period did not
# fully reset the internal StrongARM nodes in simulations with the paired
# Magic/PDK update.
# The user authorized performance relaxation on 2026-11-18: 3 ns gives reset
# and near-threshold decisions margin without adding reset-device loading.
# Ten cycles take 30 ns of the 50 ns conversion phase, so the nominal 10 MS/s
# target need not change. This remains a provisional allocation: neither
# complete ADC timing nor the DAC-comparator composition is qualified.
# GF180MCU retains its original 5 ns period. The inverter's requirement
# files and the buffer's BUILD file copy the period as the
# rate at which their activities cycle (`rate`), which a requirement file
# can't load from here; blocks/buffer:rate_test fails where a copy
# disagrees.
#
# comparator_decision_time: the longest that the comparator may take to
# decide comparator_smallest_input, from the clock's rising edge until its
# outputs are half the supply apart: 750 ps of the 1.5 ns evaluation phase
# on sky130A, revised with the period on 2026-11-18, and 1.5 ns of the 2.5 ns
# phase on gf180mcuD. This leaves 750 ps and 1 ns for the SAR logic to latch
# the decision before reset. The SKY130 allocation replaces the former
# 500 ps decision / 500 ps logic split; it does not qualify ADC timing
# (the comparators' `max_decision_time`).
#
# comparator_smallest_input: the smallest input that the SAR needs
# resolved. With a 5-bit DAC whose full scale is the supply, it is about a
# tenth of the LSB on sky130A (56 mV) and a twentieth on gf180mcuD
# (103 mV). The comparators decide it within comparator_decision_time, and
# after a large input of the other sign the preamplifiers' outputs differ
# by at least as much at the comparator's next decision (their
# requirements' `smallest_input`). It is set against the 5-bit array that
# the converter has so far, not against converter_bits: an array of more
# bits, whose LSB is smaller, needs it revisited.
#
# comparator_load: the load on each of the comparator's outputs, the SAR
# logic's input (the comparators' `load`). Its origin isn't recorded: it
# has been this since the StrongARM was added, as its bench's default.
#
# comparator_dac_capacitance: the capacitance of the DAC's top plate that
# each of the comparator's inputs is: the capacitor array of blocks/cdac,
# 5 bits (32 units) of 20 fF units on sky130A and of 54.5 fF units on
# gf180mcuD, as its schematic has them. It turns the comparator's kickback
# into a voltage, which the double tail's spec bounds (its
# `dac_capacitance`); the StrongARM's bench drives its inputs from ideal
# sources.
#
# comparator_offset_3sigma, comparator_mean_offset: the most 3-sigma
# offset of the comparator from mismatch, and the most mean offset over
# its Monte Carlo samples, on the difference between its inputs where it
# decides (the comparators' `max_offset_3sigma` and `max_mean_offset`). An
# offset shifts every code of the ADC alike, and 30 mV is about half an
# LSB on sky130A. The origin of the 5 mV isn't recorded: it has been this
# since the StrongARM was added, as a constant of its spec. The
# preamplifiers take the 3-sigma one too (their `comparator_offset_3sigma`),
# a share of which is theirs.
#
# The preamplifier in front of the comparator, whose limits follow from the
# comparator's (blocks/preamp, "Spec"; blocks/resistor_preamp,
# "Specification"):
#
# preamplifier_load: the load on each output: the comparator's input, with
# room for the wiring between the two. Its input is the gate of an input
# transistor, whose capacitance is largest while it evaluates, W L Cox and
# the overlaps: 12 x 0.5 um on gf180mcuD, 29 fF, and 16 x 0.3 um on
# sky130A, 41 fF (measured by AC analysis of the StrongARM's schematic with
# its clock high, at tt and 27 C; with it low, 9 and 15 fF) (the
# preamplifiers' `load`).
#
# preamplifier_min_gain: the gain divides the comparator's offset and
# noise, referred to the preamplifier's input. The StrongARM's offset grows
# with its inputs' common mode: its spec limits it to 30 mV at half the
# supply, and on gf180mcuD it is 36 mV at 0.72 of the supply, the top of the
# preamplifier's outputs' common mode there. With at least 10 dB and the
# preamplifier's offset limit, the two together are then at most 19 mV,
# against the StrongARM's 36 mV alone (the preamplifiers' `min_gain`).
#
# preamplifier_min_output_common_mode_per_supply,
# preamplifier_max_output_common_mode_per_supply: the outputs' common mode,
# as fractions of the supply: the comparator's input range, which the
# StrongARM's spec checks from 0.5 to 0.8 of the supply (the preamplifiers'
# `min_output_common_mode_per_supply` and
# `max_output_common_mode_per_supply`).
#
# preamplifier_large_input_per_supply: a large input, as a fraction of the
# supply, followed by comparator_smallest_input of the other sign, as in a
# SAR conversion: with a fully differential DAC whose references are the
# supply, the inputs differ by up to the supply, and a residue near zero
# follows at most half of it (an input just under half the full scale, from
# which the MSB's step leaves a residue just past zero); a longer run of
# large inputs ends in a smaller one. The small input is also how far the
# outputs must differ at the comparator's next decision, half a period
# later (the preamplifiers' `large_input_per_supply`).
#
# preamplifier_offset_per_comparator_offset: the preamplifier's 3-sigma
# offset from mismatch, as a fraction of comparator_offset_3sigma: half, so
# that with the comparator's offset divided by the gain, the two together
# are well within the comparator's alone (the preamplifiers'
# `max_offset_3sigma_per_comparator_offset`).
#
# preamplifier_mean_offset, preamplifier_systematic_offset: the most mean
# offset over the Monte Carlo samples, known to the offset's standard
# deviation over the square root of their number, about 0.55 mV, and the
# most offset without mismatch, the layout's asymmetry, as the schematic
# has none (the preamplifiers' `max_mean_offset` and
# `max_systematic_offset`). Their origins aren't recorded: they have been
# these since the preamplifier was added, as constants of its spec, which
# the resistor-load preamplifier took.
#
# The switched-capacitor stage in front of the converter, whose amplifier
# is the folded-cascode OTA or the Miller OTA (blocks/folded_cascode,
# "Spec"). The fully differential Miller OTA (blocks/fd_ota) takes the
# stage's figures for the stage's fully differential form, each of its
# outputs driving one of a fully differential DAC's two arrays and its
# outputs' difference spanning the stage's full scale, but its supply
# current, which is its own:
#
# converter_bits: the converter's resolution. The stage settles to half
# its LSB, 2^-9 of the full scale, from which its amplifiers' specs
# derive their least gain and unity-gain frequency (their
# `converter_bits`). The array has 5 bits so far, against which
# comparator_smallest_input is set.
#
# stage_settling_time: a conversion takes two phases of this time. In one,
# the stage amplifies and the array, its load, samples its output; in the
# other, the SAR converts on the array, in 10 periods of the comparator's
# clock on gf180mcuD (5 ns), while the stage samples the next input. So
# the stage settles within one phase, and the converter runs at 10 MS/s,
# the same on sky130A (the amplifiers' `max_settling_time`).
#
# stage_sampling_capacitance, stage_feedback_capacitance: the stage's
# sampling capacitor, into the amplifier's virtual ground, and its feedback
# capacitor, from there to the output, alike, so that the feedback factor
# is about one half, less the input pair's capacitance (the amplifiers'
# `sampling_capacitance` and `feedback_capacitance`).
#
# stage_lowest_output_per_supply, stage_highest_output_per_supply: the ends
# of the stage's output range, its full scale, as fractions of the supply,
# around the middle, where the amplifier idles (the amplifiers'
# `lowest_output_per_supply` and `highest_output_per_supply`). On gf180mcuD
# half the supply, which both amplifiers give, so that they can be compared
# for one stage. On sky130A 0.6 of it, which the Miller OTA's second stage
# allows, one transistor from each supply; the folded cascode's four leave
# it 0.4, 0.3 to 0.7, and it has no sizes there (blocks/miller_ota,
# "Spec").
#
# stage_offset_3sigma_per_full_scale, stage_systematic_offset_per_full_scale:
# the most offset of the stage's amplifier, as fractions of its output's
# full scale: 1 % at 3 sigma, from mismatch (2.6 LSB), and a tenth of that
# without mismatch. The offset shifts every sample alike, an offset of the
# converter (the amplifiers' `max_offset_3sigma_per_full_scale` and
# `max_systematic_offset_per_full_scale`).
#
# stage_phase_margin: the least phase margin of the stage's amplifier, at
# unity feedback, where it is the least; the stage, at a feedback factor of
# one half, has more (the amplifiers' `min_phase_margin`). Its origin isn't
# recorded: it has been this since the folded cascode was added, as a
# constant of its spec, which the Miller OTA took for the same stage.
#
# The converter's analog domain, the stage's amplifier and the preamplifier,
# which a power switch gates (blocks/power_switch), whose load is the sum
# of these two (its `load_current`):
#
# stage_supply_current: the most supply current that the stage's amplifier
# may draw (the amplifiers' `max_supply_current`). On gf180mcuD, the
# 560 uA that settling and slewing need at the folded cascode's sizes (two
# sinks of 240 uA, from 20 uA of bias, and the bias branches; with 160 uA
# sinks the stage settled too slowly), within 10 %, as the OTAs' 30 uA is
# held to 33 uA: it draws 542.8 to 557.3 uA over the conditions, before and
# after layout. The Miller OTA holds itself to less there, what the folded
# cascode draws (its own requirement file). On sky130A, where the folded
# cascode has no sizes that pass its spec, what it draws on gf180mcuD
# (557 uA at most), for want of a budget of its own; the Miller OTA draws
# up to about 318 uA there. Each amplifier's spec also checks its supply
# current against its parameters' bias, which says that its copies are
# current sources; this limit is what it may cost, which a larger bias
# would otherwise pass.
#
# preamplifier_supply_current: the most supply current that the
# preamplifier may draw (the preamplifiers' `max_supply_current`). On
# gf180mcuD, the 168 uA that the preamplifier's parameter file chose for
# gain and recovery (a 144 uA tail from 24 uA of bias), within the 10 % that
# its check against the parameters' bias allows. On sky130A, the
# resistor-load preamplifier's provisional exploration ceiling, no
# allocation from an ADC power budget (blocks/resistor_preamp,
# "Specification"), so the power switch's load there is provisional too:
# 507 uA, from 500, since each extracted finger's mobility takes its
# diffusion's stress (third_party/ngspice/README.md, "Patches"), which put the
# preamplifier at 501 uA after layout, 1 % of the ceiling within it
# (blocks/resistor_preamp, "Supply current after layout").
#
# The converter's chip:
#
# lifetime: where the chip runs for its lifetime, the junction
# temperature and the supplies, at which the electromigration check holds
# the wires and cuts of the blocks that declare a DC state or an activity to
# the PDK's limits, and the voltage check their devices to its figures
# (their requirements' `lifetime`, a ledare.Lifetime;
# ledare/signoff/electromigration, ledare/signoff/voltages/voltages.py).
# No product here states its lifetime or its supply, so these are, on
# gf180mcuD, the hottest temperature at which any block's spec checks that
# it works, 125 C, at which the folded cascode's parameter file reckons its
# supplies' widths; on sky130A, 90 C, the temperature of SKY130's own
# limits (its standard cells' tech LEF; pdks/sky130A/sky130A.txtpb), as of
# the sky130A blocks, which are demos of the framework, the inverter alone
# states 125 C, where Ledare's rough estimate of the limits holds it
# (docs/proposals/done/estimates.md, decision 9); and the
# supply's tolerance in `pvt` (ledare/spec/conditions.py), 0.9 to 1.1
# of the nominal, at which the stage's amplifiers' and the preamplifiers'
# specs check that they work, on sky130A up to 1.083 of it, 1.95 / 1.8,
# beyond which SKY130's models of its 1.8 V devices aren't valid
# (docs/proposals/done/signoff.md, decision 3;
# done/electromigration.md, "The temperature and the supplies").
SAR_ADC = {
    "gf180mcuD": {
        "column_width": {"unit": "um", "value": 57.58},
        "comparator_clock_period": {"unit": "s", "value": 5e-9},
        "comparator_dac_capacitance": {"unit": "F", "value": 1.74e-12},
        "comparator_decision_time": {"unit": "s", "value": 1.5e-9},
        "comparator_load": {"unit": "F", "value": 5e-15},
        "comparator_mean_offset": {"unit": "V", "value": 5e-3},
        "comparator_offset_3sigma": {"unit": "V", "value": 30e-3},
        "comparator_smallest_input": {"unit": "V", "value": 5e-3},
        "converter_bits": 8,
        "lifetime": {
            "supply_scales": [0.9, 1.0, 1.1],
            "temperature": {"unit": "degC", "value": 125.0},
        },
        "preamplifier_large_input_per_supply": {"unit": "1", "value": 0.5},
        "preamplifier_load": {"unit": "F", "value": 40e-15},
        "preamplifier_max_output_common_mode_per_supply": {"unit": "1", "value": 0.8},
        "preamplifier_mean_offset": {"unit": "V", "value": 3e-3},
        "preamplifier_min_gain": {"unit": "dB", "value": 10.0},
        "preamplifier_min_output_common_mode_per_supply": {"unit": "1", "value": 0.5},
        "preamplifier_offset_per_comparator_offset": {"unit": "1", "value": 0.5},
        "preamplifier_supply_current": {"unit": "A", "value": 184.8e-6},
        "preamplifier_systematic_offset": {"unit": "V", "value": 1e-3},
        "stage_feedback_capacitance": {"unit": "F", "value": 0.5e-12},
        "stage_highest_output_per_supply": {"unit": "1", "value": 0.75},
        "stage_load": {"unit": "F", "value": 2e-12},
        "stage_lowest_output_per_supply": {"unit": "1", "value": 0.25},
        "stage_offset_3sigma_per_full_scale": {"unit": "1", "value": 0.01},
        "stage_phase_margin": {"unit": "deg", "value": 60.0},
        "stage_sampling_capacitance": {"unit": "F", "value": 0.5e-12},
        "stage_settling_time": {"unit": "s", "value": 50e-9},
        "stage_supply_current": {"unit": "A", "value": 616e-6},
        "stage_systematic_offset_per_full_scale": {"unit": "1", "value": 0.001},
    },
    "sky130A": {
        "column_width": {"unit": "um", "value": 37.575},
        "comparator_clock_period": {"unit": "s", "value": 3e-9},
        "comparator_dac_capacitance": {"unit": "F", "value": 640e-15},
        "comparator_decision_time": {"unit": "s", "value": 750e-12},
        "comparator_load": {"unit": "F", "value": 5e-15},
        "comparator_mean_offset": {"unit": "V", "value": 5e-3},
        "comparator_offset_3sigma": {"unit": "V", "value": 30e-3},
        "comparator_smallest_input": {"unit": "V", "value": 5e-3},
        "converter_bits": 8,
        "lifetime": {
            "supply_scales": [0.9, 1.0, 1.083],
            "temperature": {"unit": "degC", "value": 90.0},
        },
        "preamplifier_large_input_per_supply": {"unit": "1", "value": 0.5},
        "preamplifier_load": {"unit": "F", "value": 50e-15},
        "preamplifier_max_output_common_mode_per_supply": {"unit": "1", "value": 0.8},
        "preamplifier_mean_offset": {"unit": "V", "value": 3e-3},
        "preamplifier_min_gain": {"unit": "dB", "value": 10.0},
        "preamplifier_min_output_common_mode_per_supply": {"unit": "1", "value": 0.5},
        "preamplifier_offset_per_comparator_offset": {"unit": "1", "value": 0.5},
        "preamplifier_supply_current": {"unit": "A", "value": 507e-6},
        "preamplifier_systematic_offset": {"unit": "V", "value": 1e-3},
        "stage_feedback_capacitance": {"unit": "F", "value": 0.5e-12},
        "stage_highest_output_per_supply": {"unit": "1", "value": 0.8},
        "stage_load": {"unit": "F", "value": 1e-12},
        "stage_lowest_output_per_supply": {"unit": "1", "value": 0.2},
        "stage_offset_3sigma_per_full_scale": {"unit": "1", "value": 0.01},
        "stage_phase_margin": {"unit": "deg", "value": 60.0},
        "stage_sampling_capacitance": {"unit": "F", "value": 0.5e-12},
        "stage_settling_time": {"unit": "s", "value": 50e-9},
        "stage_supply_current": {"unit": "A", "value": 560e-6},
        "stage_systematic_offset_per_full_scale": {"unit": "1", "value": 0.001},
    },
}
