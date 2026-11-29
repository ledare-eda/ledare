# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the check of what ngspice simulated of Ledare's estimate of each
finger's stress (ledare/sim/readback.py) on instances as ngspice had them:
records that a listing of every BSIM4 instance read from ngspice's state, in
the probes of the merge request that added the check (a patched `show`, of
the buck stage's extracted transient, of the Miller OTA's first Monte Carlo
sample and its circuit with every dealt value negated, and of decks that
simulate a finger otherwise than its netlist states), with gf180mcuD's
estimate's coefficients."""

from __future__ import annotations

import dataclasses
import math
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, stress_estimates
from ledare.sim import readback, session_pb2, stress
from ledare.sim.readback import Instance as _I

# Of a deck at scale 1: fingers of the buck stage's nfet_03v3 and pfet_03v3,
# bins 8, in its extracted transient.
_BUCK = [
    _I(
        "m.xdut.x255.m0",
        "BSIM4v5",
        "nfet_03v3.8",
        4e-06,
        2.8e-07,
        3.534e-05,
        2.654e-05,
        1.0,
        -0.03157102395814494,
        1.100706593261383,
    ),
    _I(
        "m.xdut.x254.m0",
        "BSIM4v5",
        "nfet_03v3.8",
        4e-06,
        2.8e-07,
        1.774e-05,
        4.414e-05,
        1.0,
        -0.03145112965182468,
        1.1003241493103422,
    ),
    _I(
        "m.xdut.x221.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        1.7599999999999999e-06,
        7.31e-05,
        1.0,
        -0.090241486616425,
        0.8932529681438948,
    ),
    _I(
        "m.xdut.x161.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        3.3999999999999996e-06,
        7.146e-05,
        1.0,
        -0.09788306255281973,
        0.884213716016097,
    ),
    _I(
        "m.xdut.x75.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        5.4239999999999996e-05,
        2.062e-05,
        1.0,
        -0.1051312670356597,
        0.8756397846255599,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        1.734e-05,
        5.752e-05,
        1.0,
        -0.1048787130517295,
        0.8759385317891851,
    ),
]
# Of the Miller OTA's first Monte Carlo sample, and of its circuit with every
# dealt value negated: four of its fingers.
_MILLER_OWN = [
    _I(
        "m.xdut.x97.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        1.158e-05,
        3.98e-06,
        1.0,
        -0.01396306722688838,
        1.0513377271457172,
    ),
    _I(
        "m.xdut.x82.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        9.4e-07,
        1.4619999999999999e-05,
        1.0,
        -0.01275939059627003,
        1.0391607545952921,
    ),
    _I(
        "m.xdut.x61.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08661518163288953,
        0.893473216666918,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08343243710933416,
        0.8955069846474628,
    ),
]
_MILLER_NEGATED = [
    _I(
        "m.xdut.x97.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        1.158e-05,
        3.98e-06,
        1.0,
        -0.02004132430004788,
        1.05302757319534,
    ),
    _I(
        "m.xdut.x82.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        9.4e-07,
        1.4619999999999999e-05,
        1.0,
        -0.01275939059627003,
        1.0391607545952921,
    ),
    _I(
        "m.xdut.x61.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08629420494545907,
        0.8978516253828243,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08947694946901442,
        0.8958178574022796,
    ),
]
# Of hand-written decks of three fingers, nfet_03v3, pfet_03v3 and nfet_06v0
# at scale 1: as their netlist states them; with GF's unmodified models;
# with one finger's instance without the scale, and another at 0.5; with an
# M device of the model beside them, which bypasses the subcircuit; with a
# command comment of a model file that alters a finger's delvto; and as a
# `.title *ng_script` line made the deck a script, which sourced the circuit
# at scale 0.
_BASELINE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_UNMODIFIED_MODELS = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.0,
        1.0,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.0,
        1.0,
    ),
]
_INSTANCE_WITHOUT_THE_SCALE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_WRONG_SCALE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.002450060546067779,
        1.011460696779389,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_DIRECT_M_DEVICE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.m9",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.216e-05,
        1.0,
        0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_COMMAND_COMMENT_ALTER = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        0.0,
        1.0579297627554511,
    ),
]
_TITLE_SCRIPT_IN_THE_DECK = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.0,
        1.0,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.0,
        1.0,
    ),
]


# What `show m` wrote, after `set show_exact`, of decks of the review of the
# merge request that added the check, at scale 1 but where it says: of the
# same three fingers, of which a command comment's `alter` of the first
# deck set x0's mulu0 to 1e308, which no finger's estimate is near;
_HUGE_MOBILITY = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.x0.m0\n"
    "      model nfet_06v0.1 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  1.0999999999999998e-06              2.48e-06               9.4e-07\n"
    "         sb  3.2999999999999997e-06  1.7779999999999999e-05  1.2159999999999999e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto -0.0049001210921355573 -0.079498829501564422 -0.018635401198551532\n"
    "      mulu0     1.023698389950602   0.90405708370503879                1e+308\n"
    "\n"
)
# of the second, whose x2, an nfet_06v0 of SA 0.5 um and SB 2.5 um, has the
# reference's OD for all its other SA and SB, so that ngspice shifts it by
# none, and Python's shift at scale 1 is 2.2e-18 V, of the rounding;
_REFERENCE_OD = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.x0.m0\n"
    "      model nfet_06v0.0 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  9.9999999999999995e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  4.9999999999999998e-07              2.48e-06               9.4e-07\n"
    "         sb  2.4999999999999998e-06  1.7779999999999999e-05  1.2159999999999999e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto                     0 -0.079498829501564422 -0.018635401198551532\n"
    "      mulu0                     1   0.90405708370503879    1.0579297627554511\n"
    "\n"
)
# and of the first's three fingers at scale 0.3333333333333333, which its
# netlist wrote in full.
_A_THIRD = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.x0.m0\n"
    "      model nfet_06v0.1 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  1.0999999999999998e-06              2.48e-06               9.4e-07\n"
    "         sb  3.2999999999999997e-06  1.7779999999999999e-05  1.2159999999999999e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto -0.0016333736973785191 -0.026499609833854812 -0.0062118003995171771\n"
    "      mulu0    1.0075578649031651   0.96543143976730239     1.018275460869279\n"
    "\n"
)


def _cells() -> dict[str, stress.Coefficients]:
    pdk = pdk_lib.load("gf180mcuD")
    return {
        cell: c
        for cell, (_, c) in stress_estimates.cells(
            pdk, {part.name: part.stress for part in stress_estimates.load(pdk)}
        ).items()
    }


_CELLS = _cells()


def _check(
    own: Sequence[readback.Instance],
    scale: float | None = 1.0,
    negated: Sequence[readback.Instance] | None = None,
) -> readback.Checked:
    read = {"1": own}
    if negated is not None:
        read["1n"] = negated
    scales = [] if scale is None else [scale]
    return readback.check(read, [1], negated is not None, scales, _CELLS)


class CheckTest(unittest.TestCase):
    def test_fingers_as_their_netlist_states_them_pass(self) -> None:
        for name, records in (("buck stage", _BUCK), ("baseline", _BASELINE)):
            with self.subTest(case=name):
                found = _check(records)
                self.assertEqual(found.problems, ())
                self.assertEqual(
                    (found.instances, found.fingers), (len(records), len(records))
                )
                self.assertEqual(found.scales, frozenset({1.0}))

    def test_another_scale_fails_every_finger_and_shows_ngspices(self) -> None:
        found = _check(_BUCK, 0.5)
        self.assertEqual(len(found.problems), 2 * len(_BUCK))
        self.assertIn(
            "seed 1: m.xdut.x255.m0 (nfet_03v3.8): delvto -0.03157102395814494, "
            "where the estimate at scale 0.5 gives -0.015785511979072468",
            found.problems,
        )
        self.assertEqual(found.scales, frozenset({1.0}))

    def test_a_sample_is_the_mean_of_its_circuit_and_the_negated_one(self) -> None:
        found = _check(_MILLER_OWN, negated=_MILLER_NEGATED)
        self.assertEqual(found.problems, ())
        self.assertEqual((found.instances, found.fingers), (4, 4))
        self.assertEqual(found.scales, frozenset({1.0}))
        # Alone, a sample's delvto and mulu0 hold its mismatch too, but a
        # dummy's, which no dealt value moves (of x82, its circuit's and the
        # negated one's are the same).
        self.assertEqual(_MILLER_OWN[1], _MILLER_NEGATED[1])
        self.assertEqual(len(_check(_MILLER_OWN).problems), 6)
        # Without its negated read-back, it fails.
        missing = readback.check({"1": _MILLER_OWN}, [1], True, [1.0], _CELLS)
        self.assertEqual(missing.problems, ("seed 1: no read-back '1n'",))
        # And where the negated circuit's instances or geometry differ.
        other = readback.check(
            {"1": _MILLER_OWN, "1n": _MILLER_NEGATED[1:]}, [1], True, [1.0], _CELLS
        )
        self.assertEqual(
            other.problems,
            ("seed 1: its circuit with the dealt values negated has other instances",),
        )
        moved = [
            dataclasses.replace(_MILLER_NEGATED[0], sa=1e-06),
            *_MILLER_NEGATED[1:],
        ]
        self.assertIn(
            "seed 1: m.xdut.x97.m0 (nfet_03v3.9): sa 1.158e-05, and 1e-06 with the "
            "dealt values negated",
            _check(_MILLER_OWN, negated=moved).problems,
        )

    def test_a_deck_that_simulates_a_finger_otherwise_fails(self) -> None:
        for name, records, failing in (
            ("GF's unmodified models", _UNMODIFIED_MODELS, 6),
            ("an instance without the scale", _INSTANCE_WITHOUT_THE_SCALE, 2),
            ("a wrong scale", _WRONG_SCALE, 2),
            ("an M device of the model", _DIRECT_M_DEVICE, 2),
            ("a command comment's alter", _COMMAND_COMMENT_ALTER, 1),
            (
                "a script that sourced the circuit at scale 0",
                _TITLE_SCRIPT_IN_THE_DECK,
                6,
            ),
        ):
            with self.subTest(case=name):
                self.assertEqual(len(_check(records).problems), failing)
        self.assertEqual(_check(_WRONG_SCALE).scales, frozenset({0.5, 1.0}))
        self.assertIn(
            "seed 1: m.xdut.m9 (nfet_03v3.9): delvto 0.0, where the estimate at "
            "scale 1 gives -0.018635401198551532",
            _check(_DIRECT_M_DEVICE).problems,
        )

    def test_only_bsim4_instances_of_a_class_cells_model(self) -> None:
        bsim3 = dataclasses.replace(_BASELINE[0], device="BSIM3")
        other = dataclasses.replace(_BASELINE[0], model="nfet_05v0.2")
        self.assertEqual(
            _check([bsim3]).problems,
            ("seed 1: m.xdut.x2.m0 (nfet_06v0.1) is a BSIM3 instance, not BSIM4's",),
        )
        self.assertEqual(
            _check([other]).problems,
            (
                "seed 1: m.xdut.x2.m0 (nfet_05v0.2): its model is no MOSFET class's cell's",
            ),
        )

    def test_a_schematics_instances_take_no_stress(self) -> None:
        """Of a session whose netlist carries no scale, an instance without
        sa and sb takes none, (0, 1); one with them is refused."""
        plain = dataclasses.replace(_BASELINE[1], sa=0.0, sb=0.0, delvto=0.0, mulu0=1.0)
        found = _check([plain], None)
        self.assertEqual(
            (found.problems, found.fingers, found.scales), ((), 0, frozenset())
        )
        self.assertEqual(
            len(_check([dataclasses.replace(plain, delvto=1e-9)], None).problems), 1
        )
        self.assertEqual(
            len(
                _check(
                    [dataclasses.replace(plain, nf=2.0, sa=1e-6, sb=1e-6)], None
                ).problems
            ),
            0,
        )
        self.assertEqual(
            _check([_BASELINE[1]], None).problems,
            (
                "seed 1: m.xdut.x1.m0 (pfet_03v3.9) has sa and sb, but its "
                "session's netlist carries no scale of the estimate",
            ),
        )

    def test_a_session_of_several_scales_is_refused(self) -> None:
        found = readback.check({"1": _BASELINE}, [1], False, [1.0, 0.5, 1.0], _CELLS)
        self.assertEqual(
            found.problems,
            (
                "its netlist carries the estimate's scales 0.5 and 1, which the "
                "read-back can't tell apart: one a session",
            ),
        )

    def test_values_are_held_to_their_terms_rounding(self) -> None:
        (finger,) = _BUCK[:1]
        for relative, passes in ((1e-15, True), (2e-15, True), (1e-12, False)):
            with self.subTest(relative=relative):
                moved = dataclasses.replace(
                    finger, delvto=finger.delvto * (1 + relative)
                )
                self.assertEqual(_check([moved]).problems == (), passes)
        # A finger whose diffusion runs SAREF on both sides shifts by none, by
        # cancellation: held to its terms' rounding, not to its own 0.
        reference = 4.4e-07
        level = dataclasses.replace(
            finger, sa=reference, sb=reference, delvto=1e-19, mulu0=1.0
        )
        self.assertEqual(_check([level]).problems, ())
        self.assertEqual(
            len(_check([dataclasses.replace(level, delvto=1e-14)]).problems), 1
        )

    def test_a_value_beyond_any_finite_comparison_fails(self) -> None:
        """A mulu0 of 1e308, in both of a sample's read-backs or in one,
        overflows their mean and the bound's size, and inf > inf would pass
        it: a comparison that isn't finite fails, and so does a value that
        isn't."""
        huge = readback.shown(_HUGE_MOBILITY, "stress_0.show")
        problem = (
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 1e+308, which holds no "
            "finite comparison with the estimate at scale 1, 1.0579297627554511"
        )
        self.assertEqual(_check(huge).problems, (problem,))
        sampled = _check(huge, negated=huge).problems
        self.assertEqual(len(sampled), 1)
        self.assertIn(
            "mulu0 1e+308 and 1e+308 with the dealt values negated", sampled[0]
        )
        finger = huge[2]
        for value in (math.inf, -math.inf, math.nan):
            with self.subTest(value=value):
                for field in ("delvto", "mulu0", "sa"):
                    bad = dataclasses.replace(finger, **{field: value})
                    self.assertEqual(
                        _check([bad]).problems,
                        (
                            f"seed 1: m.xdut.x0.m0 (nfet_03v3.9): {field} {value!r}, "
                            "not finite",
                        ),
                    )
                    self.assertEqual(
                        _check([finger], negated=[bad]).problems,
                        (
                            f"seed 1: m.xdut.x0.m0 (nfet_03v3.9): {field} {value!r} "
                            "with the dealt values negated, not finite",
                        ),
                    )

    def test_a_finger_of_the_references_od_shows_no_scale(self) -> None:
        """A finger whose shift at scale 1 is within the comparison's bound
        of 0, of SA and SB at the reference's distance or of other SA and SB
        whose OD is the reference's, passes, and shows no scale, as every
        scale gives its delvto; the others show theirs."""
        found = _check(readback.shown(_REFERENCE_OD, "stress_0.show"))
        self.assertEqual(found.problems, ())
        self.assertEqual((found.instances, found.fingers), (3, 3))
        self.assertEqual(found.scales, frozenset({1.0}))
        (x2,) = [
            i for i in readback.shown(_REFERENCE_OD, "") if i.name.endswith("x2.m0")
        ]
        unit, _ = stress.shift(_CELLS["nfet_06v0"], x2.w, x2.l, x2.sa, x2.sb)
        self.assertLess(abs(unit), 1e-17)
        self.assertEqual(_check([x2]).scales, frozenset())
        self.assertEqual(_check([x2], 0.5).scales, frozenset())

    def test_the_scale_is_shown_in_full(self) -> None:
        """The scale that the fingers' delvto shows is the session's, as it
        is, where each one's is the estimate's at it, not to 12 digits,
        which a choice of 1/3 isn't."""
        third = readback.shown(_A_THIRD, "stress_0.show")
        found = _check(third, 0.3333333333333333)
        self.assertEqual(found.problems, ())
        self.assertEqual(found.scales, frozenset({0.3333333333333333}))
        # Held to the session's scale 1, it fails, and shows its ratio.
        other = _check(third, 1.0)
        self.assertEqual(len(other.problems), 6)
        self.assertEqual(other.scales, frozenset({0.333333333333}))


def _waveforms() -> dict[str, bytes]:
    return {"1_0.raw": b"", "1n_0.raw": b"", "2_0.raw": b"", "m0_3_1.raw": b""}


class _Listed:
    """A stand-in for a source of ngspice's instances, which hands out given
    records by their tags."""

    name = "listed"

    def __init__(self, records: Mapping[str, list[readback.Instance]]) -> None:
        self.records = records

    def written(
        self,
        tag: str,
        directory: Path,
        package: circuit_pb2.Package,
        pdk: pdk_pb2.Pdk,
    ) -> readback.Written:
        return readback.Written(
            (f"listing > {directory}/stress_{tag}",),
            (session_pb2.Output(name=f"stress_{tag}", text=True),),
        )

    def read(self, outputs: Mapping[str, bytes], tag: str) -> list[readback.Instance]:
        return self.records[tag]


class ReadingTest(unittest.TestCase):
    def test_a_results_seeds_and_tags(self) -> None:
        self.assertEqual(readback.seeds(_waveforms()), [1, 2])
        self.assertEqual(readback.tags(3, True), ("3", "3n"))
        self.assertEqual(readback.tags(0, False), ("0",))
        self.assertEqual(readback.cell("nfet_03v3.12"), "nfet_03v3")
        self.assertEqual(readback.cell("nfet_03v3"), "nfet_03v3")

    def test_a_session_is_read_by_the_source_that_wrote_it(self) -> None:
        listed = _Listed({"1": _MILLER_OWN, "1n": _MILLER_NEGATED})
        saved = readback.SOURCE
        try:
            readback.SOURCE = listed
            found = readback.checked({}, "listed", [1], True, [1.0], _CELLS)
            self.assertEqual((found.problems, found.instances), ((), 4))
            with self.assertRaisesRegex(readback.ReadbackError, "read back by 'other'"):
                readback.checked({}, "other", [1], True, [1.0], _CELLS)
            failing = readback.checked({}, "listed", [1], False, [1.0], _CELLS)
            with self.assertRaisesRegex(
                readback.ReadbackError,
                r"^session 1: ngspice didn't simulate .* seed 1: m.xdut.x97.m0 "
                r"\(nfet_03v3.9\): delvto .* \(and 5 more\)$",
            ):
                readback.raise_problems(failing, "session 1")
        finally:
            readback.SOURCE = saved
        with self.assertRaisesRegex(
            readback.ReadbackError, "source of ngspice's instances \\('show'\\)"
        ):
            readback.source("listed")
        self.assertIs(readback.source("show"), readback.SOURCE)

    def test_the_counts_hold_that_every_finger_reached_ngspice(self) -> None:
        """ngspice's count of BSIM4 instances, and of those that the stress
        applies to by their sa, sb and nf as ngspice has them, must be the
        netlist's: a finger whose sa didn't reach ngspice takes no stress
        there, which its own record passes, but the count fails it."""
        found = readback.check(
            {"1": _BASELINE}, [1], False, [1.0], _CELLS, mosfets=3, fingers=3
        )
        self.assertEqual(found.problems, ())
        dropped = dataclasses.replace(_BASELINE[2], sa=0.0, delvto=0.0, mulu0=1.0)
        lost = [_BASELINE[0], _BASELINE[1], dropped]
        self.assertEqual(
            readback.check({"1": lost}, [1], False, [1.0], _CELLS).problems, ()
        )
        self.assertEqual(
            readback.check(
                {"1": lost}, [1], False, [1.0], _CELLS, mosfets=3, fingers=3
            ).problems,
            (
                "seed 1: the stress applies to 2 of ngspice's instances, by their "
                "sa, sb and nf, where the netlist writes 3 such fingers",
            ),
        )
        self.assertEqual(
            readback.check(
                {"1": _BASELINE}, [1], False, [1.0], _CELLS, mosfets=4, fingers=3
            ).problems,
            (
                "seed 1: ngspice built 3 BSIM4 instances, where the netlist writes "
                "4 MOSFETs",
            ),
        )


# What `show m : w l sa sb nf delvto mulu0` wrote after `set show_exact` of
# the deck with an M device beside the three fingers: two blocks.
_SHOWN = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.m9\n"
    "      model nfet_06v0.1 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  1.0999999999999998e-06              2.48e-06               9.4e-07\n"
    "         sb  3.2999999999999997e-06  1.7779999999999999e-05             1.216e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto -0.0049001210921355573 -0.079498829501564422                     0\n"
    "      mulu0     1.023698389950602   0.90405708370503879                     1\n"
    "\n"
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x0.m0\n"
    "      model nfet_03v3.9\n"
    "          w  4.9999999999999996e-06\n"
    "          l  4.9999999999999998e-07\n"
    "         sa               9.4e-07\n"
    "         sb  1.2159999999999999e-05\n"
    "         nf                     1\n"
    "     delvto -0.018635401198551532\n"
    "      mulu0    1.0579297627554511\n"
    "\n"
)


class ShownTest(unittest.TestCase):
    def test_every_instance_that_show_lists_is_read(self) -> None:
        found = readback.shown(_SHOWN, "stress_0.show")
        self.assertEqual(
            [(i.name, i.device, i.model) for i in found],
            [
                ("m.xdut.x2.m0", "BSIM4v5", "nfet_06v0.1"),
                ("m.xdut.x1.m0", "BSIM4v5", "pfet_03v3.9"),
                ("m.xdut.m9", "BSIM4v5", "nfet_03v3.9"),
                ("m.xdut.x0.m0", "BSIM4v5", "nfet_03v3.9"),
            ],
        )
        self.assertEqual(found[3], _DIRECT_M_DEVICE[3])
        self.assertEqual(found[0].delvto, -0.0049001210921355573)
        self.assertEqual(readback.shown("", "stress_0.show"), [])
        source = readback.Shown()
        self.assertEqual(source.read({"stress_3n.show": _SHOWN.encode()}, "3n"), found)
        written = source.written(
            "3n", Path("@LEDARE_OUTPUT@"), circuit_pb2.Package(), pdk_pb2.Pdk()
        )
        self.assertEqual(
            written.commands,
            (
                "set show_exact",
                "show m : w l sa sb nf delvto mulu0 > @LEDARE_OUTPUT@/stress_3n.show",
            ),
        )
        self.assertEqual(
            [(o.name, o.text) for o in written.outputs], [("stress_3n.show", True)]
        )

    def test_any_line_that_it_doesnt_read_is_refused(self) -> None:
        lines = _SHOWN.split("\n")
        for name, text, error in (
            (
                "a line before",
                "No matching instances or models\n" + _SHOWN,
                "line 1: not a block's header",
            ),
            (
                "a row left out",
                "\n".join(lines[:4] + lines[5:]),
                "line 5: not the block's row of l",
            ),
            (
                "rows in another order",
                "\n".join(lines[:3] + [lines[4], lines[3]] + lines[5:]),
                "line 4: not the block's row of w",
            ),
            (
                "a value short",
                _SHOWN.replace("   0.90405708370503879", ""),
                "line 10: not a value of each of the block's instances",
            ),
            (
                "no number",
                _SHOWN.replace("-0.079498829501564422", "?????????"),
                "line 9: '\\?\\?\\?\\?\\?\\?\\?\\?\\?' is no number",
            ),
            (
                "not a finite number",
                _SHOWN.replace("1.0579297627554511", "nan"),
                "line 21: 'nan' is no number",
            ),
            (
                "no end of a block",
                _SHOWN.rstrip("\n") + "\n",
                "line 22: not the empty line that ends a block: its end",
            ),
            (
                "a row of another name",
                _SHOWN.replace(
                    "      model nfet_03v3.9\n", "     models nfet_03v3.9\n"
                ),
                "line 14: not the block's row of model",
            ),
        ):
            with self.subTest(case=name):
                with self.assertRaisesRegex(
                    readback.ParseError, f"^stress_0.show: {error}"
                ):
                    readback.shown(text, "stress_0.show")


if __name__ == "__main__":
    unittest.main()
