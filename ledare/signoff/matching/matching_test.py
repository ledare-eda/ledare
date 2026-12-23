# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the matching check's program (matching_program.py, which runs
matching_report.rs): for each rule, a picture that passes it and one that
fails it, placed as native rows where rows can place both, and drawn with
shapes where they can't; blocks placed under a parent's wire, as the cells
that their own tests check and as others, of the parent's own code or of
another block's, which fail; whose code a placed module is; the report's
text; and what the target lists for the check, both ways."""

from __future__ import annotations

import copy
import re
import tempfile
import unittest
from collections.abc import Callable, Collection, Mapping, Sequence
from pathlib import Path
from typing import Literal

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import exceptions_pb2, units
from ledare.child import Other
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, subcells
from ledare.layout.cell import (
    AllowUnrelatedStatement,
    Cell,
    CellError,
    Instance,
    Shape,
    SubcellScope,
)
from ledare.layout.fingers import fingers
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech, TechError
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import check_estimates, pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.intents import (
    ParasiticSymmetry,
    Symmetric,
    minimal_match,
    moderate_match,
    precise_match,
)
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    bias,
    ground,
    inout,
    inp,
    out,
)
from ledare.schematic.testing import fragment
from ledare.signoff import finish_placed, placed_rows, programs, reports_pb2
from ledare.signoff.matching import (
    evidence_testing,
    judged_testing,
    matching_config_pb2,
    matching_evidence_pb2,
    matching_origins,
    matching_origins_pb2,
    matching_program,
    matching_report_pb2,
    matching_rules,
)
from ledare.signoff.reading_tests import processes

Level = Literal["minimal", "moderate", "precise"]

PDKS = ("gf180mcuD", "sky130A")

# The rules that the tests name, and a MIM capacitor's top plate, which no
# MIM above holds the gates from.
SAME_WIRING = "equal_wiring"
NON_MINIMUM = "non_minimum_size"
NO_MIM = "no_mim_above"
MIM = "capm"

_PAIR_PORTS = [
    inp("inp"),
    inp("inn"),
    out("outn"),
    out("outp"),
    bias("bias"),
    ground("vss"),
]


def _poly_only(pdk: Pdk) -> bytes:
    """`pdk`'s matching configuration with poly's resistance alone, no
    figures, as the check's program reads it (`--config`): the non-minimum
    size neither measured nor reported."""
    given = signoff_lib.matching(pdk)
    return matching_config_pb2.MatchingConfig(
        poly_resistance=given.poly_resistance
    ).SerializeToString()


def _add_pair(
    pdk: Pdk, netlist: Netlist, fingers_each: int, level: Level, dummies: int = 0
) -> None:
    core = pdk.device_class("core")
    for name, d, g in (("M1", "outn", "inp"), ("M2", "outp", "inn")):
        nmos = core.nmos(w=1000 * fingers_each, l=500, fingers=fingers_each)
        netlist.add(name, nmos, d=d, g=g, s="tail", b="vss")
    netlist.add(
        "M0", core.nmos(w=4000, l=500, fingers=4), d="tail", g="bias", s="vss", b="vss"
    )
    if dummies:
        # Off, and conducting nothing: the rule of dummies takes it as one.
        netlist.add(
            "MD",
            core.nmos(w=1000 * dummies, l=500, fingers=dummies),
            d="tail",
            g="vss",
            s="tail",
            b="vss",
        )
    netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    netlist.add_intents(
        *{
            "minimal": minimal_match,
            "moderate": moderate_match,
            "precise": precise_match,
        }[level](
            (
                "M1",
                "M2",
            )
        )
    )


def _pair(
    pdk: Pdk, fingers_each: int, level: Level = "precise", dummies: int = 0
) -> Block:
    """A differential pair, M1 and M2, each of `fingers_each` fingers 1 um
    wide and 0.5 um long, a group at `level`; its tail M0, of 4 fingers;
    and with `dummies`, a dummy MD of that many fingers on the tail."""
    netlist = Netlist()
    _add_pair(pdk, netlist, fingers_each, level, dummies)
    return netlist.build("pair", _PAIR_PORTS)


def _drawn(block: Block, pdk: Pdk, *rows: str, statements: Sequence[str] = ()) -> Cell:
    """The cell of `block` with `rows`, each a row's or a rail's binding as
    a diagram writes it, placed from a diagram of rows alone, as the drawing
    step places them, apart as `statements` hold them (by default as near
    as the rules let them be), unrouted, and the dummies that they drew
    reported in it, named as `Layout.finish` names them; frozen, as a
    finished cell is. The rules measure the fingers and the dummies, and
    only the metal ones the routing, which `routed_layout` draws."""
    placed = placed_rows.rows(
        block, "matching.stk", pdk, placed_rows.frame_of(*rows, statements=statements)
    )
    for k, mosfet in enumerate(placed.dummies, start=1):
        placed.cell.dummy(circuit_pb2.Device(name=f"dummy{k}", mosfet=mosfet))
    placed.cell.freeze()
    return placed.cell


def _measured(
    block: Block, cell: Cell, pdk: str
) -> dict[str, reports_pb2.MatchingRule]:
    """The rules of `block`'s one group, measured in `cell`, as the check's
    program reports them: of no verdict, which the test's would add."""
    report = matching_program.report(cell, block.package, pdk_testing.load(pdk))
    (group,) = report.groups
    return {rule.rule: rule for rule in group.rules}


def _verdicts(rules: dict[str, reports_pb2.MatchingRule]) -> dict[str, bool]:
    return {name: rule.passed for name, rule in rules.items()}


# Pictures of the pair: rows from the top down, the pair's above the tail's
# and the tap.
_TAIL = 'tail := row("M0 | M0", sd = "down")'
_TAP = 'vss := rail(net("vss"))'


def _quad(dummies: int = 0) -> tuple[str, ...]:
    """The pair as a cross-coupled quad, with `dummies` at its rows' ends."""
    return (
        f'quad1 := row("M1 M2 | M1 M2", sd = "up", dummies = {dummies})',
        f'quad2 := row("M2 M1 | M2 M1", sd = "up", dummies = {dummies})',
        f'tail := row("M0 | M0", sd = "down", dummies = {dummies})',
        _TAP,
    )


# The quad's upper row is beyond sky130A's 6 um from the tap, 6.03 um, and
# 6.37 um with its dummies, so the tests draw it at `fixture_pdk`'s tap
# distance, as matching is their subject (decisions/rows.md, "A fixture of
# Ledare's whose subject isn't the tap distance ...").
QUAD = _quad()
PLAIN = ('pair := row("M1 | M2", sd = "up")', _TAIL, _TAP)
QUAD_APART = (
    'quad1 := row("M1 M2 | M1 M2", sd = "up")',
    _TAIL,
    'quad2 := row("M2 M1 | M2 M1", sd = "up")',
    _TAP,
)
# The tail's row 2 um from each of the quad's halves in QUAD_APART.
_APART = ["exact_gap(quad1, tail, 2000)", "exact_gap(tail, quad2, 2000)"]
MIRRORED = ('pair := row("M1 M2 | M1 M2", sd = "up")', _TAIL, _TAP)


def _one_row(order: str, dummies: int = 0) -> tuple[str, ...]:
    return (
        f'pair := row("{order}", sd = "up", dummies = {dummies})',
        'tail := row("M0", sd = "down")',
        _TAP,
    )


class RowsTest(unittest.TestCase):
    """The pictures that the rules tell apart, placed as native rows, on
    both PDKs."""

    def test_quad_and_plain_pair(self) -> None:
        """A cross-coupled quad meets every rule of precise but dummies,
        nothing being beside its rows' ends. A plain pair, side by side,
        has its centroids more than half the group's extent apart."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name, picture="quad"):
                at_15 = fixture_pdk(pdk_name)
                block = _pair(at_15, 4)
                rules = _measured(block, _drawn(block, at_15, *QUAD), pdk_name)
                failing = {r for r, rule in rules.items() if not rule.passed}
                self.assertEqual(failing, {"end_dummies"})
                self.assertEqual(rules["common_centroid"].value, 0)
                self.assertEqual(rules["interdigitation"].value, 0)
            with self.subTest(pdk=pdk_name, picture="plain pair"):
                block = _pair(pdk, 4)
                rules = _measured(block, _drawn(block, pdk, *PLAIN), pdk_name)
                verdicts = _verdicts(rules)
                self.assertFalse(verdicts["interdigitation"])
                self.assertFalse(verdicts["common_centroid"])
                self.assertGreater(rules["interdigitation"].value, 0.5)
                self.assertTrue(verdicts["unit_devices"])
                self.assertTrue(verdicts["gate_direction"])
                self.assertTrue(verdicts["proximity"])
                self.assertTrue(verdicts["equal_second_moments"])

    def test_one_row(self) -> None:
        """In one row: ABBA is a common centroid whose members' second
        moments and diffusion lengths differ; ABBA BAAB's are the same.
        ABAB, a finger a place, is interdigitated (its centroids within 0.4
        of the extent), side by side isn't."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name, picture="ABBA"):
                block = _pair(pdk, 2)
                cell = _drawn(block, pdk, *_one_row("M1 M2 M2 M1"))
                rules = _measured(block, cell, pdk_name)
                verdicts = _verdicts(rules)
                self.assertTrue(verdicts["common_centroid"])
                self.assertFalse(verdicts["equal_second_moments"])
                self.assertAlmostEqual(
                    rules["equal_second_moments"].value, 160, delta=1
                )
                self.assertFalse(verdicts["equal_diffusion_lengths"])
            with self.subTest(pdk=pdk_name, picture="ABBA BAAB"):
                block = _pair(pdk, 4)
                cell = _drawn(block, pdk, *_one_row("M1 M2 M2 M1 M2 M1 M1 M2"))
                verdicts = _verdicts(_measured(block, cell, pdk_name))
                self.assertTrue(verdicts["common_centroid"])
                self.assertTrue(verdicts["equal_second_moments"])
                self.assertTrue(verdicts["equal_diffusion_lengths"])
            with self.subTest(pdk=pdk_name, picture="ABAB"):
                block = _pair(pdk, 2)
                cell = _drawn(block, pdk, *_one_row("M1 M2 M1 M2"))
                rules = _measured(block, cell, pdk_name)
                self.assertTrue(rules["interdigitation"].passed)
                self.assertLess(rules["interdigitation"].value, 0.4)
                self.assertFalse(rules["common_centroid"].passed)
            with self.subTest(pdk=pdk_name, picture="side by side"):
                block = _pair(pdk, 2)
                cell = _drawn(block, pdk, *_one_row("M1 M2"))
                rules = _measured(block, cell, pdk_name)
                self.assertFalse(rules["interdigitation"].passed)

    def test_current_direction(self) -> None:
        """Mirrored, three fingers a place give a member a third of its
        sources on the left and its image two thirds: the rows share the
        tail between M1 and M2 in each half, and turning both halves over
        would share it once, at the axis, so they keep it. With a `/`
        between M1 and M2, which gives that sharing up, the rows turn M1
        over to share the tail at the axis, half each
        (rows/planning.rs's `parallel`), and so they do in a row turned
        over, its sources and drains down. Two fingers a place, half each.
        A single finger at each place of ABAB has its source on the side
        that it shares with its neighbour, which no turning that shares as
        often changes."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name, fingers="three a place"):
                block = _pair(pdk, 6, "moderate")
                rules = _measured(block, _drawn(block, pdk, *MIRRORED), pdk_name)
                rule = rules["current_direction"]
                self.assertFalse(rule.passed)
                self.assertAlmostEqual(rule.value, 100 / 3)
                self.assertIn("of M2's 6", rule.detail)
            for sd in ("up", "down"):
                with self.subTest(pdk=pdk_name, fingers="three a place, apart", sd=sd):
                    block = _pair(pdk, 6, "moderate")
                    apart = (
                        f'pair := row("M1 / M2 | M1 / M2", sd = "{sd}")',
                        _TAIL,
                        _TAP,
                    )
                    rules = _measured(block, _drawn(block, pdk, *apart), pdk_name)
                    rule = rules["current_direction"]
                    self.assertTrue(rule.passed, rule.detail)
                    self.assertIn("3 of M1's 6 fingers and 3 of M2's 6", rule.detail)
            with self.subTest(pdk=pdk_name, fingers="two a place"):
                block = _pair(pdk, 4, "moderate")
                rules = _measured(block, _drawn(block, pdk, *MIRRORED), pdk_name)
                self.assertTrue(rules["current_direction"].passed)
            with self.subTest(pdk=pdk_name, fingers="one a place"):
                block = _pair(pdk, 2, "moderate")
                cell = _drawn(block, pdk, *_one_row("M1 M2 M1 M2"))
                rules = _measured(block, cell, pdk_name)
                self.assertFalse(rules["current_direction"].passed)

    def test_dummies(self) -> None:
        """A dummy at each end of the row puts a gate beside every finger;
        without, the end fingers have none on one side."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name, dummies=True):
                block = _pair(pdk, 4, "moderate", dummies=2)
                cell = _drawn(block, pdk, *_one_row("MD M1 M2 M2 M1 MD"))
                rule = _measured(block, cell, pdk_name)["end_dummies"]
                self.assertTrue(rule.passed, rule.detail)
            with self.subTest(pdk=pdk_name, dummies=False):
                block = _pair(pdk, 4, "moderate")
                cell = _drawn(block, pdk, *_one_row("M1 M2 M2 M1"))
                rule = _measured(block, cell, pdk_name)["end_dummies"]
                self.assertFalse(rule.passed)
                self.assertEqual(rule.value, 2)
                self.assertEqual(
                    rule.detail, "at a diffusion's end: 2 of M1's 4 fingers"
                )

    def test_the_rows_dummies(self) -> None:
        """The rows' own dummies, which the cell reports: one at each end
        of the ABBA row puts a gate beside every finger, as the schematic's
        MD does, and lengthens the end fingers' diffusion. In the quad, a
        finger a place, they stand beside the fingers at its rows' outer
        ends, but not beside those at the axis, where each half's run of
        diffusion ends, as the pair's drains face each other there: end_dummies
        at a row's ends don't reach them. Compactness lets the reported
        dummies into the quad's array, as it does the schematic's."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            block = _pair(pdk, 4, "moderate")
            with self.subTest(pdk=pdk_name, picture="ABBA"):
                plain = _measured(
                    block, _drawn(block, pdk, *_one_row("M1 M2 M2 M1")), pdk_name
                )
                cell = _drawn(block, pdk, *_one_row("M1 M2 M2 M1", dummies=1))
                self.assertTrue(cell.dummies)
                rules = _measured(block, cell, pdk_name)
                self.assertTrue(
                    rules["end_dummies"].passed, rules["end_dummies"].detail
                )
                # The diffusion lengths' spread falls, M1's outer fingers no
                # longer at the run's ends, as with the schematic's dummies.
                md = _pair(pdk, 4, "moderate", dummies=2)
                schematic = _measured(
                    md, _drawn(md, pdk, *_one_row("MD M1 M2 M2 M1 MD")), pdk_name
                )
                lengths = "equal_diffusion_lengths"
                self.assertLess(rules[lengths].value, plain[lengths].value)
                self.assertAlmostEqual(
                    rules[lengths].value,
                    schematic[lengths].value,
                    delta=0.01,
                    msg="same diffusion lengths, % apart, with the rows' dummies "
                    "(first) and with the schematic's MD (second)",
                )
            with self.subTest(pdk=pdk_name, picture="quad"):
                at_15 = fixture_pdk(pdk_name)
                block = _pair(at_15, 4)
                rules = _measured(block, _drawn(block, at_15, *_quad(1)), pdk_name)
                failing = {r for r, rule in rules.items() if not rule.passed}
                self.assertEqual(failing, {"end_dummies"})
                self.assertEqual(
                    rules["end_dummies"].detail,
                    "at a diffusion's end: 2 of M1's 4 fingers and 2 of M2's 4",
                )
                plain = _measured(block, _drawn(block, at_15, *QUAD), pdk_name)
                self.assertEqual(plain["end_dummies"].value, 8)
                self.assertTrue(rules["compact_placement"].passed)

    def test_ratioed_mirror(self) -> None:
        """A current mirror's `M2 M1 M2`, M2 twice M1: a common centroid,
        but M2's outer fingers have far less diffusion beyond them than M1's
        (about 67 % apart, which SKY130's models turn into -5.8 % of the
        ratio; see proposals/done/matching.md)."""
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            block = _mirror(pdk)
            mirror = 'mirror := row("M2 M1 M2", sd = "up")'
            cell = _drawn(block, pdk, mirror, _TAP)
            rules = _measured(block, cell, pdk_name)
            with self.subTest(pdk=pdk_name):
                self.assertTrue(rules["interdigitation"].passed)
                self.assertFalse(rules["equal_diffusion_lengths"].passed)
                self.assertGreater(rules["equal_diffusion_lengths"].value, 50)

    def test_quad_with_a_row_between(self) -> None:
        """The tail's row between the quad's halves, 2 um from each, puts
        its fingers in the quad's array, and its halves more than 5 um
        apart: still a common centroid, but not compact. The quad's rows,
        8.84 um from their taps there, are beyond sky130A's 6 um, so it
        draws at Magic's 15 um (decisions/rows.md, "A fixture of Ledare's
        whose subject isn't the tap distance ...")."""
        for pdk_name in PDKS:
            pdk = fixture_pdk(pdk_name)
            block = _pair(pdk, 4)
            with self.subTest(pdk=pdk_name):
                cell = _drawn(block, pdk, *QUAD_APART, statements=_APART)
                rules = _measured(block, cell, pdk_name)
                self.assertTrue(rules["common_centroid"].passed)
                self.assertTrue(rules["equal_second_moments"].passed)
                compactness = rules["compact_placement"]
                self.assertFalse(compactness.passed)
                self.assertGreater(compactness.value, 5)
                # The widest gap is between the halves' rows.
                self.assertRegex(
                    compactness.detail,
                    r"^M0's fingers in the group's array; its widest gaps "
                    rf"[\d.]+ um in a row and {compactness.value:.3g} um between "
                    "rows$",
                )
                quad = _measured(block, _drawn(block, pdk, *QUAD), pdk_name)
                self.assertTrue(quad["compact_placement"].passed)
                self.assertLess(quad["compact_placement"].value, 5)


def _mirror(pdk: Pdk) -> Block:
    """An NMOS current mirror, M2 twice M1, a moderate group."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1", core.nmos(w=2000, l=500, fingers=2), d="iin", g="iin", s="vss", b="vss"
    )
    netlist.add(
        "M2",
        core.nmos(w=2000, l=500, fingers=2, multiplier=2),
        d="iout",
        g="iin",
        s="vss",
        b="vss",
    )
    netlist.add_intents(
        *moderate_match(
            (
                "M1",
                "M2",
            )
        )
    )
    return netlist.build("mirror", [inp("iin"), out("iout"), ground("vss")])


# --- Transistors drawn with shapes -------------------------------------------


def _shapes_pair(
    pdk: Pdk, level: Level = "precise", pmos: bool = False, gates: str = "gg"
) -> Block:
    """MA and MB, single fingers 1 um wide and 0.5 um long, their gates on
    `gates`' two letters' nets, drains on a and b, sources on s, a group at
    `level`; NMOS on vss or PMOS on vdd."""
    core = pdk.device_class("core")
    netlist = Netlist()
    bulk = "vdd" if pmos else "vss"
    for name, d, g in (("MA", "a", gates[0]), ("MB", "b", gates[1])):
        device = (core.pmos if pmos else core.nmos)(w=1000, l=500)
        netlist.add(name, device, d=d, g=g, s="s", b=bulk)
    netlist.add_intents(
        *{
            "minimal": minimal_match,
            "moderate": moderate_match,
            "precise": precise_match,
        }[level](
            (
                "MA",
                "MB",
            )
        )
    )
    ports = [inout("a"), inout("b"), *(inp(g) for g in sorted(set(gates)))]
    return netlist.build("shapes", [*ports, inout("s"), ground(bulk)])


def _along_y(
    cell: Cell,
    x: int,
    left: str,
    gate: str,
    right: str,
    y: int = 0,
    width: int = 1000,
    split: bool = False,
) -> None:
    """A finger `width` wide with its gate 0.5 um long along y, at (x, y),
    between diffusion 0.6 um long on `left` and on `right`: its channel
    from x + 0.6 to x + 1.1 um; its gate's poly, where `split`, two
    rectangles that meet halfway along the channel."""
    cell.add("diff", Rect(x, y, x + 600, y + width), left)
    cell.add("diff", Rect(x + 600, y, x + 1100, y + width))
    cell.add("diff", Rect(x + 1100, y, x + 1700, y + width), right)
    if split:
        middle = y + width // 2
        cell.add("poly", Rect(x + 600, y - 300, x + 1100, middle), gate)
        cell.add("poly", Rect(x + 600, middle, x + 1100, y + width + 300), gate)
    else:
        cell.add("poly", Rect(x + 600, y - 300, x + 1100, y + width + 300), gate)


def _along_x(cell: Cell, x: int, below: str, gate: str, above: str) -> None:
    """A finger as `_along_y` draws it, turned: its gate along x."""
    cell.add("diff", Rect(x, 0, x + 1000, 600), below)
    cell.add("diff", Rect(x, 600, x + 1000, 1100))
    cell.add("diff", Rect(x, 1100, x + 1000, 1700), above)
    cell.add("poly", Rect(x - 300, 600, x + 1300, 1100), gate)


def _narrow_pair(pdk: Pdk, fingers: int, fingers_b: int | None = None) -> Block:
    """MA and MB, of `fingers` and `fingers_b` (as many by default) NMOS
    fingers 0.44 um wide, GF180MCU's MP.9 least for a matched pair, and
    0.5 um long, their gates on g, drains on a and b, sources on s, a
    minimal group."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for name, d, n in (("MA", "a", fingers), ("MB", "b", fingers_b or fingers)):
        device = core.nmos(w=440 * n, l=500, fingers=n)
        netlist.add(name, device, d=d, g="g", s="s", b="vss")
    netlist.add_intents(*minimal_match(("MA", "MB")))
    ports = [inout("a"), inout("b"), inp("g"), inout("s"), ground("vss")]
    return netlist.build("narrow", ports)


_SAME = "same_contact_positions"


def _diffusion_cut(pdk: Pdk) -> pdk_pb2.Cut:
    """The PDK's cut to a source's or drain's diffusion."""
    return next(c for c in pdk.descriptor.layout.cuts if "diff" in c.below)


def _contact_places(pdk: Pdk) -> tuple[int, int, int]:
    """Where `_contacts` stands a contact along a 0.44 um gate, from its
    bottom: centred; at its corner, 70 nm from the end; and how far the
    corner one is off centre."""
    size = _diffusion_cut(pdk).size_nm
    corner = 70
    return (440 - size) // 2, corner, abs(corner + size // 2 - 220)


def _contacts(
    block: Block,
    pdk: Pdk,
    fingers: Sequence[tuple[str, int, int] | tuple[str, int, int, tuple[int, ...]]],
    across: int = 600,
) -> dict[str, reports_pb2.MatchingRule]:
    """The rules of `block`'s group, its `fingers` drawn left to right, each
    (device, source's contact, drain's contact, the drain's columns): a
    finger 0.44 um wide, its gate along y, between a source 0.6 um long on
    the left and a drain `across` long on the right, each contact at its
    distance from the bottom of the width, the source's centred across its
    region and the drain's at each column's distance from the gate, or as
    far as the source's where none are given."""
    cut = _diffusion_cut(pdk)
    size = cut.size_nm
    gap = (600 - size) // 2
    cell = Cell(block.name)
    for k, (device, source, drain, *columns) in enumerate(fingers):
        net = {"MA": "a", "MB": "b"}[device]
        x = (1800 + across) * k
        cell.add("diff", Rect(x, 0, x + 600, 440), "s")
        cell.add("diff", Rect(x + 600, 0, x + 1100, 440))
        cell.add("diff", Rect(x + 1100, 0, x + 1100 + across, 440), net)
        cell.add("poly", Rect(x + 600, -300, x + 1100, 740), "g")
        left = x + 600 - gap - size
        cell.add(cut.name, Rect(left, source, left + size, source + size))
        for column in columns[0] if columns else (gap,):
            right = x + 1100 + column
            cell.add(cut.name, Rect(right, drain, right + size, drain + size))
    cell.freeze()
    return _measured(block, cell, pdk.name)


def _two(block: Block, gap: int = 1000, split: bool = False) -> Cell:
    """MA and MB side by side, `gap` nm of diffusion apart, their sources
    outside; MB's gate, where `split`, drawn in two rectangles (`_along_y`)."""
    cell = Cell(block.name)
    _along_y(cell, 0, "s", block.module.netlist.devices[0].mosfet.g, "a")
    _along_y(
        cell,
        1700 + gap,
        "b",
        block.module.netlist.devices[1].mosfet.g,
        "s",
        split=split,
    )
    return cell


def _wired(block: Block, width: int = 400, pin: int = 2200) -> Cell:
    """`_two`'s MA and MB, NMOS, their sources each joined by a contact to
    an m1 strap, down 2 um and along to s's pin at x = `pin`, MA's runs
    0.4 um wide and MB's `width`."""
    cell = _two(block)
    cell.add("nplus", Rect(-200, -200, 4600, 1200))
    for centre, run in ((300, 400), (4100, width)):
        cell.add("contact", Rect(centre - 110, 390, centre + 110, 610), "s")
        cell.add("m1", Rect(centre - 200, 0, centre + 200, 1000), "s")
        cell.add("m1", Rect(centre - run // 2, -2000, centre + run // 2, 0), "s")
        low, high = sorted((centre, pin))
        cell.add("m1", Rect(low - run // 2, -2000 - run, high + run // 2, -2000), "s")
    cell.add("m1", Rect(pin - 200, -2400, pin + 200, -2000), "s")
    cell.pin("s", "m1", Rect(pin - 200, -2400, pin + 200, -2000))
    return cell


def _mirrored_routes(pdk: Pdk) -> tuple[Block, Cell]:
    """MA and MB, NMOS fingers 6.7 um apart, sources on s and drains on d,
    gates on g and h, each net's contacts joined by m1 straps 0.4 um wide,
    2 um down to a run to its pin: s's pin 0.3 um right of MA's source, and
    d's routes those of s reflected in y, the review's cell
    (proposals/done/layout_in_rust.md, step 16g, commit 84205b5f6)."""
    netlist = Netlist()
    core = pdk.device_class("core")
    for name, gate in (("MA", "g"), ("MB", "h")):
        netlist.add(name, core.nmos(w=1000, l=500), d="d", g=gate, s="s", b="vss")
    netlist.add_intents(*moderate_match(("MA", "MB")))
    block = netlist.build(
        "mirrored", [inout("s"), inout("d"), inp("g"), inp("h"), ground("vss")]
    )
    distance, pin, height, width = 6700, 300, 2000, 400
    cell = Cell(block.name)
    for x, gate in ((0, "g"), (distance, "h")):
        cell.add("diff", Rect(x, 0, x + 600, 1000), "s")
        cell.add("diff", Rect(x + 600, 0, x + 1100, 1000))
        cell.add("diff", Rect(x + 1100, 0, x + 1700, 1000), "d")
        cell.add("poly", Rect(x + 600, -300, x + 1100, 1300), gate)
    cell.add("nplus", Rect(-200, -200, distance + 1900, 1200))
    for net, shift in (("s", 0), ("d", 1100)):
        flip = net == "d"

        def placed(x0: int, y0: int, x1: int, y1: int, flip: bool = flip) -> Rect:
            if flip:
                y0, y1 = 1000 - y1, 1000 - y0
            return Rect(x0, y0, x1, y1)

        for x in (300, distance + 300):
            x += shift
            cell.add("contact", placed(x - 110, 390, x + 110, 610), net)
            cell.add("m1", placed(x - 200, 0, x + 200, 1000), net)
            cell.add("m1", placed(x - width // 2, -height, x + width // 2, 0), net)
            low, high = sorted((x, pin + shift))
            cell.add(
                "m1",
                placed(low - width // 2, -height - width, high + width // 2, -height),
                net,
            )
        xp = pin + shift
        cell.add("m1", placed(xp - 200, -height - width - 1000, xp + 200, -height), net)
        cell.pin(
            net,
            "m1",
            placed(xp - 200, -height - width - 1000, xp + 200, -height - width - 600),
        )
    return block, cell


def _ratioed(pdk: Pdk) -> tuple[Block, Cell]:
    """MA, of one finger, and MB, of two, a moderate group, their drains on
    a and b, gates on g and sources on s, drawn with shapes: each source's
    contact strapped down 2 um to an m1 bus along y = -2 um, 0.4 um wide,
    to s's pin at x = 40 um, MA's source 20 um from it and MB's 2 and 38
    um."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add("MA", core.nmos(w=1000, l=500), d="a", g="g", s="s", b="vss")
    netlist.add("MB", core.nmos(w=2000, l=500, fingers=2), d="b", g="g", s="s", b="vss")
    netlist.add_intents(*moderate_match(("MA", "MB")))
    block = netlist.build(
        "ratioed", [inout("a"), inout("b"), inp("g"), inout("s"), ground("vss")]
    )
    cell = Cell(block.name)
    pin = 40_000
    for distance, drain in ((20_000, "a"), (2_000, "b"), (38_000, "b")):
        centre = pin - distance
        _along_y(cell, centre - 300, "s", "g", drain)
        cell.add("nplus", Rect(centre - 500, -200, centre + 1600, 1200))
        cell.add("contact", Rect(centre - 110, 390, centre + 110, 610), "s")
        cell.add("m1", Rect(centre - 200, 0, centre + 200, 1000), "s")
        cell.add("m1", Rect(centre - 200, -2000, centre + 200, 0), "s")
    cell.add("m1", Rect(pin - 38_200, -2400, pin + 200, -2000), "s")
    cell.pin("s", "m1", Rect(pin - 200, -2400, pin + 200, -2000))
    return block, cell


def _gate_pads(
    block: Block, local: bool = True, joined_b: bool = True, split: bool = False
) -> Cell:
    """`_two`'s MA and MB, their gates on g each with a pad of poly above
    its channel, contacted, its m1 running up to g's pin at y = 20 um, MA's
    1 um wide and MB's 0.23 um; MA's gate, where `local`, with a second
    pad below its channel, contacted, under m1 that nothing else joins; and
    MB's m1, where not `joined_b`, stopping short of the pin; MB's gate,
    where `split`, drawn in two rectangles."""
    cell = _two(block, split=split)
    for x0, run, joined in ((600, 1000, True), (3300, 230, joined_b)):
        centre = x0 + 250
        cell.add("poly", Rect(x0, 1300, x0 + 500, 2000), "g")
        cell.add("contact", Rect(centre - 110, 1540, centre + 110, 1760), "g")
        cell.add("m1", Rect(centre - 250, 1400, centre + 250, 1900), "g")
        end = 20_000 if joined else 10_000
        cell.add("m1", Rect(centre - run // 2, 1900, centre + run // 2, end), "g")
    cell.add("m1", Rect(850 - 500, 20_000, 3550 + 115, 20_500), "g")
    cell.pin("g", "m1", Rect(850 - 500, 20_000, 3550 + 115, 20_500))
    if local:
        cell.add("poly", Rect(600, -1000, 1100, -300), "g")
        cell.add("contact", Rect(740, -760, 960, -540), "g")
        cell.add("m1", Rect(600, -900, 1100, -400), "g")
    return cell


def _gate_bar(block: Block, pin: int) -> Cell:
    """`_two`'s MA and MB, 10 um of diffusion apart, their gates on g one
    bar of poly above their channels, contacted over each channel, under
    an m1 strap 0.23 um wide along it to g's pin at x = `pin`."""
    cell = _two(block, gap=10_000)
    cell.add("poly", Rect(600, 1300, 12_800, 1800), "g")
    for centre in (850, 12_550):
        cell.add("contact", Rect(centre - 110, 1440, centre + 110, 1660), "g")
    cell.add("m1", Rect(-2000, 1435, 12_800, 1665), "g")
    cell.pin("g", "m1", Rect(pin - 200, 1435, pin + 200, 1665))
    return cell


def _contacted_bar(block: Block, contact: int) -> Cell:
    """`_two`'s MA and MB, 10 um of diffusion apart, their gates on g one
    bar of poly above their channels, reaching 1.6 um beyond each,
    contacted once, at x = `contact`, under g's pin."""
    cell = _two(block, gap=10_000)
    cell.add("poly", Rect(-1000, 1300, 14_400, 1800), "g")
    cell.add("contact", Rect(contact - 110, 1440, contact + 110, 1660), "g")
    cell.add("m1", Rect(contact - 300, 1350, contact + 300, 1750), "g")
    cell.pin("g", "m1", Rect(contact - 300, 1350, contact + 300, 1750))
    return cell


def _shapes_rules(block: Block, cell: Cell) -> dict[str, reports_pb2.MatchingRule]:
    cell.freeze()
    return _measured(block, cell, "gf180mcuD")


class WaiverTest(unittest.TestCase):
    def test_the_report_names_a_groups_waiver(self) -> None:
        """A precise pair asks for no unrelated conductors. The cell's
        waiver of that keep-off for the pair, as `Layout.finish` records a
        statement of `allow_unrelated_conductors` (`Cell.
        allow_unrelated_conductors`), its members in any order, is named
        with the group, by its reason, which the sign-off table shows; one
        of other members, or none, names nothing."""
        why = "the column of x stands where its contact does"
        pdk = pdk_testing.load("gf180mcuD")
        block = _pair(pdk, 4)
        for waived, allowed in (
            (("M2", "M1"), [("", why)]),
            (("M1", "M0"), []),
            ((), []),
        ):
            with self.subTest(waived=waived):
                placed = placed_rows.rows(
                    block, "matching.stk", pdk, placed_rows.frame_of(*PLAIN)
                )
                if waived:
                    placed.cell.allow_unrelated_conductors = [
                        AllowUnrelatedStatement(waived, why)
                    ]
                placed.cell.freeze()
                (group,) = _report(
                    placed.cell, block.package, pdk.name, status=1
                ).groups
                self.assertEqual([(w.drawing, w.why) for w in group.waivers], allowed)


def _bank(pdk: Pdk) -> Block:
    """Three NMOS devices on one gate, M10, M9 and M2, each a finger 1 um
    wide and 0.5 um long, a minimal group in that order."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for name in ("M10", "M9", "M2"):
        netlist.add(
            name,
            core.nmos(w=1000, l=500),
            d=f"d{name[1:]}",
            g="g",
            s="vss",
            b="vss",
        )
    netlist.add_intents(*minimal_match(("M10", "M9", "M2")))
    return netlist.build(
        "bank", [inp("g"), out("d10"), out("d9"), out("d2"), ground("vss")]
    )


class MembersTest(unittest.TestCase):
    def test_a_group_names_its_members(self) -> None:
        """The report names each group's members as the sign-off table's
        places name devices, in its name's order, so that the table places
        its findings by them: a pair of the top cell, "M1" and "M2"; three
        devices declared as M10, M9 and M2, "M2", "M9" and "M10", by their
        names' letters and numbers, as "M2+M9+M10" orders them. A placed
        block's are named by its path (`test_wire_over_a_block`)."""
        pdk = pdk_testing.load("gf180mcuD")
        pair = _pair(pdk, 2)
        cell = _drawn(pair, pdk, *_one_row("M1 M2 M2 M1"))
        (group,) = matching_program.report(cell, pair.package, pdk).groups
        self.assertEqual((group.name, list(group.members)), ("M1+M2", ["M1", "M2"]))
        bank = _bank(pdk)
        cell = _drawn(bank, pdk, 'bank := row("M10 M9 M2", sd = "up")', _TAP)
        (group,) = matching_program.report(cell, bank.package, pdk).groups
        self.assertEqual(
            (group.name, list(group.members)), ("M2+M9+M10", ["M2", "M9", "M10"])
        )


class ShapesTest(unittest.TestCase):
    """The rules that rows always meet, and metal and wells placed at will,
    on transistors drawn with shapes."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_custom_geometry_checks_only_declared_properties(self) -> None:
        block = _shapes_pair(self.pdk)
        group = next(
            c.match for c in block.module.netlist.intents if c.HasField("match")
        )
        del group.geometry[:]
        del group.electrical[:]
        group.geometry.append(circuit_pb2.MatchGroup.COMMON_CENTROID)
        cell = _two(block)
        report = _report(cell, block.package, self.pdk.name, status=1)
        self.assertEqual(report.groups[0].level, "custom")
        self.assertEqual([r.rule for r in report.groups[0].rules], ["common_centroid"])
        self.assertFalse(report.groups[0].rules[0].passed)
        del group.geometry[:]
        group.electrical.append(circuit_pb2.MatchGroup.WIRING_DROP_MATCH)
        self.assertEqual(
            _report(cell, block.package, self.pdk.name, status=0).groups, []
        )

    def test_unit_devices(self) -> None:
        """A finger drawn narrower than the other is another unit (LVS adds
        up parallel fingers' widths, so it passes them)."""
        block = _shapes_pair(self.pdk)
        rules = _shapes_rules(block, _two(block))
        self.assertTrue(rules["unit_devices"].passed)
        self.assertEqual(rules["unit_devices"].detail, "every finger 1 x 0.5 um")
        cell = Cell(block.name)
        _along_y(cell, 0, "s", "g", "a")
        _along_y(cell, 2700, "b", "g", "s", width=900)
        rule = _shapes_rules(block, cell)["unit_devices"]
        self.assertFalse(rule.passed)
        self.assertAlmostEqual(rule.value, 0.1)
        self.assertEqual(
            rule.detail,
            "fingers of 2 sizes, W x L: 1 x 0.5 um (1 of MA); 0.9 x 0.5 um (1 of MB)",
        )

    def test_gate_direction(self) -> None:
        block = _shapes_pair(self.pdk)
        cell = Cell(block.name)
        _along_y(cell, 0, "s", "g", "a")
        _along_x(cell, 3000, "b", "g", "s")
        rule = _shapes_rules(block, cell)["gate_direction"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.detail, "gates along y: 1 of MA; along x: 1 of MB")

    def test_distance(self) -> None:
        """Members whose nearest fingers are 20 um apart or less are joined;
        a gap of 5 um or more in a row is no compact array."""
        block = _shapes_pair(self.pdk)
        near = _shapes_rules(block, _two(block, gap=6000))
        self.assertTrue(near["proximity"].passed)
        self.assertAlmostEqual(near["proximity"].value, 7.2)
        self.assertFalse(near["compact_placement"].passed)
        self.assertAlmostEqual(near["compact_placement"].value, 7.2)
        self.assertTrue(_shapes_rules(block, _two(block))["compact_placement"].passed)
        far = _shapes_rules(block, _two(block, gap=20000))
        self.assertFalse(far["proximity"].passed)
        self.assertEqual(far["proximity"].detail, "their nearest fingers 21.2 um apart")

    def test_rows_apart(self) -> None:
        """Rows more than 5 um apart, with nothing between them, are no
        compact array either."""
        block = _shapes_pair(self.pdk)
        cell = Cell(block.name)
        _along_y(cell, 0, "s", "g", "a")
        _along_y(cell, 0, "b", "g", "s", y=7000)
        rules = _shapes_rules(block, cell)
        self.assertTrue(rules["proximity"].passed)
        compactness = rules["compact_placement"]
        self.assertFalse(compactness.passed)
        self.assertAlmostEqual(compactness.value, 6)
        self.assertEqual(
            compactness.detail,
            "nothing else in the group's array; its widest gaps 0 um in a row and "
            "6 um between rows",
        )

    def test_metal_over_the_gates(self) -> None:
        """Another net's column over one member's gate falls short of the
        same metal and of no unrelated conductors; beside it, of neither. A
        column of the members' own gate net over each falls short of
        neither, and over one, of the same metal only."""
        block = _shapes_pair(self.pdk)

        def with_metal(*columns: tuple[str, int]) -> dict[str, bool]:
            cell = _two(block)
            for net, x in columns:
                cell.add("m3", Rect(x, -1000, x + 300, 2000), net)
            return _verdicts(_shapes_rules(block, cell))

        # MA's channel is from x = 0.6 to 1.1 um, MB's from 3.3 to 3.8 um.
        over = with_metal(("x", 700))
        self.assertFalse(over["equal_metal_coverage"])
        self.assertFalse(over["no_unrelated_conductors"])
        beside = with_metal(("x", 1300))
        self.assertTrue(beside["equal_metal_coverage"])
        self.assertTrue(beside["no_unrelated_conductors"])
        own = with_metal(("g", 700), ("g", 3400))
        self.assertTrue(own["equal_metal_coverage"])
        self.assertTrue(own["no_unrelated_conductors"])
        one = with_metal(("g", 700))
        self.assertFalse(one["equal_metal_coverage"])
        self.assertTrue(one["no_unrelated_conductors"])
        # Other nets over both: each member with the nets over it, so that
        # a pair under different nets shows.
        cell = _two(block)
        cell.add("m3", Rect(700, -1000, 1000, 2000), "x")
        cell.add("m4", Rect(3300, -1000, 3800, 2000), "y")
        cell.add("m3", Rect(3500, -1000, 3800, 2000), "a")
        self.assertEqual(
            _shapes_rules(block, cell)["no_unrelated_conductors"].detail,
            "100 % of MB's gate area under m3 of a and m4 of y, and 60 % of MA's "
            "under m3 of x",
        )

    def test_no_mim_above_the_gates(self) -> None:
        """GF180MCU's G.MIM: a MIM's top plate over both members' gates falls
        short of no MIM above, though it covers them alike, which the same
        metal passes; one beside them passes both. A group that doesn't ask
        for it, a custom set without `NO_MIM_ABOVE`, isn't held to it. A top
        plate drawn alone, over no bottom plate, is no capacitor that the
        nets' wiring can be read with, as the electromigration check reads
        it, so the group asks for every rule but the same wiring, and a
        group that asks for it too has the report say why it can't be
        measured."""
        block = _shapes_pair(self.pdk)
        next(
            c.match for c in block.module.netlist.intents if c.HasField("match")
        ).geometry.remove(circuit_pb2.MatchGroup.EQUAL_WIRING)

        def with_plate(x: int) -> dict[str, reports_pb2.MatchingRule]:
            cell = _two(block)
            cell.add(MIM, Rect(x, -1000, x + 5000, 2000), "c")
            return _shapes_rules(block, cell)

        # Both channels, from x = 0.6 to 1.1 um and from 3.3 to 3.8 um.
        over = with_plate(0)
        self.assertTrue(over["equal_metal_coverage"].passed)
        self.assertFalse(over[NO_MIM].passed)
        self.assertEqual(over[NO_MIM].value, 100)
        self.assertEqual(
            over[NO_MIM].detail,
            "a MIM's top plate (capm) over 100 % of MA's gate area and 100 % of MB's",
        )
        beside = with_plate(5000)
        self.assertTrue(beside[NO_MIM].passed)
        self.assertEqual(beside[NO_MIM].detail, "no MIM over the gates")
        group = next(
            c.match for c in block.module.netlist.intents if c.HasField("match")
        )
        group.geometry.remove(circuit_pb2.MatchGroup.NO_MIM_ABOVE)
        self.assertNotIn(NO_MIM, with_plate(0))
        self.assertIn("equal_metal_coverage", with_plate(0))
        # A group that asks for the same wiring too: the report can't read
        # the nets, and says why, as the electromigration check would.
        whole = _shapes_pair(self.pdk)
        cell = _two(whole)
        cell.add(MIM, Rect(0, -1000, 5000, 2000), "c")
        cell.freeze()
        report = _report(cell, whole.package, self.pdk.name, status=1)
        self.assertIn("its bottom plate", report.error)

    def test_same_wiring(self) -> None:
        """GF180MCU's MP.6: MA's and MB's sources wired alike to s's pin, on
        the axis between them, pass the same wiring, each member's wiring its
        resistance to the pin from its contact, the contact's with it. MB's
        runs half as wide, or the pin moved 1.8 um towards MA, so that MB's
        run is that much longer and MA's shorter, fall short, more than 10 %
        apart; at three quarters of the width, or the pin moved 1.4 um, they
        are within it, though not alike."""
        block = _shapes_pair(self.pdk, level="moderate")

        def rule(width: int = 400, pin: int = 2200) -> reports_pb2.MatchingRule:
            return _shapes_rules(block, _wired(block, width, pin))[SAME_WIRING]

        alike = rule()
        self.assertTrue(alike.passed)
        self.assertLess(alike.value, 1e-6)
        self.assertEqual(alike.limit, 10)
        self.assertRegex(
            alike.detail,
            r"^each member's wiring on s to its pin, its fingers in parallel, per "
            r"finger: MA's ([\d.]+) and MB's \1 ohms",
        )
        for width, pin, passed in (
            (200, 2200, False),
            (400, 400, False),
            (300, 2200, True),
            (400, 800, True),
        ):
            with self.subTest(width=width, pin=pin):
                found = rule(width, pin)
                self.assertEqual(found.passed, passed)
                self.assertGreater(found.value, 1)
                self.assertEqual(found.value > 10, not passed)

    def test_same_wiring_weighs_units_in_parallel(self) -> None:
        """A member's units are in parallel to the node, so its wiring per
        unit is their harmonic mean (wiring_tests.rs holds the mean): MA's
        one finger as far from s's pin as the mean of MB's two, one near it
        and one far, which their mean would pass as alike, falls short."""
        block, cell = _ratioed(self.pdk)
        rule = _shapes_rules(block, cell)[SAME_WIRING]
        self.assertFalse(rule.passed, rule.detail)
        self.assertGreater(rule.value, 10)
        self.assertIn("MA's", rule.detail)

    def test_a_gate_pad_joined_by_its_poly(self) -> None:
        """MA's gate has two contacts: one on a pad whose metal runs to g's
        pin, one on a pad whose metal joins nothing but through the gate's
        poly. The poly joins them, so MA is compared, against MB, whose
        gate's run to the pin is far narrower, and falls short; without the
        second pad, the same. MB's gate with no metal to the pin, where MA's
        has some, is a net that the network can't follow: not measured,
        which fails."""
        block = _shapes_pair(self.pdk, level="moderate")
        both = _shapes_rules(block, _gate_pads(block))[SAME_WIRING]
        self.assertFalse(both.passed, both.detail)
        self.assertIn("on g to its pin", both.detail)
        alone = _shapes_rules(block, _gate_pads(block, local=False))[SAME_WIRING]
        self.assertAlmostEqual(alone.value, both.value, delta=0.5)
        apart = _shapes_rules(block, _gate_pads(block, joined_b=False))[SAME_WIRING]
        self.assertFalse(apart.passed)
        self.assertIn("1 of MB's 1 fingers", apart.detail)
        self.assertIn("isn't measured", apart.detail)

    def test_a_bar_of_poly_is_wiring(self) -> None:
        """MA's and MB's gates are one bar of poly, meshed: each finger's
        gate enters it over its own channel, and the bar is wiring. Joined
        by a contact over each channel to an m1 strap, the strap fed from
        MA's end, MB's gate 11.7 um further along it, falls short; fed from
        the middle, the two are alike (within the quadtree's <0.5% anchor
        shift from the strap's dead-end tail). Contacted at the bar's
        end beyond MA alone, MB's gate is 11.7 um further along the poly and
        falls short, which no contact of its own would show; contacted
        between them, they are alike."""
        block = _shapes_pair(self.pdk, level="moderate")

        def rule(cell: Cell) -> reports_pb2.MatchingRule:
            return _shapes_rules(block, cell)[SAME_WIRING]

        end = rule(_gate_bar(block, -1800))
        self.assertFalse(end.passed, end.detail)
        self.assertIn("on g to its pin", end.detail)
        middle = rule(_gate_bar(block, 6700))
        self.assertTrue(middle.passed, middle.detail)
        self.assertLess(middle.value, 0.5)
        one_end = rule(_contacted_bar(block, -500))
        self.assertFalse(one_end.passed, one_end.detail)
        self.assertGreater(one_end.value, 50)
        between = rule(_contacted_bar(block, 6700))
        self.assertTrue(between.passed, between.detail)
        self.assertLess(between.value, 1e-6)

    def test_tied_nets_name_the_first(self) -> None:
        """Two fingers 6.7 um apart, their sources' and drains' routes to
        their pins congruent, the drains' reflected in y: both nets fall
        short alike, to the solve's rounding, and the words name the first,
        d, whatever the last bits say (decisions/signoff.md, "Of tied
        places, the first is named, ...")."""
        block, cell = _mirrored_routes(self.pdk)
        rule = _shapes_rules(block, cell)[SAME_WIRING]
        self.assertFalse(rule.passed, rule.detail)
        self.assertAlmostEqual(rule.value, 16.873, places=3)
        self.assertIn("each member's wiring on d to its pin", rule.detail)

    def test_degenerate_sheets_in_scipys_words(self) -> None:
        """A sign-off file whose sheet of poly is infinite leaves the gates'
        net's matrix, whose pads the poly joins, with no finite factor,
        refused in SciPy's words, as its LU refused it; one of nought or NaN
        ohms gives no resistance of poly, which the report's error says, as
        the check's program reads the file (matching_report.rs's `poly_ohms`)."""
        block = _shapes_pair(self.pdk, level="moderate")
        cell = _gate_pads(block)
        cell.freeze()

        def report(sheet: float) -> reports_pb2.MatchingReport:
            resistance = signoff_lib.poly_resistance(self.pdk)
            assert resistance is not None
            resistance.typical.value = sheet
            return matching_program.report(
                cell, block.package, self.pdk, poly_resistance=resistance
            )

        # An infinite sheet, and one so thin that its conductance is
        # infinite, the nought that a sign-off file can state.
        for sheet in (float("inf"), 5e-324):
            with (
                self.subTest(sheet=sheet),
                self.assertRaisesRegex(RuntimeError, "^Factor is exactly singular$"),
            ):
                report(sheet)
        for sheet in (0.0, float("nan")):
            with self.subTest(sheet=sheet):
                self.assertEqual(
                    report(sheet).error,
                    "gf180mcuD's sign-off file gives no resistance of poly "
                    "(signoff.poly_resistance), by which the same wiring meshes a "
                    "net's poly",
                )

    def test_a_gate_drawn_in_pieces(self) -> None:
        """A gate whose poly is two rectangles that meet along its channel
        enters the poly over its whole channel, as one drawn whole does: MB's
        gate so drawn measures as it does whole, not as a gate that enters
        through the first rectangle's half of the channel, the rest of the
        channel's poly counted as wiring."""
        block = _shapes_pair(self.pdk, level="moderate")
        whole = _shapes_rules(block, _gate_pads(block, local=False))[SAME_WIRING]
        split = _shapes_rules(block, _gate_pads(block, local=False, split=True))[
            SAME_WIRING
        ]
        self.assertFalse(whole.passed, whole.detail)
        self.assertFalse(split.passed, split.detail)
        # Within what meshing two shapes rather than one moves (20.2 % and
        # 21.7 %), where its half channel put it at 44.9 %.
        self.assertAlmostEqual(split.value, whole.value, delta=2)

    def test_same_wiring_compares_what_the_members_share(self) -> None:
        """Where the metal joins no member to its net's node, as in a cell
        not routed, nothing is compared, and the rule says so; the nets
        that the members share there are wiring_tests.rs's."""
        block = _shapes_pair(self.pdk, level="moderate")
        unrouted = _two(block)
        unrouted.add("m1", Rect(0, -3000, 400, -2600), "s")
        unrouted.pin("s", "m1", Rect(0, -3000, 400, -2600))
        found = _shapes_rules(block, unrouted)[SAME_WIRING]
        self.assertTrue(found.passed)
        self.assertEqual(
            found.detail,
            "nothing but the members on g; no wiring that joins them to s",
        )

    def test_non_minimum_size(self) -> None:
        """GF180MCU's MP.9, by gf180mcuD's sign-off file: fingers 0.5 um long,
        1.79 times its least, 0.28 um, fall short of twice the least; at a
        multiple of 1.5 they pass, the nearest their L. Where the PDK states
        no multiple, the report has no such rule."""
        block = _shapes_pair(self.pdk, level="moderate")
        cell = _two(block)
        cell.freeze()
        answer = signoff_lib.answers(self.pdk).matching.sizes
        self.assertEqual(answer.least_multiple, 2)

        def rule(multiple: float | None) -> list[reports_pb2.MatchingRule]:
            filled = None
            if multiple is not None:
                answers = signoff_pb2.HazardAnswers()
                answers.matching.sizes.least_multiple = multiple
                filled = check_estimates.Filled(answers, ())
            report = matching_program.report(
                cell, block.package, self.pdk, filled=filled
            )
            (group,) = report.groups
            return [r for r in group.rules if r.rule == NON_MINIMUM]

        (short,) = rule(2)
        self.assertFalse(short.passed)
        self.assertAlmostEqual(short.value, 500 / 280)
        self.assertEqual(short.limit, 2)
        self.assertEqual(
            short.detail,
            "the L of MA and MB, 0.5 um, 1.79 times the least, 0.28 um: below 2 times",
        )
        (meets,) = rule(1.5)
        self.assertTrue(meets.passed)
        self.assertIn("the nearest, MA's L 0.5 um, 1.79 times 0.28 um", meets.detail)
        self.assertEqual(rule(None), [])
        sky130 = pdk_testing.load("sky130A")
        self.assertNotEqual(
            signoff_lib.answers(sky130).matching.sizes.WhichOneof("answer"),
            "least_multiple",
        )

    def test_the_answers_sizes_and_their_estimate(self) -> None:
        """The non-minimum size holds the groups to the answers' multiple,
        as the PDK's answers file of the check fills it (`answers`): on
        gf180mcuD, its sign-off file's; on sky130A, Ledare's estimate, which
        the report names, with the one group that it held, and the rule by
        it."""
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                block = _shapes_pair(pdk, level="moderate")
                cell = _two(block)
                cell.freeze()
                report = matching_program.report(
                    cell, block.package, pdk, filled=matching_program.answers(pdk)
                )
                # The whole report, the Python's, its rule's value, limit,
                # verdict and detail and the estimate's record among it.
                self.assertEqual(report, _golden(f"sized_{name}"))
                (group,) = report.groups
                (rule,) = (r for r in group.rules if r.rule == NON_MINIMUM)
                if name == "gf180mcuD":
                    self.assertEqual(list(report.estimated), [])
                    self.assertEqual(rule.estimate, "")
                    continue
                (estimated,) = report.estimated
                self.assertEqual(estimated.held, 1)
                self.assertEqual(rule.estimate, estimated.estimate)
                self.assertEqual(estimated.estimate, "estimated_matched_sizes")

    def test_a_rule_that_the_pdk_doesn_t_measure_isn_t_asked(self) -> None:
        """Where the PDK states no multiple of the least, as sky130A, the
        non-minimum size isn't measured, and a group that meets every other
        rule of its level meets the level; where it is measured, a group
        that falls short of it meets the level below
        (matching_rules.py's `meets`, as the report's crate holds it)."""
        passing = {
            rule: True
            for rule, level in matching_rules.RULES.items()
            if level in ("minimal", "moderate") and rule != NON_MINIMUM
        }
        self.assertEqual(
            matching_rules.meets(passing, "moderate", (NON_MINIMUM,)), "moderate"
        )
        self.assertEqual(matching_rules.meets(passing, "moderate"), "minimal")
        short = {**passing, NON_MINIMUM: False}
        self.assertEqual(matching_rules.meets(short, "moderate"), "minimal")

    def test_a_strip_or_a_plate_in_the_array(self) -> None:
        """A resistor's strip, or a MIM's plate, between a pair's fingers is
        another device in its array, as MP.11 asks of every device."""
        core = self.pdk.device_class("core")
        poly = self.pdk.resistor_class("poly_high").resistor(l=units.um(2))
        mim = self.pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(6))
        for part, drawn_with, noun in (
            (poly, self._strip, "strips"),
            (mim, self._plate, "plates"),
        ):
            netlist = Netlist()
            for name, d in (("MA", "a"), ("MB", "b")):
                netlist.add(name, core.nmos(w=1000, l=500), d=d, g="g", s="s", b="vss")
            netlist.add(
                "X",
                part,
                **(
                    {"a": "s", "b": "x", "body": "vss"}
                    if part is poly
                    else {"a": "s", "b": "x"}
                ),
            )
            netlist.add_intents(*precise_match(("MA", "MB")))
            block = netlist.build(
                "between",
                [
                    inout("a"),
                    inout("b"),
                    inp("g"),
                    inout("s"),
                    inout("x"),
                    ground("vss"),
                ],
            )
            cell = Cell(block.name)
            _along_y(cell, 0, "s", "g", "a")
            _along_y(cell, 20000, "b", "g", "s")
            drawn_with(cell, 9000)
            with self.subTest(noun=noun):
                rule = _shapes_rules(block, cell)["compact_placement"]
                self.assertFalse(rule.passed)
                self.assertTrue(
                    rule.detail.startswith(f"X's {noun} in the group's array"),
                    rule.detail,
                )

    @staticmethod
    def _strip(cell: Cell, x: int) -> None:
        """A strip of X, from s to x, its body 1 um wide at `x`."""
        cell.add("resistor", Rect(x, -500, x + 1000, 1500))
        cell.add("poly", Rect(x, -1500, x + 1000, -500), "x")
        cell.add("poly", Rect(x, 1500, x + 1000, 2500), "s")

    @staticmethod
    def _plate(cell: Cell, x: int) -> None:
        """A top plate of X, of s, over a bottom plate of x, at `x`."""
        cell.add("capm", Rect(x, -2500, x + 6000, 3500), "s")
        cell.add("m4", Rect(x - 600, -3100, x + 6600, 4100), "x")

    def test_same_well(self) -> None:
        """GF180MCU's MP.13, asked by every preset: a PMOS pair's fingers in
        one connected n-well, its shapes overlapping or touching, or an NMOS
        pair's both in none, meet the same well; a pair in two n-wells apart
        falls short, as do a finger across a well's edge and a pair with one
        finger in an n-well and one in none, though DRC would refuse the
        last two too. A group that doesn't ask for it, a custom set without
        `SAME_WELL`, isn't held to it."""
        block = _shapes_pair(self.pdk, level="minimal", pmos=True)

        def with_well(*wells: Rect) -> dict[str, reports_pb2.MatchingRule]:
            # The channels, from x = 0.6 to 1.1 um and from 3.3 to 3.8 um,
            # y = 0 to 1 um.
            cell = _two(block)
            for well in wells:
                cell.add("nwell", well, "vdd")
            return _shapes_rules(block, cell)

        # One well; two that overlap; two that touch along an edge.
        for wells in (
            [Rect(-2000, -3000, 6400, 4000)],
            [Rect(-2000, -3000, 2600, 4000), Rect(2000, -3000, 6400, 4000)],
            [Rect(-2000, -3000, 2200, 4000), Rect(2200, -3000, 6400, 4000)],
        ):
            with self.subTest(wells=wells):
                rules = with_well(*wells)
                self.assertEqual(
                    list(rules)[-2:], ["same_well", "same_contact_positions"]
                )
                self.assertTrue(rules["same_well"].passed)
                self.assertEqual(
                    rules["same_well"].detail, "every finger in one n-well"
                )
        # Three wells, A around MA, C around MB, apart below y = 2 um, and
        # B between them above it, touching both: one well, transitively.
        rules = with_well(
            Rect(-2000, -3000, 1500, 4000),
            Rect(1500, 2000, 2700, 4000),
            Rect(2700, -3000, 6400, 4000),
        )
        self.assertTrue(rules["same_well"].passed)
        self.assertEqual(rules["same_well"].value, 0)
        self.assertEqual(rules["same_well"].detail, "every finger in one n-well")
        # Two wells 0.6 um apart, each around one finger.
        rules = with_well(Rect(-2000, -3000, 1900, 4000), Rect(2500, -3000, 6400, 4000))
        self.assertFalse(rules["same_well"].passed)
        self.assertEqual(rules["same_well"].value, 1)
        self.assertEqual(
            rules["same_well"].detail,
            "fingers in 2 n-wells: 1 in one (1 of MA), 1 in another (1 of MB)",
        )
        # The well's left edge across MA's channel.
        rules = with_well(Rect(800, -3000, 6400, 4000))
        self.assertFalse(rules["same_well"].passed)
        self.assertEqual(rules["same_well"].value, 1)
        self.assertEqual(
            rules["same_well"].detail,
            "fingers in an n-well: 1 of MB; across an n-well's edge: 1 of MA",
        )
        self.assertTrue(rules["unit_devices"].passed)
        # MB in a well, MA in none.
        rules = with_well(Rect(2000, -3000, 6400, 4000))
        self.assertFalse(rules["same_well"].passed)
        self.assertEqual(
            rules["same_well"].detail,
            "fingers in an n-well: 1 of MB; in no n-well: 1 of MA",
        )
        nmos = _shapes_pair(self.pdk, level="minimal")
        rule = _shapes_rules(nmos, _two(nmos))["same_well"]
        self.assertTrue(rule.passed)
        self.assertEqual(rule.detail, "every finger in no n-well")
        group = next(
            c.match for c in block.module.netlist.intents if c.HasField("match")
        )
        group.geometry.remove(circuit_pb2.MatchGroup.SAME_WELL)
        self.assertNotIn("same_well", with_well(Rect(800, -3000, 6400, 4000)))

    def test_same_contact_positions(self) -> None:
        """GF180MCU's DFM.10, asked by every preset, on both PDKs: a pair at
        MP.9's least width, 0.44 um, each finger's source and drain with one
        contact, meets the same contact positions where every contact is
        centred along the gate, or every one stands as far off it; a
        contact at one member's drain's corner, 70 nm from its end, falls
        short, 40 nm off centre on gf180mcuD, though it meets G20's contact
        coverage; one 10 nm off centre meets it, the tolerance. One corner
        contact among a member's two drains falls short by its own offset,
        where the members' means would be half of it apart. A group
        without `SAME_CONTACT_POSITIONS` isn't held to it."""
        for name in PDKS:
            pdk = pdk_testing.load(name)
            c, corner, off = _contact_places(pdk)
            block = _narrow_pair(pdk, 1)
            with self.subTest(pdk=name):
                rules = _contacts(block, pdk, [("MA", c, c), ("MB", c, c)])
                self.assertEqual(list(rules)[-1], "same_contact_positions")
                rule = rules["same_contact_positions"]
                self.assertTrue(rule.passed, rule.detail)
                self.assertEqual(rule.value, 0)
                self.assertAlmostEqual(rule.limit, 0.01)
                # Every contact as far off centre: alike.
                every = [("MA", corner, corner), ("MB", corner, corner)]
                self.assertTrue(_contacts(block, pdk, every)[_SAME].passed)
                # MA's drain's contact at its corner.
                rule = _contacts(block, pdk, [("MA", c, corner), ("MB", c, c)])[_SAME]
                self.assertFalse(rule.passed)
                self.assertAlmostEqual(rule.value, off / 1000)
                self.assertEqual(
                    rule.detail,
                    "drains' offset of the contacts from the middle of the gate's "
                    f"width: MA's {off / 1000:g} um where MB's is 0 um, "
                    f"{off / 1000:g} um apart",
                )
                # 10 nm off centre: within the tolerance; 15 nm: beyond it.
                rule = _contacts(block, pdk, [("MA", c, c + 10), ("MB", c, c)])[_SAME]
                self.assertTrue(rule.passed, rule.detail)
                rule = _contacts(block, pdk, [("MA", c, c + 15), ("MB", c, c)])[_SAME]
                self.assertFalse(rule.passed)
                # One corner among MA's two drains.
                pair = _narrow_pair(pdk, 2)
                rule = _contacts(
                    pair,
                    pdk,
                    [("MA", c, c), ("MA", c, corner), ("MB", c, c), ("MB", c, c)],
                )[_SAME]
                self.assertFalse(rule.passed)
                self.assertAlmostEqual(rule.value, off / 1000)
                group = next(
                    c.match for c in block.module.netlist.intents if c.HasField("match")
                )
                group.geometry.remove(circuit_pb2.MatchGroup.SAME_CONTACT_POSITIONS)
                self.assertNotIn(
                    _SAME, _contacts(block, pdk, [("MA", c, corner), ("MB", c, c)])
                )

    def test_same_contact_positions_compares_sources_and_drains_apart(
        self,
    ) -> None:
        """MA's source contact centred and its drain's 40 nm off centre,
        MB's the other way round: each member's sides, taken together, are
        0 and 40 nm off centre, alike, but their drains differ, DFM.10's
        case, so the pair falls short; with both drains off centre alike,
        it doesn't."""
        for name in PDKS:
            pdk = pdk_testing.load(name)
            c, _, _ = _contact_places(pdk)
            block = _narrow_pair(pdk, 1)
            with self.subTest(pdk=name):
                rule = _contacts(block, pdk, [("MA", c, c + 40), ("MB", c + 40, c)])[
                    _SAME
                ]
                self.assertFalse(rule.passed)
                self.assertAlmostEqual(rule.value, 0.04)
                self.assertTrue(rule.detail.startswith("drains' offset"), rule.detail)
                rule = _contacts(block, pdk, [("MA", c, c + 40), ("MB", c, c + 40)])[
                    _SAME
                ]
                self.assertTrue(rule.passed, rule.detail)

    def test_same_contact_positions_counts_the_contacts(self) -> None:
        """Two columns of contacts across a drain against three, the nearest
        where it was: along the gate and from it to the nearest, alike, but
        their number and resistance differ, so the pair falls short, as it
        does with two columns each, one member's second a column further
        out; three columns each meet it. No other rule holds a matched
        transistor group's contacts' number (G17's is a tap row's)."""
        for name in PDKS:
            pdk = pdk_testing.load(name)
            cut = _diffusion_cut(pdk)
            c, _, _ = _contact_places(pdk)
            pitch = cut.size_nm + cut.space_nm
            two, three = (150, 150 + pitch), (150, 150 + pitch, 150 + 2 * pitch)
            further = (150, 150 + 2 * pitch)
            block = _narrow_pair(pdk, 1)

            def rule(
                a: tuple[int, ...], b: tuple[int, ...], block: Block = block
            ) -> reports_pb2.MatchingRule:
                fingers = [("MA", c, c, a), ("MB", c, c, b)]
                return _contacts(block, pdk, fingers, across=1700)[_SAME]

            with self.subTest(pdk=name):
                found = rule(two, three)
                self.assertFalse(found.passed)
                self.assertEqual(
                    found.detail,
                    "drains' number of contacts: MB's 3 where MA's is 2",
                )
                found = rule(two, further)
                self.assertFalse(found.passed)
                self.assertAlmostEqual(found.value, pitch / 1000)
                self.assertIn("farthest contact", found.detail)
                self.assertTrue(rule(three, three).passed)

    def test_same_contact_positions_compares_whole_distributions(self) -> None:
        """A ratioed pair, MA of two fingers and MB of three: MA's drains
        0 and 40 nm off centre, MB's 0, 40 and 40 nm. Sampled at MB's three
        quantiles, both read 0, 40 and 40 nm, and so did every side taken
        together, but a third of MB's drains are off centre where half of
        MA's are, which their whole distributions show: the pair falls
        short. MA's two against four fingers, half of each off centre,
        meets it."""
        for name in PDKS:
            pdk = pdk_testing.load(name)
            c, _, _ = _contact_places(pdk)
            with self.subTest(pdk=name):
                ma = [("MA", c, c), ("MA", c, c + 40)]
                rule = _contacts(
                    _narrow_pair(pdk, 2, 3),
                    pdk,
                    [*ma, ("MB", c, c), ("MB", c, c + 40), ("MB", c, c + 40)],
                )[_SAME]
                self.assertFalse(rule.passed)
                self.assertAlmostEqual(rule.value, 0.04)
                rule = _contacts(
                    _narrow_pair(pdk, 2, 4),
                    pdk,
                    [*ma, *(("MB", c, c + 40 * (k % 2)) for k in range(4))],
                )[_SAME]
                self.assertTrue(rule.passed, rule.detail)

    def test_narrow_flared_and_stepped_contact_positions(self) -> None:
        """Finished-cell matching check on gf180mcuD for narrow flared outer
        ends and default-spacing Case A steps (one 280 nm-long finger per
        group, shared gate net, no added head_spacing constraint) where a
        matched narrow device shares diffusion with an unmatched wide neighbor:
        - 220 ~ 700 nm ordinary: outer source (count=1, offset=70 nm,
          widest=70 nm, gap=180 nm) and shared Case A drain (count=1,
          offset=240 nm, widest=220 nm, gap=225 nm);
        - 220 ~ 830 nm butted: outer source (count=1, offset=100 nm,
          widest=100 nm, gap=210 nm) and shared Case A drain (count=1,
          offset=305 nm, widest=220 nm, gap=260 nm);
        - 420 ~ 1500 nm ordinary (unchanged straight regression): outer source
          (count=1, offset=0 nm, widest=100 nm, gap=150 nm) and shared drain
          (count=1, offset=70 nm, widest=170 nm, gap=225 nm)."""
        pdk = pdk_testing.load("gf180mcuD")
        core = pdk.device_class("core")
        length = core.min_length_nm
        self.assertEqual(length, 280)

        cases = [
            # (label, narrow_w, wide_w, butted,
            #  src=(y0, y1, gap, offset_str, widest_str, gap_str),
            #  drn=(y0, y1, gap, offset_str, widest_str, gap_str))
            (
                "220_700_ordinary",
                220,
                700,
                False,
                (70, 290, 180, "0.07 um", "0.07 um", "0.18 um"),
                (240, 460, 225, "0.24 um", "0.22 um", "0.225 um"),
            ),
            (
                "220_830_butted",
                220,
                830,
                True,
                (100, 320, 210, "0.1 um", "0.1 um", "0.21 um"),
                (305, 525, 260, "0.305 um", "0.22 um", "0.26 um"),
            ),
            (
                "420_1500_straight",
                420,
                1500,
                False,
                (100, 320, 150, "0 um", "0.1 um", "0.15 um"),
                (170, 390, 225, "0.07 um", "0.17 um", "0.225 um"),
            ),
        ]

        for label, narrow_w, wide_w, butted, src_exp, drn_exp in cases:
            with self.subTest(case=label):
                # 1. Complete finished cell with identical stepped rows for MA
                # and MB: passes same_contact_positions with 0 nm spread.
                netlist_pair = Netlist()
                s_a = "vss" if butted else "sa"
                s_b = "vss" if butted else "sb"
                d_r1 = "dr1"
                d_r2 = "dr2"
                netlist_pair.add(
                    "MA",
                    core.nmos(w=narrow_w, l=length),
                    d="j1",
                    g="g1",
                    s=s_a,
                    b="vss",
                )
                netlist_pair.add(
                    "MR1",
                    core.nmos(w=wide_w, l=length),
                    d=d_r1,
                    g="g1",
                    s="j1",
                    b="vss",
                )
                netlist_pair.add(
                    "MB",
                    core.nmos(w=narrow_w, l=length),
                    d="j2",
                    g="g2",
                    s=s_b,
                    b="vss",
                )
                netlist_pair.add(
                    "MR2",
                    core.nmos(w=wide_w, l=length),
                    d=d_r2,
                    g="g2",
                    s="j2",
                    b="vss",
                )
                netlist_pair.add_intents(*minimal_match(("MA", "MB")))
                ports_pair = [
                    inout(n) for n in sorted(set(netlist_pair.nets) - {"vss"})
                ] + [ground("vss")]
                block_pair = netlist_pair.build(f"pair_{label}", ports_pair)
                butt = ", butted = True" if butted else ""
                drawing_pair = finish_placed.rows(
                    block_pair,
                    f"pair_{label}.stk",
                    pdk,
                    finish_placed.frame_of(
                        't0 := rail(net("vss"))',
                        f'r1 := row("MA ~ MR1", sd = "up"{butt})',
                        't1 := rail(net("vss"))',
                        f'r2 := row("MB ~ MR2", sd = "up"{butt})',
                    ),
                )
                tech = Tech(pdk)
                w_m1 = tech.width("m1")
                t0_rail = drawing_pair.pins["t0.rail"].rect
                t1_rail = drawing_pair.pins["t1.rail"].rect
                extra: list[Shape] = []
                for key, shape in drawing_pair.pins.items():
                    if key.startswith(("t0.", "t1.")):
                        continue
                    row_name, net = key.split(".")[0], key.split(".")[1]
                    if net == "vss":
                        rail_r = t0_rail if row_name == "r1" else t1_rail
                        extra += finish_placed.wire(
                            tech,
                            "vss",
                            "m1",
                            (shape.rect.cx, shape.rect.y0 + w_m1 // 2),
                            (shape.rect.cx, rail_r.cy),
                        )
                    else:
                        drawing_pair.pin(net, "m1", shape.rect)
                x_join = max(s.rect.x1 for s in drawing_pair.shapes) + 1000
                for r in (t0_rail, t1_rail):
                    extra += finish_placed.wire(
                        tech, "vss", "m1", (r.x1 - w_m1 // 2, r.cy), (x_join, r.cy)
                    )
                extra += finish_placed.wire(
                    tech, "vss", "m1", (x_join, t0_rail.cy), (x_join, t1_rail.cy)
                )
                drawing_pair.pin("vss", "m1", t0_rail)
                drawing_pair.add_shapes(extra)
                finished_pair = drawing_pair.finish()
                pair_report = matching_program.report(
                    finished_pair, block_pair.package, pdk
                )
                self.assertEqual(pair_report.error, "", pair_report.error)
                (pair_group,) = pair_report.groups
                pair_rule = {r.rule: r for r in pair_group.rules}[_SAME]
                self.assertTrue(pair_rule.passed, pair_rule.detail)
                self.assertEqual(pair_rule.value, 0.0, pair_rule.detail)

                # 2. Exact metric verification on MA's genuine finished row
                # (`MA ~ MR1`): place a reference MB beside MA ~ MR1 whose
                # source/drain contacts match the exact expected count, offset,
                # uncovered gate span, and gate-to-cut gap; assert 0 nm spread
                # when matched and exact MA values reported on perturbation.
                netlist_ref = Netlist()
                netlist_ref.add(
                    "MA",
                    core.nmos(w=narrow_w, l=length),
                    d="j1",
                    g="g1",
                    s=s_a,
                    b="vss",
                )
                netlist_ref.add(
                    "MR1",
                    core.nmos(w=wide_w, l=length),
                    d=d_r1,
                    g="g1",
                    s="j1",
                    b="vss",
                )
                netlist_ref.add(
                    "MB",
                    core.nmos(w=narrow_w, l=length),
                    d="db",
                    g="gb",
                    s="sb",
                    b="vss",
                )
                netlist_ref.add_intents(*minimal_match(("MA", "MB")))
                ports_ref = [
                    inout(n) for n in sorted(set(netlist_ref.nets) - {"vss"})
                ] + [ground("vss")]
                block_ref = netlist_ref.build(f"ref_{label}", ports_ref)
                # Extract MA ~ MR1 shapes from `finished_pair` (top row, above t1).
                y_cut = t1_rail.y1
                ma_mr_shapes = [s for s in finished_pair.shapes if s.rect.y0 >= y_cut]
                (ma_ch,) = [
                    s.rect
                    for s in ma_mr_shapes
                    if s.layer == "diff" and s.net == "" and s.rect.height == narrow_w
                ]
                ch_x0 = 20_000
                ch_y0 = 0

                def build_probe(
                    src_cuts: Sequence[tuple[int, int, int]],
                    drn_cuts: Sequence[tuple[int, int, int]],
                    ma_extra: Sequence[Shape] = (),
                ) -> reports_pb2.MatchingRule:
                    cell = Cell(block_ref.name)
                    for s in (*ma_mr_shapes, *ma_extra):
                        cell.add(s.layer, s.rect, s.net, s.source)
                    cell.add(
                        "diff", Rect(ch_x0, ch_y0, ch_x0 + length, ch_y0 + narrow_w)
                    )
                    cell.add(
                        "poly",
                        Rect(
                            ch_x0, ch_y0 - 300, ch_x0 + length, ch_y0 + narrow_w + 300
                        ),
                        "gb",
                    )
                    src_max_y = max(narrow_w, *(y1 for _, y1, _ in src_cuts)) + 100
                    drn_max_y = max(narrow_w, *(y1 for _, y1, _ in drn_cuts)) + 100
                    cell.add(
                        "diff",
                        Rect(ch_x0 - 1500, ch_y0, ch_x0, ch_y0 + src_max_y),
                        "sb",
                    )
                    cell.add(
                        "diff",
                        Rect(
                            ch_x0 + length,
                            ch_y0,
                            ch_x0 + length + 1500,
                            ch_y0 + drn_max_y,
                        ),
                        "db",
                    )
                    for y0, y1, gap in src_cuts:
                        cell.add(
                            "contact",
                            Rect(
                                ch_x0 - gap - 220, ch_y0 + y0, ch_x0 - gap, ch_y0 + y1
                            ),
                            "sb",
                        )
                    for y0, y1, gap in drn_cuts:
                        cell.add(
                            "contact",
                            Rect(
                                ch_x0 + length + gap,
                                ch_y0 + y0,
                                ch_x0 + length + gap + 220,
                                ch_y0 + y1,
                            ),
                            "db",
                        )
                    cell.freeze()
                    return _measured(block_ref, cell, "gf180mcuD")[_SAME]

                sy0, sy1, sgap, soff_s, swid_s, sgap_s = src_exp
                dy0, dy1, dgap, doff_s, dwid_s, dgap_s = drn_exp
                src_ref = [(sy0, sy1, sgap)]
                drn_ref = [(dy0, dy1, dgap)]

                # Exact agreement across all 5 quantities on both source & drain.
                exact = build_probe(src_ref, drn_ref)
                self.assertTrue(exact.passed, exact.detail)
                self.assertEqual(exact.value, 0.0, exact.detail)

                # Non-vacuous exact readback of MA's flared/outer source metrics.
                r_scnt = build_probe(
                    [(sy0, sy1, sgap), (sy0, sy1, sgap + 470)], drn_ref
                )
                self.assertFalse(r_scnt.passed)
                self.assertEqual(
                    r_scnt.detail, "sources' number of contacts: MB's 2 where MA's is 1"
                )
                self.assertAlmostEqual(r_scnt.value, 0.47)
                r_soff = build_probe([(sy0 + 20, sy1 + 20, sgap)], drn_ref)
                self.assertFalse(r_soff.passed)
                self.assertIn(f"where MA's is {soff_s}", r_soff.detail)
                # Keep offset identical (same midpoint) while shrinking widest span.
                r_swid = build_probe([(sy0 - 30, sy1 + 30, sgap)], drn_ref)
                self.assertFalse(r_swid.passed)
                self.assertIn(
                    f"sources' widest stretch along the gate without a contact: MA's {swid_s}",
                    r_swid.detail,
                )
                r_sgap = build_probe([(sy0, sy1, sgap + 20)], drn_ref)
                self.assertFalse(r_sgap.passed)
                self.assertIn(
                    "sources' distance from the gate to the nearest contact:",
                    r_sgap.detail,
                )
                self.assertIn(f"where MA's is {sgap_s}", r_sgap.detail)
                # Direct absolute readback of MA's farthest source contact gap:
                # add a nearer tie-breaking auxiliary contact inside MA's outer
                # source diffusion while keeping MA's genuine outer contact
                # untouched as the farthest contact, and match nearest on MB.
                ma_near_src = Shape(
                    "contact",
                    Rect(
                        ma_ch.x0 - (sgap - 40),
                        ma_ch.y0 + sy0,
                        ma_ch.x0 - (sgap - 50),
                        ma_ch.y0 + sy1,
                    ),
                    s_a,
                )
                r_sfar = build_probe(
                    [(sy0, sy1, sgap - 50), (sy0, sy1, sgap + 20)],
                    drn_ref,
                    ma_extra=[ma_near_src],
                )
                self.assertFalse(r_sfar.passed)
                self.assertIn(
                    "sources' distance from the gate to the farthest contact:",
                    r_sfar.detail,
                )
                self.assertIn(f"where MA's is {sgap_s}", r_sfar.detail)
                self.assertAlmostEqual(r_sfar.value, 0.02)

                # Non-vacuous exact readback of MA's shared stepped drain metrics.
                r_dcnt = build_probe(
                    src_ref, [(dy0, dy1, dgap), (dy0, dy1, dgap + 470)]
                )
                self.assertFalse(r_dcnt.passed)
                self.assertEqual(
                    r_dcnt.detail, "drains' number of contacts: MB's 2 where MA's is 1"
                )
                self.assertAlmostEqual(r_dcnt.value, 0.47)
                r_doff = build_probe(src_ref, [(dy0 + 20, dy1 + 20, dgap)])
                self.assertFalse(r_doff.passed)
                self.assertIn(f"where MA's is {doff_s}", r_doff.detail)
                # Keep midpoint identical (same offset) while expanding contact
                # into the gate width to reduce MB's uncovered gate span.
                expand = 100 if dy0 >= narrow_w else 50
                r_dwid = build_probe(src_ref, [(dy0 - expand, dy1 + expand, dgap)])
                self.assertFalse(r_dwid.passed)
                self.assertIn(
                    f"drains' widest stretch along the gate without a contact: MA's {dwid_s}",
                    r_dwid.detail,
                )
                r_dgap = build_probe(src_ref, [(dy0, dy1, dgap + 20)])
                self.assertFalse(r_dgap.passed)
                self.assertIn(
                    "drains' distance from the gate to the nearest contact:",
                    r_dgap.detail,
                )
                self.assertIn(f"where MA's is {dgap_s}", r_dgap.detail)
                # Direct absolute readback of MA's farthest drain contact gap:
                # place the nearer auxiliary contact on wide's diffusion (at
                # y = dy0..dy1, strictly above narrow on Case A steps so narrow
                # still expands via connected same-net diffusion) while leaving
                # MA's genuine shared cut untouched as the farthest contact.
                ma_near_drn = Shape(
                    "contact",
                    Rect(
                        ma_ch.x1 + dgap - 50,
                        ma_ch.y0 + dy0,
                        ma_ch.x1 + dgap - 40,
                        ma_ch.y0 + dy1,
                    ),
                    "j1",
                )
                r_dfar = build_probe(
                    src_ref,
                    [(dy0, dy1, dgap - 50), (dy0, dy1, dgap + 20)],
                    ma_extra=[ma_near_drn],
                )
                self.assertFalse(r_dfar.passed)
                self.assertIn(
                    "drains' distance from the gate to the farthest contact:",
                    r_dfar.detail,
                )
                self.assertIn(f"where MA's is {dgap_s}", r_dfar.detail)
                self.assertAlmostEqual(r_dfar.value, 0.02)

    def test_a_level_left_without_any_rule_isnt_met(self) -> None:
        """A moderate group without minimal's five rules asks nothing of
        minimal: it meets no level until moderate's eight that it keeps
        pass, and then "moderate without" those five."""
        level = (
            "moderate without unit devices, gate direction, proximity, same well "
            "and same contact positions"
        )
        kept = [
            rule
            for rule in matching_rules.level_rules("moderate")
            if matching_rules.RULES[rule] == "moderate"
        ]
        self.assertEqual(len(kept), 8)
        self.assertEqual(
            matching_rules.meets(dict.fromkeys(kept, False), level), "none"
        )
        self.assertEqual(matching_rules.meets(dict.fromkeys(kept, True), level), level)
        # A level whose rules the PDK leaves every one of unmeasured is met
        # where the group keeps them: a minimal group, its five rules all
        # unmeasured, still meets minimal.
        minimal = matching_rules.level_rules("minimal")
        self.assertEqual(matching_rules.meets({}, "minimal", minimal), "minimal")
        self.assertEqual(
            matching_rules.meets({}, "minimal without same well", minimal), "minimal"
        )

    def test_a_group_without_the_same_well(self) -> None:
        """A minimal group without the same well, its fingers in wells
        apart, asks for none: the report labels it "minimal without same
        well" and says that it meets that, as the matching test's summary
        does; with the same well too, it meets none."""
        block = _shapes_pair(self.pdk, level="minimal", pmos=True)
        group = next(
            c.match for c in block.module.netlist.intents if c.HasField("match")
        )
        group.geometry.remove(circuit_pb2.MatchGroup.SAME_WELL)
        cell = _two(block)
        cell.add("nwell", Rect(-2000, -3000, 1900, 4000), "vdd")
        cell.add("nwell", Rect(2500, -3000, 6400, 4000), "vdd")
        cell.freeze()
        report = _report(cell, block.package, self.pdk.name, status=0)
        (found,) = report.groups
        self.assertEqual(found.level, "minimal without same well")
        self.assertEqual(found.meets, "minimal without same well")
        self.assertNotIn("same_well", [r.rule for r in found.rules])
        self.assertIn(
            "MA+MB (minimal without same well): meets its level",
            report.summary(),
        )
        group.geometry.append(circuit_pb2.MatchGroup.SAME_WELL)
        (found,) = _report(cell, block.package, self.pdk.name, status=1).groups
        self.assertEqual((found.level, found.meets), ("minimal", "none"))

    def test_every_preset_asks_for_the_same_well(self) -> None:
        """The same well is minimal's, so every preset's, and a group meets
        minimal only with it."""
        for level in ("minimal", "moderate", "precise"):
            with self.subTest(level=level):
                block = _shapes_pair(self.pdk, level=level, pmos=True)
                cell = _two(block)
                cell.add("nwell", Rect(2000, -3000, 6400, 4000), "vdd")
                cell.freeze()
                report = _report(cell, block.package, self.pdk.name, status=1)
                (group,) = report.groups
                self.assertEqual(group.level, level)
                self.assertIn("same_well", [r.rule for r in group.rules])
                self.assertEqual(group.meets, "none")

    def test_well_edges(self) -> None:
        """A PMOS pair in an n-well, one member near its edge and the other
        in its middle, falls short; centred in it, it doesn't. So does an
        NMOS pair beside a well, one member nearer it."""
        block = _shapes_pair(self.pdk, pmos=True)
        centred = _two(block)
        centred.add("nwell", Rect(-2000, -3000, 6400, 4000))
        self.assertTrue(_shapes_rules(block, centred)["equal_well_edges"].passed)
        near = _two(block)
        near.add("nwell", Rect(400, -3000, 9000, 4000))
        rule = _shapes_rules(block, near)["equal_well_edges"]
        self.assertFalse(rule.passed)
        self.assertGreater(rule.value, rule.limit)
        nmos = _shapes_pair(self.pdk)
        beside = _two(nmos)
        beside.add("nwell", Rect(-6000, -3000, -1000, 4000))
        self.assertFalse(_shapes_rules(nmos, beside)["equal_well_edges"].passed)
        far = _two(nmos)
        far.add("nwell", Rect(-60000, -3000, -40000, 4000))
        rule = _shapes_rules(nmos, far)["equal_well_edges"]
        self.assertTrue(rule.passed)
        self.assertEqual(rule.detail, "no n-well edge within 20 um of the gates")


# --- Blocks placed in a cell -------------------------------------------------


def _parent(
    name: str, children: Sequence[tuple[Block, Cell]], *metal: tuple[str, Rect, str]
) -> tuple[Block, Cell]:
    """A block `name` that places `children`, (block, cell) each, as X1,
    X2, ... from left to right, 10 um apart, each X<i>'s a and b on nets a<i>
    and b<i>, every net a port; with the parent's `metal`, (layer, rect,
    net) each."""
    netlist = Netlist()
    for i, (block, _) in enumerate(children, 1):
        netlist.add(f"X{i}", block, a=f"a{i}", b=f"b{i}", g="g", s="s", vss="vss")
    parent = fragment(netlist, name)
    cell = Cell(parent.name)
    for i, (_, child) in enumerate(children, 1):
        cell.place(f"X{i}", child).move(10000 * (i - 1), 0)
    for layer, rect, net in metal:
        cell.add(layer, rect, net)
    cell.freeze()
    return parent, cell


def _report(
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: str,
    known: Mapping[str, Mapping[str, str]] | None = None,
    tested: Collection[Cell] = (),
    foreign: Mapping[str, str] | None = None,
    *,
    status: int,
) -> judged_testing.Judged:
    """The report of `cell` as its check's action measures it, by its
    program (matching_program.py), as its test judges it of what the block
    lists, `known` (judged_testing.py): marked, with what the test printed
    and the shortfalls; an AssertionError where the test exits other than
    `status`, which every caller states, 0 where the case passes and 1
    where it fails."""
    report = matching_program.report(
        cell, package, pdk_testing.load(pdk), tested, foreign
    )
    guideline_rules = pdk_testing.pdk_list(pdk).guideline_matching_rules
    return judged_testing.judged(
        report, known, guideline_rules=guideline_rules, status=status
    )


def _unlisted(report: judged_testing.Judged) -> list[str]:
    """The problems of `report`'s shortfalls that the block doesn't list,
    group by group, as the test words them (naming `guideline_declines` and
    appending the pasteable `guideline_decline` entry for guideline rules)."""
    pdk = report.report.pdk
    guideline_rules = set(pdk_testing.pdk_list(pdk).guideline_matching_rules)
    problems: list[str] = []
    decline_items: list[str] = []
    for group in report.groups:
        for rule in report.shortfalls(group):
            is_guideline = rule == NON_MINIMUM or rule in guideline_rules
            section = "guideline_declines" if is_guideline else "known_violations"
            problems.append(
                f"{group.name}: {rule} falls short, which {section} doesn't "
                f"list for matching on {pdk}"
            )
            if is_guideline:
                item = f"{group.name}: {rule}"
                if item not in decline_items:
                    decline_items.append(item)
    if decline_items:
        items_str = " ".join(f'item {{ name: "{item}" }}' for item in decline_items)
        problems.append(
            "matching: decline what guideline_declines doesn't list in the "
            f'target\'s exceptions file: guideline_decline {{ check: "matching" '
            f'pdk: "{pdk}" target: "<target>" why: "<why>" {items_str} }}'
        )
    return problems


def _assert_problems(
    test: unittest.TestCase, report: judged_testing.Judged, expected: Sequence[str]
) -> None:
    """That the test printed exactly the problems `expected`, in its layout,
    after its summary (`Judged.printed_problems`)."""
    test.assertEqual(report.printed_problems(expected), list(expected))


def _golden(name: str) -> matching_report_pb2.MatchingReport:
    """The report that the Python's `report` wrote of a case, before 6b-2b
    deleted it (testdata/<name>.txtpb), which the program's is held to."""
    rlocation = own_path(f"ledare/signoff/matching/testdata/{name}.txtpb")
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return text_format.Parse(
        Path(located).read_text(), matching_report_pb2.MatchingReport()
    )


def _rules_of(
    group: reports_pb2.MatchingGroup,
) -> dict[str, reports_pb2.MatchingRule]:
    return {rule.rule: rule for rule in group.rules}


# A parent's m4 wire over X1's MA, which is from x = 0.6 to 1.1 um.
OVER_MA = ("m4", Rect(500, 200, 1200, 800), "a2")
# What MA and MB side by side fall short of by themselves.
SIDE_BY_SIDE = [
    "current_direction",
    "interdigitation",
    "end_dummies",
    "common_centroid",
]


class PlacedTest(unittest.TestCase):
    """A parent's shapes over and beside the blocks it places, and blocks
    placed as cells that their own tests don't draw."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.child = _shapes_pair(self.pdk)
        self.cell = _two(self.child)
        self.cell.freeze()

    def test_wire_over_a_block(self) -> None:
        """X1 and X2, each the cell that its block's own test checks, and the
        parent's wire over X1's MA, not its MB: X1's group falls short of
        the same metal and of no unrelated conductors in the parent, which it
        meets by itself. Both fall short of four rules in their cell by
        themselves, which are their block's, not the parent's."""
        parent, cell = _parent("parent", [(self.child, self.cell)] * 2, OVER_MA)
        report = _report(
            cell, parent.package, "gf180mcuD", tested=[self.cell], status=1
        )
        self.assertEqual([g.name for g in report.groups], ["X1/MA+MB", "X2/MA+MB"])
        x1, x2 = report.groups
        # Named as the table's places name a placed block's devices.
        self.assertEqual(list(x1.members), ["X1/MA", "X1/MB"])
        self.assertEqual(list(x2.members), ["X2/MA", "X2/MB"])
        # Every rule but the non-minimum size, which `_report` holds no
        # group to, as it gives the report no PDK's sizes.
        self.assertEqual(
            [r.rule for r in x1.rules],
            [r for r in matching_rules.RULES if r != NON_MINIMUM],
        )
        for group in (x1, x2):
            self.assertEqual([r.rule for r in group.rules if r.inner], SIDE_BY_SIDE)
            self.assertEqual(group.meets, "minimal")
        self.assertEqual(
            report.shortfalls(x1),
            ["equal_metal_coverage", "no_unrelated_conductors"],
        )
        self.assertEqual(report.shortfalls(x2), [])
        self.assertEqual(
            _rules_of(x1)["no_unrelated_conductors"].detail,
            "60 % of MA's gate area under m4 of a2",
        )
        unlisted = [
            f"X1/MA+MB: {rule} falls short, which known_violations doesn't list for "
            "matching on gf180mcuD"
            for rule in ("equal_metal_coverage", "no_unrelated_conductors")
        ]
        self.assertEqual(
            " ".join(report.summary(unlisted).split()),
            f"Matching of {cell.name} on gf180mcuD: 1 of 2 groups fall short of "
            "their level X1/MA+MB (precise): meets minimal; equal_metal_coverage: m4 "
            "over 60 % of MA's gate area and 0 % of MB's (limit 1 %); "
            "no_unrelated_conductors: 60 % of MA's gate area under m4 of a2 (limit 1 "
            "%); as in X1's cell by itself, which its block's own test checks: "
            "current_direction, interdigitation, end_dummies and common_centroid "
            "X2/MA+MB (precise): meets minimal; as in X2's cell by itself, which its "
            "block's own test checks: current_direction, interdigitation, end_dummies "
            "and common_centroid",
        )
        _assert_problems(self, report, unlisted)

    def _beside_another(self) -> tuple[Block, Block, Cell]:
        """X1, the cell that the child's own test checks, and X2, a moderate
        pair's that no test draws: that pair, and the parent and its
        cell."""
        other = _shapes_pair(self.pdk, "moderate")
        other_cell = _two(other)
        other_cell.freeze()
        parent, cell = _parent("parent", [(self.child, self.cell), (other, other_cell)])
        return other, parent, cell

    def test_the_program_reads_a_librarys_bytes_as_the_python(self) -> None:
        """The program reads the cells' library as the Python read the cell
        that `from_library` made of it: a field that cell.proto doesn't name,
        of a placed cell's message or of its shape, changes no fingerprint,
        so that the cell that its own test checks is still that cell; a
        shape's source that cell.proto doesn't name is refused, as writing
        the cell's library refused it; an instance whose name holds "/" is a
        path's head that no instance is, a KeyError; and a cell that places
        itself is refused as the library is read, a RecursionError, each in
        the Python's words (commit 9440888a9)."""
        block = _shapes_pair(self.pdk, "minimal")
        child = _two(block, gap=20000)
        child.freeze()
        parent, cell = _parent("probe", [(block, child)])
        tested = child.library(self.pdk.name).SerializeToString()

        def outcome(library: cell_pb2.Library) -> object:
            try:
                found = programs.run(
                    matching_program.PROGRAM,
                    [
                        "report",
                        f"--pdk={self.pdk.name}",
                        "--descriptor={descriptor}",
                        "--cells={cells}",
                        "--circuit={circuit}",
                        "--tested={tested}",
                        "--origins={origins}",
                        "--config={config}",
                        "--report={report}",
                    ],
                    {
                        "descriptor": self.pdk.descriptor.SerializeToString(),
                        "config": _poly_only(self.pdk),
                        "cells": library.SerializeToString(),
                        "circuit": parent.package.SerializeToString(),
                        "tested": tested,
                        "origins": matching_origins_pb2.MatchingOrigins(
                            foreign=[
                                matching_origins_pb2.ForeignModule(
                                    module=child.name, whose="other_block"
                                )
                            ]
                        ).SerializeToString(),
                    },
                    ["report"],
                )
                return reports_pb2.MatchingReport.FromString(found["report"])
            except Exception as error:  # noqa: BLE001 - compared as it was raised.
                return (type(error), str(error))

        def placed(library: cell_pb2.Library) -> cell_pb2.Cell:
            return next(c for c in library.cells if c.name == child.name)

        def renamed(library: cell_pb2.Library) -> None:
            top = next(c for c in library.cells if c.name == cell.name)
            top.geometry.placements[0].name = "X1/1"

        clean = outcome(cell.library(self.pdk.name))
        assert isinstance(clean, reports_pb2.MatchingReport)
        self.assertEqual(list(clean.untested), [])
        self.assertTrue(any(r.inner for g in clean.groups for r in g.rules))
        for label, edit, expected in (
            (
                "unknown field in the placed cell",
                lambda c: placed(c).MergeFromString(b"\xa0\x06\x01"),
                clean,
            ),
            (
                "unknown field in its first shape",
                lambda c: placed(c).geometry.shapes[0].MergeFromString(b"\xa0\x06\x01"),
                clean,
            ),
            (
                "unknown shape source",
                lambda c: setattr(placed(c).geometry.shapes[0], "source", 99),
                (
                    ValueError,
                    f"{cell.name}'s cells name a shape's source 99, which cell.proto "
                    "names no source of, so that the matching check, which reads "
                    "their library, can't read them",
                ),
            ),
            ("an instance named X1/1", renamed, (KeyError, "'X1'")),
            (
                "a placed cell that places itself",
                lambda c: placed(c).geometry.placements.add(name="X", cell=child.name),
                (RecursionError, "maximum recursion depth exceeded"),
            ),
        ):
            with self.subTest(label):
                library = cell.library(self.pdk.name)
                edit(library)
                self.assertEqual(outcome(library), expected)

    def test_the_placed_cells_reports_are_the_pythons(self) -> None:
        """The report of a placed block whose cell its own test checks, of
        one of another block's code that no test checks, and of the parent's
        own unit cell, each the Python's whole report of it, byte for byte."""
        other, parent, cell = self._beside_another()
        theirs = {self.child.name: "made by blocks.pair.pair:pair, the code of //p"}
        for golden, tested, foreign in (
            ("tested_foreign", [self.cell], theirs),
            ("untested_foreign", [], theirs),
            (
                "tested_both_foreign",
                [self.cell],
                {**theirs, other.name: "made by blocks.o:o, the code of //o"},
            ),
            ("told_nothing", [], None),
        ):
            with self.subTest(golden):
                report = matching_program.report(
                    cell, parent.package, self.pdk, tested, foreign
                )
                self.assertEqual(
                    report.SerializeToString(deterministic=True),
                    _golden(f"placed_{golden}").SerializeToString(deterministic=True),
                )

    def test_a_cell_of_the_parents_own_code(self) -> None:
        """A cell that no test of its own checks, of a module of the parent's
        own code (an array's unit cell): what its group falls short of in its
        cell by itself is the parent's, as no other test reports it, and the
        cell may be placed so. X1, of another block's code, is the cell that
        its own test checks."""
        _, parent, cell = self._beside_another()
        theirs = {self.child.name: "made by blocks.pair.pair:pair, the code of //p"}
        report = _report(
            cell,
            parent.package,
            "gf180mcuD",
            tested=[self.cell],
            foreign=theirs,
            status=1,
        )
        self.assertEqual(report.untested, [])
        x1, x2 = report.groups
        self.assertEqual(report.shortfalls(x1), [])
        short = ["current_direction", "interdigitation", "end_dummies"]
        self.assertEqual(report.shortfalls(x2), short)
        self.assertFalse(any(r.inner for r in x2.rules))
        _assert_problems(
            self,
            report,
            [
                f"X2/MA+MB: {rule} falls short, which known_violations doesn't list for matching on gf180mcuD"
                for rule in short
            ],
        )
        known = {"X2/MA+MB": {rule: "the parent's own unit cell" for rule in short}}
        report = _report(
            cell, parent.package, "gf180mcuD", known, [self.cell], theirs, status=0
        )
        _assert_problems(self, report, [])

    def test_a_cell_of_another_blocks_code_that_no_test_draws(self) -> None:
        """A cell that another block's code made and that no test of its own
        draws, as a block placed at other sizes than any target's is, fails
        the test, whatever the parent lists; its group is measured as the
        parent's own cell's is."""
        other, parent, cell = self._beside_another()
        theirs = {
            self.child.name: "made by blocks.pair.pair:pair, the code of //p",
            other.name: "made by blocks.other.other:other, the code of //o",
        }
        short = ["current_direction", "interdigitation", "end_dummies"]
        known = {"X2/MA+MB": {rule: "why" for rule in short}}
        report = _report(
            cell, parent.package, "gf180mcuD", known, [self.cell], theirs, status=1
        )
        self.assertEqual(
            list(report.untested),
            ["X2, made by blocks.other.other:other, the code of //o"],
        )
        self.assertEqual(report.shortfalls(report.groups[1]), short)
        untested = [
            "X2, made by blocks.other.other:other, the code of //o, is placed "
            "as a cell that no test of its own checks, which only a module of "
            "this block's own code may be: place it as a child's target draws "
            "it, at the child's parameters, with its layout (see the children "
            "test)"
        ]
        _assert_problems(self, report, untested)
        self.assertEqual(
            report.summary(untested).splitlines()[-2:],
            [
                "  placed as a cell that no test of its own checks: X2, made by",
                "    blocks.other.other:other, the code of //o",
            ],
        )
        # Placed three times, the cell is named once, by its first instance.
        other_cell = _two(other)
        other_cell.freeze()
        parent, cell = _parent("parent", [(other, other_cell)] * 3)
        report = _report(cell, parent.package, "gf180mcuD", foreign=theirs, status=1)
        self.assertEqual(
            list(report.untested),
            [
                "X1, made by blocks.other.other:other, the code of //o (and 2 "
                "more instances)"
            ],
        )

    def test_as_a_sweep_measures(self) -> None:
        """A sweep, which knows neither the cells that blocks' own tests check
        nor whose code the modules are, as a variant that changes a child's
        sizes places a cell that no test draws: every shortfall is the
        parent's, and no cell fails the report."""
        _, parent, cell = self._beside_another()
        report = _report(cell, parent.package, "gf180mcuD", status=1)
        self.assertEqual(report.untested, [])
        self.assertEqual(
            report.shortfalls(report.groups[0]),
            SIDE_BY_SIDE,
        )
        self.assertEqual(
            report.shortfalls(report.groups[1]),
            ["current_direction", "interdigitation", "end_dummies"],
        )
        _assert_problems(self, report, _unlisted(report))

    def test_cells_inside_cells(self) -> None:
        """Inside a cell of the parent's own code, the test looks for cells
        that no test of their own draws, by every path to them: placed
        twice, the parent's cell has two such instances. Inside one that a
        block's own test checks, that test looks."""
        other = _shapes_pair(self.pdk, "moderate")
        other_cell = _two(other)
        other_cell.freeze()
        middle, middle_cell = _parent(
            "middle", [(self.child, self.cell), (other, other_cell)]
        )
        netlist = Netlist()
        netlist.add("X1", middle, **{pin: pin for pin in middle.connections})
        top = fragment(netlist, "top")
        cell = Cell(top.name)
        cell.place("X1", middle_cell)
        cell.freeze()
        netlist = Netlist()
        netlist.add("X1", middle, **{pin: pin for pin in middle.connections})
        netlist.add("X2", middle, **{pin: pin for pin in middle.connections})
        twice = fragment(netlist, "twice")
        twice_cell = Cell(twice.name)
        twice_cell.place("X1", middle_cell)
        twice_cell.place("X2", middle_cell).move(40000, 0)
        twice_cell.freeze()
        theirs = {
            self.child.name: "made by p, the code of //p",
            other.name: "made by o, the code of //o",
        }
        report = _report(
            cell,
            top.package,
            "gf180mcuD",
            tested=[self.cell],
            foreign=theirs,
            status=1,
        )
        self.assertEqual(list(report.untested), ["X1/X2, made by o, the code of //o"])
        report = _report(
            twice_cell,
            twice.package,
            "gf180mcuD",
            tested=[self.cell],
            foreign=theirs,
            status=1,
        )
        self.assertEqual(
            list(report.untested),
            ["X1/X2, made by o, the code of //o (and 1 more instance)"],
        )
        # The middle block another's, whose own test checks its cell.
        theirs[middle.name] = "made by m, the code of //m"
        report = _report(
            cell,
            top.package,
            "gf180mcuD",
            tested=[middle_cell],
            foreign=theirs,
            status=0,
        )
        self.assertEqual(report.untested, [])

    def test_parent_adds_to_a_shortfall(self) -> None:
        """A block whose own column of b runs over 60 % of MA's gate falls
        short of the same metal and of no unrelated conductors by itself. The
        parent's wire over X1's MA adds to both, on another layer, and its
        wire over 30 % of X3's MB to both, though less than MA has: both
        are the parent's, as a value that a rule's is the largest of grows.
        X2, beside the wires, falls short by as much as by itself, so its
        shortfalls are its block's."""
        child_cell = _two(self.child)
        child_cell.add("m3", Rect(700, -1000, 1000, 2000), "b")
        child_cell.freeze()
        # X3's MB is from x = 23.3 to 23.8 um.
        over_mb = ("m4", Rect(23200, 200, 23900, 500), "a1")
        parent, cell = _parent(
            "parent", [(self.child, child_cell)] * 3, OVER_MA, over_mb
        )
        report = _report(
            cell, parent.package, "gf180mcuD", tested=[child_cell], status=1
        )
        x1, x2, x3 = (_rules_of(g) for g in report.groups)
        for rule in ("equal_metal_coverage", "no_unrelated_conductors"):
            with self.subTest(rule=rule):
                self.assertEqual((x1[rule].passed, x1[rule].inner), (False, False))
                self.assertEqual((x2[rule].passed, x2[rule].inner), (False, True))
                self.assertEqual((x3[rule].passed, x3[rule].inner), (False, False))
                # MB's share under other nets is less than MA's.
                self.assertEqual(x3[rule].value, x2[rule].value)
        # X1's m4 is as far from the same on its members as the m3 is.
        self.assertEqual(
            x1["equal_metal_coverage"].value, x2["equal_metal_coverage"].value
        )
        self.assertEqual(
            x1["no_unrelated_conductors"].detail,
            "84 % of MA's gate area under m3 of b1 and m4 of a2",
        )
        self.assertEqual(
            x3["no_unrelated_conductors"].detail,
            "60 % of MA's gate area under m3 of b3, and 30 % of MB's under m4 of a1",
        )

    def test_parent_puts_a_device_in_an_array(self) -> None:
        """A block whose MA and MB are 7.2 um apart in a row falls short of
        compactness by itself; a parent's transistor between them is
        another device's finger in its array, which the gap doesn't count,
        and makes the shortfall the parent's."""
        child_cell = _two(self.child, gap=6000)
        child_cell.freeze()
        core = self.pdk.device_class("core")
        netlist = Netlist()
        netlist.add("X1", self.child, a="a", b="b", g="g", s="s", vss="vss")
        netlist.add("MP", core.nmos(w=1000, l=500), d="d", g="gp", s="s", b="vss")
        parent = fragment(netlist, "parent")

        def compactness(x: int, status: int) -> reports_pb2.MatchingRule:
            """Compactness of X1's group with MP at `x`, the test exiting
            with `status`."""
            cell = Cell(parent.name)
            cell.place("X1", child_cell)
            _along_y(cell, x, "d", "gp", "s")
            cell.freeze()
            report = _report(
                cell, parent.package, "gf180mcuD", tested=[child_cell], status=status
            )
            return _rules_of(report.groups[0])["compact_placement"]

        # MA's channel is from x = 0.6 to 1.1 um, MB's from 8.3 to 8.8 um.
        between = compactness(2500, 1)
        self.assertEqual((between.passed, between.inner), (False, False))
        self.assertAlmostEqual(between.value, 7.2)
        self.assertTrue(between.detail.startswith("MP's fingers in the group's"))
        # Beside the array, the shortfall is the block's.
        beside = compactness(20000, 0)
        self.assertEqual((beside.passed, beside.inner), (False, True))

    def test_one_level_down(self) -> None:
        """A block placed in a block placed in the cell is measured against
        the cell of the instance that holds it here: the wire that the
        middle block draws over its X1's MA is that block's shortfall where
        its own test checks its cell, and this cell's where it doesn't."""
        middle, middle_cell = _parent("middle", [(self.child, self.cell)] * 2, OVER_MA)
        netlist = Netlist()
        netlist.add("X1", middle, **{pin: pin for pin in middle.connections})
        top = fragment(netlist, "top")
        cell = Cell(top.name)
        cell.place("X1", middle_cell)
        cell.freeze()
        report = _report(
            cell,
            top.package,
            "gf180mcuD",
            tested=[middle_cell, self.cell],
            status=0,
        )
        self.assertEqual(
            [g.name for g in report.groups], ["X1/X1/MA+MB", "X1/X2/MA+MB"]
        )
        self.assertEqual(len(report.keys), 0)
        report = _report(cell, top.package, "gf180mcuD", tested=[self.cell], status=1)
        x11, x12 = report.groups
        self.assertEqual(
            report.shortfalls(x11),
            [
                "current_direction",
                "interdigitation",
                "end_dummies",
                "equal_metal_coverage",
            ]
            + ["common_centroid", "no_unrelated_conductors"],
        )
        self.assertEqual(report.shortfalls(x12), SIDE_BY_SIDE)

    def test_listed(self) -> None:
        """A placed block's group is listed by its path and its members in
        any order. A rule that is the block's own can't be listed."""
        parent, cell = _parent("parent", [(self.child, self.cell)] * 2, OVER_MA)
        wire = {
            "equal_metal_coverage": "the wire",
            "no_unrelated_conductors": "the wire",
        }

        def problems(
            known: dict[str, dict[str, str]],
            tested: Sequence[Cell],
            expected: Sequence[str],
        ) -> list[str]:
            """What the test printed of `expected`, the problems that it
            should fail with (`Judged.printed_problems`)."""
            report = _report(
                cell,
                parent.package,
                "gf180mcuD",
                known,
                tested,
                status=1 if expected else 0,
            )
            return report.printed_problems(expected)

        self.assertEqual(problems({"X1/MB+MA": wire}, [self.cell], []), [])
        self.assertEqual(
            problems(
                {"X1/MA+MB": {**wire, "end_dummies": "why"}},
                [self.cell],
                [
                    "known_violations lists X1/MA+MB: end_dummies for matching, which falls "
                    "short as much in X1's cell by itself, which its block's own test "
                    "checks: list it there, not in this block's known_violations"
                ],
            ),
            [
                "known_violations lists X1/MA+MB: end_dummies for matching, which falls "
                "short as much in X1's cell by itself, which its block's own test "
                "checks: list it there, not in this block's known_violations"
            ],
        )
        # No block's test draws the cell: its shortfalls are this one's.
        side_by_side = {rule: "side by side" for rule in SIDE_BY_SIDE}
        known = {"X1/MB+MA": {**wire, **side_by_side}, "X2/MA+MB": side_by_side}
        self.assertEqual(problems(known, [], []), [])
        self.assertEqual(
            problems(
                {"X3/MA+MB": {"end_dummies": "why"}, **known},
                [],
                [
                    "known_violations lists X3/MA+MB: end_dummies for matching, but "
                    f"X3/MA+MB is no matched group of {cell.name}"
                ],
            ),
            [
                "known_violations lists X3/MA+MB: end_dummies for matching, but "
                f"X3/MA+MB is no matched group of {cell.name}"
            ],
        )

    def test_a_parents_wire_over_a_block(self) -> None:
        """A block on native rows, drawn from its diagram, which keeps its
        pair's row clear of other nets' metal (`keep_clear`), so that its group
        meets no unrelated conductors by itself, placed directly in a parent
        `Cell` (`Cell.place`) with its `inp`, `inn` and `vss` pins exported
        and the parent's own m4 wire of `bias` (with its via stacks and pin,
        7 parent shapes in all, with no parent G13 finishing) drawn across
        the pair's row at the height of M1's channels: both members have as
        many fingers under it, so its group meets the same metal, and the
        wire is another net's metal over their gates, which falls short of no
        unrelated conductors: that shortfall is the parent's. A diagram
        parent's track over a row of cells can't say it: a diagram doesn't
        hold a track at a height over a child's gates, as this wire must
        stand."""
        pdk = pdk_testing.load("gf180mcuD")
        tech = Tech(pdk)
        block = biased(NoParameters(), pdk)
        cell = Cell(block.name)
        x1 = cell.place("X1", routed_layout(NoParameters(), pdk))
        _export(cell, x1, "inp", "inn", "vss")
        package = routed(NoParameters(), pdk).package
        (own,) = _report(x1.cell, package, "gf180mcuD", status=1).groups
        self.assertTrue(_rules_of(own)["no_unrelated_conductors"].passed)
        middle = max(
            f.channel.cy
            for f in fingers(x1.cell, package, pdk.descriptor.layout)
            if f.device == "M1"
        )
        _wire_across(cell, tech, x1, "bias", tech.snap_down(middle))
        cell.freeze()
        report = _report(cell, block.package, "gf180mcuD", tested=[x1.cell], status=1)
        (group,) = report.groups
        rules = _rules_of(group)
        self.assertEqual(group.name, "X1/M1+M2")
        self.assertTrue(
            rules["equal_metal_coverage"].passed, rules["equal_metal_coverage"].detail
        )
        unrelated = rules["no_unrelated_conductors"]
        self.assertIn("under m4 of bias", unrelated.detail)
        self.assertEqual((unrelated.passed, unrelated.inner), (False, False))
        _assert_problems(
            self,
            report,
            [
                "X1/M1+M2: no_unrelated_conductors falls short, which known_violations doesn't list for matching on gf180mcuD"
            ],
        )


# The pair, precise, of 4 fingers each.
routed = schematic_script(
    "routed",
    """
    ports([inp("inp"), inp("inn"), out("outn"), out("outp"), bias("bias"), ground("vss")])
    nmos("M1", "core", d = net("outn"), g = net("inp"), s = net("tail"), b = net("vss"), w = 4000, l = 500, fingers = 4)
    nmos("M2", "core", d = net("outp"), g = net("inn"), s = net("tail"), b = net("vss"), w = 4000, l = 500, fingers = 4)
    nmos("M0", "core", d = net("tail"), g = net("bias"), s = net("vss"), b = net("vss"), w = 4000, l = 500, fingers = 4)
    intents([
        symmetric(part("M1"), part("M2")),
        parasitic_symmetry(),
        precise_match([part("M1"), part("M2")]),
    ])
    """,
    module=__name__,
)


# PLAIN's rows routed, from their diagram (ledare/signoff/testdata/
# matching_routed.stk): each port's pin a column to the top edge, beside the
# pair's row but for the outputs', which rise from their tracks above it,
# and vss's the rail; the pair's tails and the tail's joined by a column
# beside the rows; the row of the pair kept clear of other nets' metal
# (`keep_clear`), which `finish` checks.
routed_layout = placed_rows.layout(routed, "matching_routed.stk")


def _wire_across(cell: Cell, tech: Tech, placed: Instance, net: str, y: int) -> None:
    """The parent's own wire of `net` on m4 at `y`, across `placed`'s box,
    with a via down to each of its pins of `net` there, and the wire its
    port's pin, written into the parent's cell."""
    half = tech.width("m4") // 2
    drawn: list[Shape] = []
    for pin in placed.pins(net):
        drawn += finish_placed.via(
            tech, net, tech.snap_down(pin.rect.cx), y, pin.layer, "m4"
        )
    box = placed.bbox
    drawn += finish_placed.wire(tech, net, "m4", (box.x0 + half, y), (box.x1 - half, y))
    for shape in drawn:
        cell.add(shape.layer, shape.rect, shape.net, shape.source)
    cell.pin(net, "m4", Rect(box.x0, y - half, box.x1, y + half))


def _export(cell: Cell, placed: Instance, *nets: str) -> None:
    """`placed`'s pins of `nets` the cell's own, each over the pin's
    metal: the parent's ports, on the nets of the same names, written into
    the parent's cell."""
    for pin in placed.pins():
        if pin.net in nets:
            cell.add(pin.layer, pin.rect, pin.net, cell_pb2.Shape.BLOCK)
            cell.pin(pin.net, pin.layer, pin.rect)


# The routed pair, placed, its ports the holder's.
holder = schematic_script(
    "holder",
    """
    ports([inp("inp"), inp("inn"), out("outn"), out("outp"), bias("bias"), ground("vss")])
    instance(
        "X1",
        child("routed"),
        inp = net("inp"),
        inn = net("inn"),
        outn = net("outn"),
        outp = net("outp"),
        bias = net("bias"),
        vss = net("vss"),
    )
    """,
    children={"routed": routed},
    module=__name__,
)


# The routed pair placed, its pins the holder's, from the holder's diagram
# (ledare/signoff/testdata/matching_holder.stk), a row of cells.
holder_layout = placed_rows.layout(holder, "matching_holder.stk")


# The routed pair, placed, its bias the port of the block that places it, and
# its inputs and ground the block's ports too, on its pins; its outputs left
# open.
biased = schematic_script(
    "biased",
    """
    ports([bias("bias"), inp("inp"), inp("inn"), ground("vss")])
    instance(
        "X1",
        child("routed"),
        inp = net("inp"),
        inn = net("inn"),
        outn = no_connect("outn"),
        outp = no_connect("outp"),
        bias = net("bias"),
        vss = net("vss"),
    )
    """,
    children={"routed": routed},
    module=__name__,
)


# --- Whose code a placed module is -------------------------------------------


def _theirs(p: NoParameters, pdk: Pdk) -> Block:
    return _shapes_pair(pdk, "precise")


def _their_unit(p: NoParameters, pdk: Pdk) -> Block:
    return _shapes_pair(pdk, "moderate")


def _helpers(p: NoParameters, pdk: Pdk) -> Block:
    return _shapes_pair(pdk, "minimal")


_THEIRS_MODULE = "blocks.theirs.theirs"
_PARENT_MODULE = "blocks.parent.parent"
# Another block's declared generator.
_THEIRS = Generator("theirs", NoParameters, _theirs, _THEIRS_MODULE)
# A generator of that block's sources that it doesn't declare, as its
# array's unit cell's.
_THEIR_UNIT = Generator("unit", NoParameters, _their_unit, _THEIRS_MODULE)
# A generator of a library that is no block.
_HELPER = Generator("helper", NoParameters, _helpers, "ledare.helpers")


def _own(p: NoParameters, pdk: Pdk) -> Block:
    """A module of the parent's own code, as an array's unit cell, which
    places their unit and the helper's module."""
    netlist = Netlist()
    for name, made in (("Y1", _THEIR_UNIT), ("Y2", _HELPER)):
        netlist.add(
            name, made(NoParameters(), pdk), a="a", b="b", g="g", s="s", vss="vss"
        )
    return fragment(netlist, "own")


_OWN = Generator("own", NoParameters, _own, _PARENT_MODULE)


def _placing(p: NoParameters, pdk: Pdk) -> Block:
    """The parent: their block, its own module, and a module that no
    generator made, its own too."""
    netlist = Netlist()
    netlist.add(
        "X1", _THEIRS(NoParameters(), pdk), a="a", b="b", g="g", s="s", vss="vss"
    )
    netlist.add("X2", _OWN(NoParameters(), pdk), a="a", b="b", g="g", s="s", vss="vss")
    netlist.add(
        "X3",
        _shapes_pair(pdk, gates="gh"),
        a="a",
        b="b",
        g="g",
        h="h",
        s="s",
        vss="vss",
    )
    return fragment(netlist, "placing")


_PLACING = Generator("placing", NoParameters, _placing, _PARENT_MODULE)


class ForeignModulesTest(unittest.TestCase):
    def test_whose_code(self) -> None:
        """Another block's declared generator and those of its sources make
        modules of its code, in the parent and in the parent's own modules;
        the parent's generators, a helper's and none make the parent's."""
        pdk = pdk_testing.load("gf180mcuD")
        schematic = _PLACING(NoParameters(), pdk)
        others = [
            Other(
                "//blocks/theirs",
                f"{_THEIRS_MODULE}:theirs",
                _THEIRS,
                frozenset({_THEIRS_MODULE}),
            )
        ]
        self.assertEqual(
            matching_origins.foreign_modules(schematic, others),
            {
                _THEIRS(NoParameters(), pdk).name: (
                    f"made by {_THEIRS_MODULE}:theirs, the code of //blocks/theirs"
                ),
                _THEIR_UNIT(NoParameters(), pdk).name: (
                    f"made by {_THEIRS_MODULE}:unit, the code of //blocks/theirs"
                ),
            },
        )
        # Told of no other block, every module is the parent's own.
        self.assertEqual(matching_origins.foreign_modules(schematic, []), {})


class MainTest(unittest.TestCase):
    """The check's action and its test, from their arguments, of a layout
    that places the routed pair."""

    def _run(
        self, *extra: str, known: Sequence[str] = (), cells: Cell | None = None
    ) -> tuple[int, str]:
        """The test's exit code and what it prints, of the report that the
        action writes of `cells`, as the block's layout action wrote them,
        by default the holder's, which its layout generator draws, beside
        the holder's circuit, of the origins that the origins' action writes
        of the holder, with `extra` arguments, `--other` the origins' and
        the rest the report's, in which <empty> is the path of an empty
        parameter file and <routed> that of the cells of the routed pair,
        as its layout action would have drawn them, by what `known`
        lists."""
        pdk = pdk_testing.load("gf180mcuD")
        drawn = cells or holder_layout(
            NoParameters(), pdk, children=[routed_layout(NoParameters(), pdk)]
        )
        with tempfile.TemporaryDirectory() as directory:
            empty = Path(directory) / "parameters.txtpb"
            empty.write_text("")
            pair = Path(directory) / "routed_cells.binpb"
            pair.write_bytes(
                routed_layout(NoParameters(), pdk)
                .library(pdk.name)
                .SerializeToString(deterministic=True)
            )
            library = Path(directory) / "cells.binpb"
            library.write_bytes(
                drawn.library(pdk.name).SerializeToString(deterministic=True)
            )
            circuit = Path(directory) / "circuit.binpb"
            circuit.write_bytes(
                holder(NoParameters(), pdk).package.SerializeToString(
                    deterministic=True
                )
            )
            given = [
                argument.replace("<empty>", str(empty)).replace("<routed>", str(pair))
                for argument in extra
            ]
            origins = Path(directory) / "origins.binpb"
            written = matching_origins.main(
                [
                    "origins",
                    f"--generator={__name__}:holder",
                    f"--parameters-file={empty}",
                    f"--pdk-manifest={pdk_testing.manifest_path(pdk.name)}",
                    *(a for a in given if a.startswith("--other=")),
                    f"--origins={origins}",
                ]
            )
            self.assertEqual(written, 0)
            report = Path(directory) / "matching_report.binpb"
            # The check's program, run on the files as its action runs it.
            written_report = programs.run(
                matching_program.PROGRAM,
                [
                    "report",
                    f"--pdk={pdk.name}",
                    "--descriptor={descriptor}",
                    f"--cells={library}",
                    f"--circuit={circuit}",
                    f"--origins={origins}",
                    f"--config={signoff_lib.path_of(pdk, 'matching_config.binpb')}",
                    *(a for a in given if not a.startswith("--other=")),
                    "--report={report}",
                ],
                {
                    "descriptor": pdk.descriptor.SerializeToString(),
                },
                ["report"],
            )
            report.write_bytes(written_report["report"])
            # The action measures without what the block lists.
            written = reports_pb2.MatchingReport.FromString(report.read_bytes())
            self.assertFalse([r for g in written.groups for r in g.rules if r.known])
            by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
            for entry in known:
                check, item, at_most, why = entry.split("|", 3)
                message = by_check.setdefault(
                    check, exceptions_pb2.CheckExceptions(check=check)
                )
                added = message.items.add(name=item, why=why)
                if at_most:
                    added.at_most = float(at_most)
            listed: list[str] = []
            for check, message in by_check.items():
                listed_path = Path(directory) / f"{check}.binpb"
                listed_path.write_bytes(message.SerializeToString())
                listed.append(f"--listed={check}|{listed_path}")
            code, printed = processes.run(
                processes.READING, ["matching", f"--report={report}", *listed]
            )
        return code, " ".join(printed.split())

    def test_what_the_block_lists_reaches_the_test(self) -> None:
        """The test passes where the block lists exactly the rules that fall
        short, and fails on a listed one that the layout meets; an empty
        report, which no action writes whole, is refused."""
        tested = "--tested=<routed>"
        code, printed = self._run(tested)
        self.assertEqual(code, 0, printed)
        code, printed = self._run(
            tested, known=["matching|X1/M2+M1: unit_devices||why"]
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists X1/M1+M2: unit_devices for matching, which "
            "X1/M1+M2 meets: remove it from the list",
            printed,
        )
        with tempfile.TemporaryDirectory() as directory:
            empty = Path(directory) / "matching_report.binpb"
            empty.write_bytes(b"")
            with self.assertRaisesRegex(ValueError, "is no MatchingReport"):
                processes.run(processes.READING, ["matching", f"--report={empty}"])

    def test_a_cell_of_another_blocks_code(self) -> None:
        """The pair, another block's code, placed as the cell that its own
        test draws, passes; placed as a cell that no test draws, it fails
        the test."""
        other = f"--other=//ledare/layout:routed|{__name__}:routed|"
        tested = "--tested=<routed>"
        untested = "is placed as a cell that no test of its own checks"
        code, printed = self._run(other, tested)
        self.assertEqual(code, 0, printed)
        self.assertNotIn(untested, printed)
        code, printed = self._run(other)
        self.assertEqual(code, 1)
        self.assertIn(
            "The matching check fails: "
            f"X1, made by {__name__}:routed, the code of //ledare/layout:routed, "
            + untested,
            printed,
        )
        # Told of no other block, the pair is the block's own; its
        # shortfalls are this block's then, but for those of the cell that
        # its test draws.
        code, printed = self._run()
        self.assertEqual(code, 1)
        self.assertNotIn(untested, printed)
        self.assertEqual(self._run(tested)[0], 0)

    def test_the_cells_that_the_layout_action_drew(self) -> None:
        """The action measures the cells that the block's layout action
        drew, rather than drawing the layout: the cells of the module that
        place the pair drawn as a quad, which the layout generator doesn't
        draw, as they are; and cells of another module than the circuit's
        top are an error."""
        pdk = pdk_testing.load("gf180mcuD")
        other = f"--other=//ledare/layout:routed|{__name__}:routed|"
        tested = "--tested=<routed>"
        # The test measures them, a cell that no test of its own checks.
        parent = Cell(holder(NoParameters(), pdk).name)
        parent.place("X1", _drawn(routed(NoParameters(), pdk), pdk, *QUAD))
        parent.freeze()
        code, printed = self._run(other, tested, cells=parent)
        self.assertEqual(code, 1)
        self.assertIn("is placed as a cell that no test of its own checks", printed)
        with self.assertRaisesRegex(
            ValueError,
            r"the cells are of routed_\w+, not of \S+circuit\.binpb's top "
            r"module, holder_\w+",
        ):
            self._run(cells=routed_layout(NoParameters(), pdk))

    def test_the_tested_cells_are_read(self) -> None:
        """The cells that a child's layout action drew are read, rather than
        the child drawn again, where the cell measured places them: the
        routed pair's, which its own test checks, so that its shortfalls
        are its own; those of a block that it doesn't place are left out,
        and cells drawn on another PDK are an error."""
        pdk = pdk_testing.load("gf180mcuD")
        tested = "--tested=<routed>"
        self.assertEqual(self._run(tested)[0], 0)
        cell = holder_layout(
            NoParameters(), pdk, children=[routed_layout(NoParameters(), pdk)]
        )
        with tempfile.TemporaryDirectory() as directory:
            files = Path(directory)
            (files / "holder.binpb").write_bytes(
                cell.library(pdk.name).SerializeToString(deterministic=True)
            )
            other = routed_layout(NoParameters(), pdk).library(pdk.name)
            other.pdk = "sky130A"
            (files / "other.binpb").write_bytes(
                other.SerializeToString(deterministic=True)
            )
            # The holder's own cells, which it doesn't place, aren't read:
            # the pair's shortfalls are the holder's; given in one call with
            # the pair's, only the pair's are read, and its shortfalls are
            # its own.
            holder = f"--tested={files / 'holder.binpb'}"
            self.assertEqual(self._run(holder)[0], 1)
            self.assertEqual(self._run(tested, holder)[0], 0)
            self.assertEqual(self._run(holder, tested)[0], 0)
            with self.assertRaisesRegex(ValueError, "on sky130A, not on gf180mcuD"):
                self._run(f"--tested={files / 'other.binpb'}")

    def test_the_tested_indices_are_read(self) -> None:
        """The targets' tested indices, as the action gives them, say which
        cells blocks' own tests check as the cells themselves do where the
        coverage is the same: the holder's report of its own index and the
        routed pair's, its direct child, is the one of the pair's cells.
        Through a target without a layout between them, the pair is below
        the holder but no child of it, so that its cell is tested (no
        untested cell) but its shortfalls aren't compared with its own
        measurement: the report is the one of neither. An index that the
        holder's reaches but isn't given, a holder's index of another cell,
        and both ways together are refused."""
        pdk = pdk_testing.load("gf180mcuD")
        routed_cell = routed_layout(NoParameters(), pdk)
        holder_cell = holder_layout(NoParameters(), pdk, children=[routed_cell])
        index_program = own_path("ledare/signoff/matching/matching_index_program")
        with tempfile.TemporaryDirectory() as directory:
            files = Path(directory)
            for name, cell in (("holder", holder_cell), ("routed", routed_cell)):
                (files / f"{name}_cells.binpb").write_bytes(
                    cell.library(pdk.name).SerializeToString(deterministic=True)
                )
            (files / "circuit.binpb").write_bytes(
                holder(NoParameters(), pdk).package.SerializeToString(
                    deterministic=True
                )
            )

            def index(name: str, *given: str) -> Path:
                written = files / f"{name}_index.binpb"
                programs.ran(
                    index_program,
                    [
                        f"--pdk={pdk.name}",
                        f"--target=@@//t:{name}",
                        *given,
                        f"--index={written}",
                    ],
                )
                return written

            routed_index = index("routed", f"--cells={files / 'routed_cells.binpb'}")
            between = index("between", "--child=@@//t:routed")
            holder_index = index(
                "holder",
                f"--cells={files / 'holder_cells.binpb'}",
                "--child=@@//t:between",
            )
            holder_direct = index(
                "holder_direct",
                f"--cells={files / 'holder_cells.binpb'}",
                "--child=@@//t:routed",
            )

            def report(*given: str) -> bytes:
                return programs.run(
                    matching_program.PROGRAM,
                    [
                        "report",
                        f"--pdk={pdk.name}",
                        "--descriptor={descriptor}",
                        f"--cells={files / 'holder_cells.binpb'}",
                        f"--circuit={files / 'circuit.binpb'}",
                        f"--config={signoff_lib.path_of(pdk, 'matching_config.binpb')}",
                        *given,
                        "--report={report}",
                    ],
                    {"descriptor": pdk.descriptor.SerializeToString()},
                    ["report"],
                )["report"]

            legacy = report(f"--tested={files / 'routed_cells.binpb'}")
            neither = report()
            self.assertNotEqual(legacy, neither)
            self.assertEqual(
                report(
                    f"--self-index={holder_direct}",
                    f"--tested-index={routed_index}",
                ),
                legacy,
            )
            self.assertEqual(
                report(
                    f"--self-index={holder_index}",
                    f"--tested-index={between}",
                    f"--tested-index={routed_index}",
                ),
                neither,
            )
            with self.assertRaisesRegex(
                ValueError,
                "@@//t:between has the child @@//t:routed, of which no matching "
                "index is given",
            ):
                report(f"--self-index={holder_index}", f"--tested-index={between}")
            with self.assertRaisesRegex(
                ValueError,
                r"the cells are of holder_\w+, not of the cell routed_\w+ that "
                "@@//t:routed's matching index names",
            ):
                report(f"--self-index={routed_index}")
            with self.assertRaises(programs.ProgramError) as refused:
                report(
                    f"--tested={files / 'routed_cells.binpb'}",
                    f"--self-index={holder_index}",
                )
            self.assertIn(
                "give the tested cells as --tested or as --self-index and "
                "--tested-index, not both",
                str(refused.exception),
            )

            (files / "holder_cells.binpb").write_bytes(
                holder_cell.library("sky130A").SerializeToString(deterministic=True)
            )
            with self.assertRaisesRegex(ValueError, "on sky130A, not on gf180mcuD"):
                report(
                    f"--self-index={holder_index}",
                    f"--tested-index={between}",
                    f"--tested-index={routed_index}",
                )

    def test_the_evidence_is_of_the_report_s_measurement(self) -> None:
        """With `--evidence`, the program writes, beside the report, the
        target's matching evidence of the same measurement: the target and
        its cell as its own index names them, each group and rule as the
        report gives them, with the parts that each verdict depends on, the
        contacts' count apart and each shared net's wiring among them; and
        what it was measured of beside the cell, each a digest, which
        another configuration, another graph of targets and another circuit
        under the same drawing change, each its own. A measurement that
        stops is evidence of its failure."""
        pdk = pdk_testing.load("gf180mcuD")
        routed_cell = routed_layout(NoParameters(), pdk)
        holder_cell = holder_layout(NoParameters(), pdk, children=[routed_cell])
        index_program = own_path("ledare/signoff/matching/matching_index_program")
        with tempfile.TemporaryDirectory() as directory:
            files = Path(directory)
            for name, cell in (("holder", holder_cell), ("routed", routed_cell)):
                (files / f"{name}_cells.binpb").write_bytes(
                    cell.library(pdk.name).SerializeToString(deterministic=True)
                )

            def index(file: str, target: str, *given: str) -> str:
                written = files / f"{file}_index.binpb"
                programs.ran(
                    index_program,
                    [
                        f"--pdk={pdk.name}",
                        f"--target=@@//t:{target}",
                        *given,
                        f"--index={written}",
                    ],
                )
                return str(written)

            holder_cells = f"--cells={files / 'holder_cells.binpb'}"
            routed_index = index(
                "routed", "routed", f"--cells={files / 'routed_cells.binpb'}"
            )
            between = index("between", "between", "--child=@@//t:routed")
            direct = [
                f"--self-index={index('holder', 'holder', holder_cells, '--child=@@//t:routed')}",
                f"--tested-index={routed_index}",
            ]
            through = [
                f"--self-index={index('holder_through', 'holder', holder_cells, '--child=@@//t:between')}",
                f"--tested-index={between}",
                f"--tested-index={routed_index}",
            ]
            given_config = signoff_lib.path_of(pdk, "matching_config.binpb")

            def measured(
                indices: Sequence[str],
                package: circuit_pb2.Package | None = None,
                config: bytes | Path = given_config,
            ) -> tuple[
                matching_report_pb2.MatchingReport,
                matching_evidence_pb2.MatchingEvidence,
            ]:
                found = programs.run(
                    matching_program.PROGRAM,
                    [
                        "report",
                        f"--pdk={pdk.name}",
                        "--descriptor={descriptor}",
                        f"--cells={files / 'holder_cells.binpb'}",
                        "--circuit={circuit}",
                        "--config={config}",
                        *indices,
                        "--evidence={evidence}",
                        "--report={report}",
                    ],
                    {
                        "descriptor": pdk.descriptor.SerializeToString(),
                        "circuit": (
                            package or holder(NoParameters(), pdk).package
                        ).SerializeToString(deterministic=True),
                        "config": config,
                    },
                    ["report", "evidence"],
                )
                return (
                    matching_report_pb2.MatchingReport.FromString(found["report"]),
                    matching_evidence_pb2.MatchingEvidence.FromString(
                        found["evidence"]
                    ),
                )

            report, evidence = measured(direct)
            self.assertEqual(evidence_testing.differences(report, evidence), [])
            self.assertEqual(evidence.format, 2)
            self.assertEqual(
                (evidence.target, evidence.pdk, evidence.cell, evidence.fingerprint),
                ("@@//t:holder", pdk.name, holder_cell.name, holder_cell.fingerprint()),
            )
            self.assertEqual(
                evidence.outcome, matching_evidence_pb2.MatchingEvidence.MEASURED
            )
            provenance = evidence.provenance
            for digest in (
                provenance.circuit,
                provenance.descriptor,
                provenance.configuration,
                provenance.coverage,
            ):
                self.assertRegex(digest, evidence_testing.DIGEST)
            (group,) = evidence.groups
            self.assertEqual((group.path, list(group.members)), ("X1", ["M1", "M2"]))
            rules = {rule.rule: rule for rule in group.rules}
            contacts = rules["same_contact_positions"]
            self.assertEqual(
                [(part.name, part.WhichOneof("amount")) for part in contacts.parts],
                [("value", "float_value"), ("count", "int_value")],
            )
            self.assertEqual(contacts.parts[0].float_value, contacts.value)
            # The pair shares its tail, by the pair's own name of the net.
            self.assertEqual(
                [part.name for part in rules["equal_wiring"].parts], ["tail"]
            )
            self.assertEqual(
                [part.name for part in rules["common_centroid"].parts], ["value"]
            )

            def apart(
                other: matching_evidence_pb2.MatchingEvidence,
            ) -> list[str]:
                return [
                    field
                    for field in ("circuit", "descriptor", "configuration", "coverage")
                    if getattr(other.provenance, field) != getattr(provenance, field)
                ]

            # Another graph of the same targets, the pair below a target
            # without a layout: another coverage, and the same measurements
            # but the same wiring's words and whose they are. The pair is no
            # child of the holder's, so its shortfalls are the holder's, a
            # judgment of the report alone, and the holder measures its
            # group along its own axes and its same wiring in its own names
            # of the pair's net (`X1/tail`), where, the pair its child, the
            # group is measured along X1's axes and the rules of its drawing
            # and wiring are the pair's own measurement, in the pair's names
            # (`tail`), which the report labels.
            report_through, evidence_through = measured(through)
            self.assertEqual(apart(evidence_through), ["coverage"])
            wiring = rules["equal_wiring"]
            (through_group,) = evidence_through.groups
            wiring_through = {r.rule: r for r in through_group.rules}["equal_wiring"]
            self.assertEqual((wiring.namespace, wiring_through.namespace), ("X1", ""))
            self.assertEqual((group.frame, through_group.frame), ("X1", ""))
            self.assertEqual(rules["common_centroid"].namespace, "X1")
            self.assertIn(" on tail ", wiring.detail)
            self.assertIn(" on X1/tail ", wiring_through.detail)
            self.assertEqual(wiring.value, wiring_through.value)
            self.assertEqual(
                evidence_testing.differences(report_through, evidence_through), []
            )
            self.assertTrue(any(r.inner for g in report.groups for r in g.rules))
            self.assertFalse(
                any(r.inner for g in report_through.groups for r in g.rules)
            )

            def unworded(
                groups: Sequence[matching_evidence_pb2.MatchingGroupEvidence],
            ) -> list[matching_evidence_pb2.MatchingGroupEvidence]:
                """Copies of `groups` without the same wiring's words, nor
                whose axes and names each is measured along and in."""
                found = []
                for given in groups:
                    copied = matching_evidence_pb2.MatchingGroupEvidence()
                    copied.CopyFrom(given)
                    copied.frame = ""
                    for rule in copied.rules:
                        rule.namespace = ""
                        if rule.rule == "equal_wiring":
                            rule.detail = ""
                    found.append(copied)
                return found

            self.assertEqual(
                unworded(evidence_through.groups), unworded(evidence.groups)
            )

            def unjudged(
                found: matching_report_pb2.MatchingReport,
            ) -> matching_report_pb2.MatchingReport:
                """`found` with no shortfall a placed block's, nor the same
                wiring's words."""
                copied = matching_report_pb2.MatchingReport()
                copied.CopyFrom(found)
                for group in copied.groups:
                    for rule in group.rules:
                        rule.inner = False
                        if rule.rule == "equal_wiring":
                            rule.detail = ""
                return copied

            self.assertEqual(unjudged(report_through), unjudged(report))

            # Another poly resistance, by which the same wiring meshes.
            config = matching_config_pb2.MatchingConfig.FromString(
                given_config.read_bytes()
            )
            config.poly_resistance.typical.value *= 2
            _, evidence_config = measured(direct, config=config.SerializeToString())
            self.assertEqual(apart(evidence_config), ["configuration"])

            def circuit() -> circuit_pb2.Package:
                """The holder's circuit, a copy, which a test may change."""
                found = circuit_pb2.Package()
                found.CopyFrom(holder(NoParameters(), pdk).package)
                return found

            def devices(package: circuit_pb2.Package) -> dict[str, circuit_pb2.Mosfet]:
                return {
                    device.name: device.mosfet
                    for module in package.modules
                    for device in module.netlist.devices
                    if module.name.startswith("routed")
                }

            # Keep the drawn module in the package but disconnect it from
            # the schematic tree whose digest the evidence would carry.
            disconnected = circuit()
            top = next(m for m in disconnected.modules if m.name == disconnected.top)
            top.netlist.instances[0].module = "other"
            with self.assertRaisesRegex(
                ValueError, "the drawing places routed_.* at holder_.*/X1"
            ):
                measured(direct, package=disconnected)

            # The pair's source and drain swapped: the same drawing, another
            # circuit.
            swapped = circuit()
            m1 = devices(swapped)["M1"]
            m1.s, m1.d = m1.d, m1.s
            _, evidence_swapped = measured(direct, package=swapped)
            self.assertEqual(apart(evidence_swapped), ["circuit"])
            self.assertEqual(evidence_swapped.fingerprint, evidence.fingerprint)

            # A gate that the drawing doesn't have: the fingers aren't the
            # circuit's, which the report's error says and the evidence too.
            regated = circuit()
            devices(regated)["M1"].g = "bias"
            report_failed, evidence_failed = measured(direct, package=regated)
            self.assertTrue(report_failed.error)
            self.assertEqual(
                evidence_testing.differences(report_failed, evidence_failed), []
            )
            self.assertEqual(
                evidence_failed.outcome, matching_evidence_pb2.MatchingEvidence.FAILED
            )
            self.assertEqual(apart(evidence_failed), ["circuit"])

    def test_a_child_s_evidence_is_what_its_groups_are_compared_with(self) -> None:
        """With `--child-evidence`, the report compares a placed child's
        groups with what the child's own report measured of its cell by
        itself, rather than measuring the cell again: the same report and
        evidence as where it measures the cell again, and as of the
        child's cells (`--tested`). A child whose measurement stopped stops
        the report, with its error, given or made again alike. Evidence
        that isn't the child's, as its index names it and as the report
        derives its inputs, is refused before its outcome is read: of
        another format, process or cell, of a target that isn't a child
        (one below a target without a layout), of another configuration,
        circuit or coverage, and two of one target that disagree; evidence
        of a child whose cell isn't placed is left alone."""
        pdk = pdk_testing.load("gf180mcuD")
        routed_cell = routed_layout(NoParameters(), pdk)
        holder_cell = holder_layout(NoParameters(), pdk, children=[routed_cell])
        index_program = own_path("ledare/signoff/matching/matching_index_program")
        given_config = signoff_lib.path_of(pdk, "matching_config.binpb")
        doubled = matching_config_pb2.MatchingConfig.FromString(
            given_config.read_bytes()
        )
        doubled.poly_resistance.typical.value *= 2
        with tempfile.TemporaryDirectory() as directory:
            files = Path(directory)
            for name, cell in (("holder", holder_cell), ("routed", routed_cell)):
                (files / f"{name}_cells.binpb").write_bytes(
                    cell.library(pdk.name).SerializeToString(deterministic=True)
                )

            def index(file: str, target: str, *given: str) -> str:
                written = files / f"{file}_index.binpb"
                programs.ran(
                    index_program,
                    [
                        f"--pdk={pdk.name}",
                        f"--target=@@//t:{target}",
                        *given,
                        f"--index={written}",
                    ],
                )
                return str(written)

            holder_cells = f"--cells={files / 'holder_cells.binpb'}"
            routed_cells = f"--cells={files / 'routed_cells.binpb'}"
            routed_index = index("routed", "routed", routed_cells)
            index("extra", "extra")
            routed_extra = index(
                "routed_extra", "routed", routed_cells, "--child=@@//t:extra"
            )
            between = index("between", "between", "--child=@@//t:routed")
            other = index("other", "other", holder_cells)
            direct = [
                f"--self-index={index('holder', 'holder', holder_cells, '--child=@@//t:routed')}",
                f"--tested-index={routed_index}",
            ]
            through = [
                f"--self-index={index('through', 'holder', holder_cells, '--child=@@//t:between')}",
                f"--tested-index={between}",
                f"--tested-index={routed_index}",
            ]
            unused = [
                f"--self-index={index('holder_unused', 'holder', holder_cells, '--child=@@//t:other', '--child=@@//t:routed')}",
                f"--tested-index={routed_index}",
                f"--tested-index={other}",
            ]

            def circuit(top: str) -> circuit_pb2.Package:
                """The holder's or the pair's own circuit, a copy."""
                found = circuit_pb2.Package()
                block = holder if top == "holder" else routed
                found.CopyFrom(block(NoParameters(), pdk).package)
                return found

            def regated(package: circuit_pb2.Package) -> circuit_pb2.Package:
                """`package` with the pair's M1 on a gate that the drawing
                doesn't have: its fingers aren't the circuit's."""
                for module in package.modules:
                    for device in module.netlist.devices:
                        if module.name.startswith("routed") and device.name == "M1":
                            device.mosfet.g = "bias"
                return package

            def swapped(package: circuit_pb2.Package) -> circuit_pb2.Package:
                for module in package.modules:
                    for device in module.netlist.devices:
                        if module.name.startswith("routed") and device.name == "M1":
                            m = device.mosfet
                            m.s, m.d = m.d, m.s
                return package

            def run(
                top: str,
                indices: Sequence[str],
                package: circuit_pb2.Package | None = None,
                config: bytes | Path = given_config,
                children: Sequence[bytes] = (),
            ) -> tuple[bytes, bytes]:
                """The report and the evidence of `top`'s cells."""
                evidence_files = []
                for k, child in enumerate(children):
                    path = files / f"child_{k}.binpb"
                    path.write_bytes(child)
                    evidence_files.append(f"--child-evidence={path}")
                found = programs.run(
                    matching_program.PROGRAM,
                    [
                        "report",
                        f"--pdk={pdk.name}",
                        "--descriptor={descriptor}",
                        f"--cells={files / f'{top}_cells.binpb'}",
                        "--circuit={circuit}",
                        "--config={config}",
                        *indices,
                        *evidence_files,
                        "--evidence={evidence}",
                        "--report={report}",
                    ],
                    {
                        "descriptor": pdk.descriptor.SerializeToString(),
                        "circuit": (package or circuit(top)).SerializeToString(
                            deterministic=True
                        ),
                        "config": config,
                    },
                    ["report", "evidence"],
                )
                return found["report"], found["evidence"]

            routed_report, routed_evidence = run(
                "routed", [f"--self-index={routed_index}"]
            )
            # The pair's evidence, as its action writes it; the holder's
            # report of it, of the pair measured again and of its cells.
            given, given_evidence = run("holder", direct, children=[routed_evidence])
            again, again_evidence = run("holder", direct)
            self.assertEqual(given, again)
            self.assertEqual(given_evidence, again_evidence)
            legacy = programs.run(
                matching_program.PROGRAM,
                [
                    "report",
                    f"--pdk={pdk.name}",
                    "--descriptor={descriptor}",
                    holder_cells,
                    "--circuit={circuit}",
                    f"--config={given_config}",
                    f"--tested={files / 'routed_cells.binpb'}",
                    "--report={report}",
                ],
                {
                    "descriptor": pdk.descriptor.SerializeToString(),
                    "circuit": circuit("holder").SerializeToString(deterministic=True),
                },
                ["report"],
            )["report"]
            self.assertEqual(given, legacy)
            reported = matching_report_pb2.MatchingReport.FromString(given)
            self.assertTrue(any(r.inner for g in reported.groups for r in g.rules))
            # Two alike are one.
            self.assertEqual(
                run("holder", direct, children=[routed_evidence, routed_evidence])[0],
                given,
            )

            # A child whose cell isn't placed: its evidence is left alone,
            # even of another configuration.
            other_evidence = run(
                "holder", [f"--self-index={other}"], config=doubled.SerializeToString()
            )[1]
            self.assertEqual(
                run("holder", unused, children=[other_evidence, routed_evidence])[0],
                given,
            )

            def evidence_of(
                change: Callable[[matching_evidence_pb2.MatchingEvidence], None],
            ) -> bytes:
                found = matching_evidence_pb2.MatchingEvidence.FromString(
                    routed_evidence
                )
                change(found)
                return found.SerializeToString(deterministic=True)

            def refused(
                pattern: str, *children: bytes, indices: Sequence[str] = direct
            ) -> None:
                with self.assertRaisesRegex(ValueError, pattern):
                    run("holder", indices, children=children)

            # A pre-inheritance measurement is stale even when all of the
            # circuit, drawing and configuration digests match.
            for old in (0, 1):
                refused(
                    f"is no matching evidence of format 2: its format is {old}",
                    evidence_of(lambda e, old=old: setattr(e, "format", old)),
                )
            refused(
                "is @@//t:routed's matching evidence on sky130A, not on gf180mcuD",
                evidence_of(lambda e: setattr(e, "pdk", "sky130A")),
            )
            refused(
                "is @@//t:routed's matching evidence of no outcome",
                evidence_of(lambda e: e.ClearField("outcome")),
            )
            refused(
                "is stale: @@//t:routed's matching evidence is of the cell "
                rf"{routed_cell.name} drawn as 0, but its matching index names",
                evidence_of(lambda e: setattr(e, "fingerprint", "0")),
            )
            refused(
                "is the matching evidence of @@//t:routed, which isn't a direct child "
                "of @@//t:holder",
                routed_evidence,
                indices=through,
            )
            stale_config = run(
                "routed",
                [f"--self-index={routed_index}"],
                config=doubled.SerializeToString(),
            )[1]
            refused(
                "are two matching evidences of @@//t:routed that disagree",
                routed_evidence,
                stale_config,
            )
            refused(
                "is stale: @@//t:routed's matching evidence was measured of another "
                "matching configuration than this report's",
                stale_config,
            )
            refused(
                "measured of another circuit than this report's",
                run(
                    "routed",
                    [f"--self-index={routed_index}"],
                    package=swapped(circuit("routed")),
                )[1],
            )
            refused(
                "measured of another coverage than this report's",
                run(
                    "routed",
                    [
                        f"--self-index={routed_extra}",
                        f"--tested-index={files / 'extra_index.binpb'}",
                    ],
                )[1],
            )
            # A report is no evidence.
            with self.assertRaises(Exception) as decoded:
                run("holder", direct, children=[routed_report])
            self.assertRegex(
                str(decoded.exception),
                "MatchingEvidence|is no matching evidence of format 2",
            )

            # The pair's measurement stopped: so does the holder's, with its
            # error, whether its evidence is given or the pair measured
            # again; evidence of another input is stale even so.
            failed_child = run(
                "routed",
                [f"--self-index={routed_index}"],
                package=regated(circuit("routed")),
            )[1]
            failed_evidence = matching_evidence_pb2.MatchingEvidence.FromString(
                failed_child
            )
            self.assertEqual(
                failed_evidence.outcome, matching_evidence_pb2.MatchingEvidence.FAILED
            )
            holder_regated = regated(circuit("holder"))
            failed_given = run(
                "holder", direct, package=holder_regated, children=[failed_child]
            )
            self.assertEqual(
                failed_given, run("holder", direct, package=holder_regated)
            )
            failed_report = matching_report_pb2.MatchingReport.FromString(
                failed_given[0]
            )
            self.assertEqual(
                failed_report.error,
                f"X1 ({routed_cell.name}), whose cell its block's own test checks, "
                f"can't be measured by itself: {failed_evidence.error}",
            )
            self.assertFalse(failed_report.groups)
            self.assertEqual(
                matching_evidence_pb2.MatchingEvidence.FromString(
                    failed_given[1]
                ).outcome,
                matching_evidence_pb2.MatchingEvidence.FAILED,
            )
            with self.assertRaisesRegex(
                ValueError, "measured of another matching configuration"
            ):
                run(
                    "holder",
                    direct,
                    package=holder_regated,
                    children=[
                        run(
                            "routed",
                            [f"--self-index={routed_index}"],
                            package=regated(circuit("routed")),
                            config=doubled.SerializeToString(),
                        )[1]
                    ],
                )


# --- The report and what the target lists ------------------------------------


class ReportTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.block = _shapes_pair(self.pdk, "moderate")
        self.cell = _two(self.block)
        self.cell.add("m3", Rect(700, -1000, 1000, 2000), "x")
        self.cell.freeze()

    def test_summary(self) -> None:
        """MA and MB side by side, each its source outside, without dummies,
        and another net's column over MA's gate, but for 0.1 um."""
        report = _report(self.cell, self.block.package, "gf180mcuD", status=1)
        self.assertEqual(
            report.summary(_unlisted(report)),
            f"Matching of {self.block.name} on gf180mcuD: 1 of 1 groups fall "
            "short of their level\n"
            "  MA+MB (moderate): meets minimal; current_direction: sources on the "
            "left: 1 of\n"
            "    MA's 1 finger and 0 of MB's 1, 100 % apart (limit 0 %); "
            "interdigitation:\n"
            "    centroids 2.7 um apart along x, 1.00 of the group's extent there "
            "(2.7 um)\n"
            "    (limit 0.4); end_dummies: at a diffusion's end: 1 of MA's 1 finger "
            "and 1 of\n"
            "    MB's 1 (limit 0); equal_metal_coverage: m3 over 60 % of MA's gate area "
            "and\n"
            "    0 % of MB's (limit 1 %)",
        )

    def test_listed(self) -> None:
        """The test passes if the rules that fall short are exactly those
        listed; a listed group's other rules are still checked. Each problem
        names its item as known_violations takes it, "MA+MB: end_dummies"."""
        report = _report(self.cell, self.block.package, "gf180mcuD", status=1)
        failing = report.shortfalls(report.groups[0])
        self.assertEqual(
            failing,
            [
                "current_direction",
                "interdigitation",
                "end_dummies",
                "equal_metal_coverage",
            ],
        )
        _assert_problems(
            self,
            report,
            [
                f"MA+MB: {rule} falls short, which known_violations doesn't list for matching on gf180mcuD"
                for rule in failing
            ],
        )
        listed = {rule: "on purpose" for rule in failing}
        report = _report(
            self.cell, self.block.package, "gf180mcuD", {"MB+MA": listed}, status=0
        )
        _assert_problems(self, report, [])
        known = {r.rule: r.known for r in report.groups[0].rules}
        self.assertEqual(known["end_dummies"], "on purpose")
        self.assertEqual(known["proximity"], "")
        # A listed group falls short of a rule that isn't listed.
        del listed["current_direction"]
        report = _report(
            self.cell, self.block.package, "gf180mcuD", {"MA+MB": listed}, status=1
        )
        _assert_problems(
            self,
            report,
            [
                "MA+MB: current_direction falls short, which known_violations doesn't list for matching on gf180mcuD"
            ],
        )
        listed["current_direction"] = "on purpose"
        # A listed rule that the group meets, and entries naming nothing.
        report = _report(
            self.cell,
            self.block.package,
            "gf180mcuD",
            {
                "MA+MB": {
                    **listed,
                    "proximity": "why",
                    "compact_placement": "why",
                    "x": "",
                    "equal_coupling_per_unit": "why",
                    "wiring_drop_match": "why",
                },
                "MA+MC": {"end_dummies": "why"},
            },
            status=1,
        )
        _assert_problems(
            self,
            report,
            [
                "known_violations lists MA+MB: proximity for matching, which MA+MB "
                "meets: remove it from the list",
                "known_violations lists MA+MB: compact_placement for matching, which "
                "MA+MB's intents don't ask for",
                "known_violations lists MA+MB: equal_coupling_per_unit for matching, which the "
                "symmetry test checks: list it under symmetry",
                "known_violations lists MA+MB: wiring_drop_match for matching, which the "
                "symmetry test checks: list it under drops as MA+MB",
                "known_violations lists MA+MB: x for matching, but 'x' is no rule of "
                "the check's (see matching_rules.RULES)",
                "known_violations lists MA+MC: end_dummies for matching, but MA+MC is no "
                f"matched group of {self.block.name}",
            ],
        )
        # An entry without a reason lists nothing, whether the rule falls
        # short or not.
        report = _report(
            self.cell,
            self.block.package,
            "gf180mcuD",
            {"MA+MB": {**listed, "end_dummies": " ", "proximity": ""}},
            status=1,
        )
        _assert_problems(
            self,
            report,
            [
                "MA+MB: end_dummies falls short, which known_violations doesn't list for matching on gf180mcuD",
                "known_violations lists MA+MB: end_dummies for matching, with no reason",
                "known_violations lists MA+MB: proximity for matching, with no reason",
            ],
        )

    def test_known_arguments(self) -> None:
        """`--listed` binaries for the matching check, by group, its members in
        order, then rule: a placed block's group after its path, and a why with
        bars of its own, each marking its rule; another check's is refused, and
        a group's rule listed twice, in two orders of its members."""
        report = matching_report_pb2.MatchingReport(cell="c", pdk="gf180mcuD")
        for name, rules in (
            ("M1+M2", ("end_dummies", "proximity")),
            ("X1/M1+M2", ("equal_metal_coverage",)),
        ):
            group = report.groups.add(name=name, level="moderate")
            for rule in rules:
                group.rules.add(rule=rule, passed=False)
        valid = exceptions_pb2.CheckExceptions(
            check="matching",
            items=[
                exceptions_pb2.ExtractedItem(name="M2+M1: end_dummies", why="a | b"),
                exceptions_pb2.ExtractedItem(name="M2+M1: proximity", why="c"),
                exceptions_pb2.ExtractedItem(
                    name="X1/M2+M1: equal_metal_coverage", why="d"
                ),
            ],
        )
        marked = judged_testing.judged(report, listed=[valid], status=0)
        self.assertEqual(
            {g.name: {r.rule: r.known for r in g.rules} for g in marked.groups},
            {
                "M1+M2": {"end_dummies": "a | b", "proximity": "c"},
                "X1/M1+M2": {"equal_metal_coverage": "d"},
            },
        )
        _assert_problems(self, marked, [])
        wrong = exceptions_pb2.CheckExceptions(
            check="symmetry",
            items=[
                exceptions_pb2.ExtractedItem(
                    name="M1+M2: equal_coupling_per_unit", why="why"
                )
            ],
        )
        with self.assertRaisesRegex(ValueError, "names 'symmetry'"):
            judged_testing.judged(report, listed=[wrong], status=0)
        dup = exceptions_pb2.CheckExceptions(
            check="matching",
            items=[
                exceptions_pb2.ExtractedItem(name="M1+M2: end_dummies", why="a"),
                exceptions_pb2.ExtractedItem(name="M2+M1: end_dummies", why="b"),
            ],
        )
        with self.assertRaisesRegex(
            ValueError, re.escape("matching lists M1+M2: end_dummies twice")
        ):
            judged_testing.judged(report, listed=[dup], status=0)

    def test_unchecked(self) -> None:
        """Groups of instances have no rules yet: they are listed, and
        known_violations can't name them."""
        child = _shapes_pair(self.pdk)
        netlist = Netlist()
        for name in ("X1", "X2"):
            netlist.add(name, child, a="a", b="b", g="g", s="s", vss="vss")
        netlist.add_intents(*moderate_match(("X1", "X2")))
        block = fragment(netlist, "twins")
        cell = Cell(block.name)
        cell.freeze()
        report = _report(
            cell,
            block.package,
            "gf180mcuD",
            {"X1+X2": {"end_dummies": "why"}},
            status=1,
        )
        unknown = [
            "known_violations lists X1+X2: end_dummies for matching, but X1+X2 isn't "
            "checked: its members are instances, which have no rules yet"
        ]
        self.assertEqual(
            report.summary(unknown),
            f"Matching of {block.name} on gf180mcuD: no group is checked\n"
            "  X1+X2 (moderate): not checked: its members are instances, which "
            "have no rules\n"
            "    yet",
        )
        _assert_problems(self, report, unknown)

    def test_unrecognised_passives(self) -> None:
        """A layout whose strips aren't the schematic's resistors can't be
        measured: the report says why, and so does its summary."""
        unit = self.pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist = Netlist()
        netlist.add("R1", unit, a="a", b="m", body="vss")
        netlist.add("R2", unit, a="m", b="b", body="vss")
        netlist.add_intents(*moderate_match(("R1", "R2")))
        block = netlist.build("divider", [inout("a"), inout("b"), ground("vss")])
        cell = Cell(block.name)
        cell.add("resistor", Rect(0, 0, 1000, 5000))
        cell.add("poly", Rect(0, 5000, 1000, 6000), "a")
        cell.freeze()
        report = _report(cell, block.package, "gf180mcuD", status=1)
        self.assertEqual(list(report.groups), [])
        self.assertIn("its passives aren't the schematic's", report.error)
        self.assertIn("heads on upper end, not on two opposite ends", report.error)
        self.assertTrue(
            report.summary([report.error]).startswith(
                f"Matching of {block.name} on gf180mcuD: its devices couldn't be "
                "recognised:\n"
            )
        )

    def test_what_the_library_cant_hold_is_refused(self) -> None:
        """The cell is read of its library, which holds one cell of a name
        and cell.proto's sources: two cells of one name that draw alike in
        other orders are refused by name, as a shape of a source that
        cell.proto doesn't name is; a cell that places itself is refused at
        once, where a hierarchy of any depth else is read
        (decisions/layout_library.md, "A cell records each MIM capacitor and
        resistor that it turns a quarter; ...")."""

        def package(*names: str) -> circuit_pb2.Package:
            found = circuit_pb2.Package(top=names[0])
            for name in names:
                found.modules.add(name=name).netlist.SetInParent()
            return found

        alias = Cell("aliases")
        boxes = (Rect(0, 0, 100, 50), Rect(150, 0, 250, 50))
        for name, order, offset in (("X1", boxes, 0), ("X2", boxes[::-1], 1000)):
            child = Cell("same")
            for box in order:
                child.add("m1", box, "n")
            child.freeze()
            alias.place(name, child).transform = Transform(offset, 0)
        alias.freeze()
        with self.assertRaisesRegex(ValueError, "two cells named same draw alike"):
            matching_program.report(alias, package("aliases", "same"), self.pdk)
        # Two of other drawings the library refuses itself, by their
        # fingerprints, which the guard leaves to it.
        other = Cell("others")
        for name, box in (("X1", boxes[0]), ("X2", boxes[1])):
            child = Cell("one")
            child.add("m1", box, "n")
            child.freeze()
            other.place(name, child)
        other.freeze()
        with self.assertRaisesRegex(CellError, "two different cells are named one"):
            matching_program.report(other, package("others", "one"), self.pdk)
        sourced = Cell("sourced")
        sourced.add("m1", Rect(0, 0, 100, 50), "n", source=123)
        sourced.freeze()
        with self.assertRaisesRegex(ValueError, "source 123, which cell.proto names"):
            matching_program.report(sourced, package("sourced"), self.pdk)
        # A matched pair 1,049 cells deep, which the cell's reading reads
        # there, as its group asks.
        pair = _shapes_pair(self.pdk, "minimal")
        deep = _two(pair)
        deep.freeze()
        names = []
        for i in range(1, 1050):
            parent = Cell(f"level{i}")
            parent.place("X", deep)
            parent.freeze()
            names.append(parent.name)
            deep = parent
        levels = package(*reversed(names))
        for module in levels.modules:
            module.netlist.instances.add(name="X")
        levels.modules.extend(pair.package.modules)
        report = matching_program.report(deep, levels, self.pdk)
        self.assertEqual(report.error, "")
        (group,) = report.groups
        self.assertEqual(group.name, "/".join(["X"] * 1049) + "/MA+MB")
        self.assertEqual(group.unchecked, "")
        self.assertTrue(group.rules)
        self.assertTrue(all(rule.passed for rule in group.rules))
        # A cell can't place itself (`Cell.place`); a library that holds
        # one is refused as the cells are read, at once.
        loop = Cell("loop")
        with self.assertRaisesRegex(CellError, "must be finished before it is placed"):
            loop.place("X", loop)
        library = cell_pb2.Library(top="loop", pdk=self.pdk.name)
        library.cells.add(name="loop").geometry.placements.add(name="X", cell="loop")
        with self.assertRaisesRegex(RecursionError, "maximum recursion depth"):
            programs.run(
                matching_program.PROGRAM,
                [
                    "report",
                    f"--pdk={self.pdk.name}",
                    "--descriptor={descriptor}",
                    "--cells={cells}",
                    "--circuit={circuit}",
                    "--config={config}",
                    "--report={report}",
                ],
                {
                    "descriptor": self.pdk.descriptor.SerializeToString(),
                    "cells": library.SerializeToString(),
                    "circuit": package("loop").SerializeToString(),
                    "config": _poly_only(self.pdk),
                },
                ["report"],
            )

    def test_a_cell_drawn_elsewhere_refuses_the_wiring(self) -> None:
        """A cell drawn elsewhere among the cells, which the same wiring
        can't read flat, is the electromigration check's error of it, which
        the report's error says, where a group asks for the same wiring."""
        block = _shapes_pair(self.pdk, level="moderate")
        cell = _two(block)
        cell.place("X9", Cell.from_gds("external", b"", []))
        cell.freeze()
        package = circuit_pb2.Package()
        package.CopyFrom(block.package)
        package.modules.add(name="external").netlist.SetInParent()
        report = matching_program.report(cell, package, self.pdk)
        self.assertIn("drawn elsewhere", report.error)

    def test_a_descriptor_without_poly_refuses_the_wiring(self) -> None:
        """A descriptor without poly, a TechError, as the network's rules
        raise it, where the wiring is first crossed, of a group whose
        members share a net."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        kept = [
            copy.deepcopy(layer)
            for layer in descriptor.layout.layers
            if layer.name != "poly"
        ]
        del descriptor.layout.layers[:]
        descriptor.layout.layers.extend(kept)
        # Nor any MOSFET marker, whose figures of poly the layout rules would
        # refuse first, nor the classes that name one.
        del descriptor.layout.mos_markers[:]
        unmarked = [
            copy.deepcopy(e) for e in descriptor.layout.mos_classes if not e.markers
        ]
        del descriptor.layout.mos_classes[:]
        descriptor.layout.mos_classes.extend(unmarked)
        block = _shapes_pair(self.pdk, level="moderate")
        cell = _gate_pads(block)
        cell.freeze()
        with self.assertRaisesRegex(TechError, "has no layer 'poly'"):
            matching_program.report(
                cell,
                block.package,
                Pdk(descriptor),
                poly_resistance=signoff_lib.poly_resistance(self.pdk),
            )

    def test_unrecognised(self) -> None:
        """A layout whose fingers aren't the schematic's can't be measured."""
        cell = Cell(self.block.name)
        _along_y(cell, 0, "s", "g", "a")
        cell.freeze()
        report = _report(cell, self.block.package, "gf180mcuD", status=1)
        self.assertIn(
            "MB has 1 finger in the schematic but 0 in the cell", report.error
        )
        # The error alone, one problem of its lines, which the test prints
        # as they are after the problem's two blanks.
        _assert_problems(self, report, [report.error])
        # The test of such a report fails on its error alone: what the block
        # lists names nothing that was measured.
        with tempfile.TemporaryDirectory() as directory:
            written = Path(directory) / "matching_report.binpb"
            written.write_bytes(report.report.SerializeToString())
            listed_path = Path(directory) / "matching.binpb"
            listed_path.write_bytes(
                exceptions_pb2.CheckExceptions(
                    check="matching",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="MA+MB: end_dummies", why="why"
                        )
                    ],
                ).SerializeToString()
            )
            code, printed = processes.run(
                processes.READING,
                [
                    "matching",
                    f"--report={written}",
                    f"--listed=matching|{listed_path}",
                ],
            )
        self.assertEqual(code, 1)
        self.assertNotIn("no matched group", printed)
        self.assertIn("MB has 1 finger in the schematic", printed)


def _waived(*members: str) -> circuit_pb2.Module:
    """A module of no device whose group of `members`, instances to the
    check, which it doesn't measure, is waived by the cells that state it."""
    module = circuit_pb2.Module()
    match = module.netlist.intents.add().match
    match.members.extend(members)
    match.geometry.append(circuit_pb2.MatchGroup.UNIT_DEVICES)
    return module


def _waiving(name: str, *stated: tuple[str, tuple[str, ...], str]) -> Cell:
    """A cell `name` whose drawings, "" its own and a subcell's by its
    path, waive groups by `stated`'s members; unfrozen, to place cells."""
    cell = Cell(name)
    cell.allow_unrelated_conductors = [
        AllowUnrelatedStatement(members, why)
        for path, members, why in stated
        if not path
    ]
    cell.subcells = [
        SubcellScope(
            path,
            Transform(),
            Rect(0, 0, 100, 100),
            allow_unrelated_conductors=(AllowUnrelatedStatement(members, why),),
        )
        for path, members, why in stated
        if path
    ]
    return cell


class AllowedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _waivers(
        self, top: Cell, modules: dict[str, circuit_pb2.Module]
    ) -> dict[str, list[tuple[str, str]]]:
        """Each group's waivers in the report of `top`, whose cells'
        modules are `modules`, by the cells' names."""
        package = circuit_pb2.Package(top=top.name)
        for name, module in modules.items():
            added = package.modules.add()
            added.CopyFrom(module)
            added.name = name
            added.netlist.SetInParent()
        report = matching_program.report(top, package, self.pdk)
        return {g.name: [(w.drawing, w.why) for w in g.waivers] for g in report.groups}

    def test_each_drawings_waiver_is_its_own(self) -> None:
        """A flattened subcell's statement that it allows other nets'
        conductors over a group's gates is reported at its path, as it
        covers its own drawing's conductors alone; the cell's own at the
        cell's, for the cell's own drawing alone, beside it; each by its
        path in the report's cell, a placed block's after its instance's;
        none where neither states it."""
        straps = ("first", ("M2", "M1"), "its straps")
        own = ("", ("M1", "M2"), "the block's")
        for path in ("", "X1"):
            for stated, expected in (
                ((straps,), [("first", "its straps")]),
                ((own, straps), [("", "the block's"), ("first", "its straps")]),
                ((), []),
            ):
                with self.subTest(path=path, stated=len(stated)):
                    held = _waiving("block", *stated)
                    held.freeze()
                    modules = {"block": _waived("M1", "M2")}
                    top = held
                    if path:
                        top = Cell("top")
                        top.place(path, held)
                        top.freeze()
                        modules["top"] = circuit_pb2.Module()
                    name = f"{path}/M1+M2" if path else "M1+M2"
                    prefixed = [
                        ("/".join(p for p in (path, drawing) if p), why)
                        for drawing, why in expected
                    ]
                    self.assertEqual(self._waivers(top, modules), {name: prefixed})

    def test_every_enclosing_cell_waives_by_the_members_paths(self) -> None:
        """A group of X3, placed inside X1, is waived by every cell that
        encloses it, each naming its members by their paths from it: X3's
        cell bare, X1's as X3/M1, the report's cell as X1/X3/M1, in any
        order; each by its own drawing and by each of its flattened
        subcells', at their paths in the report's cell. A cell that names
        them by another path, or names a part of the group, waives
        nothing."""
        x3 = _waiving("x3", ("", ("M1", "M2"), "the pair's own"))
        x3.freeze()
        x1 = _waiving(
            "x1",
            ("", ("X3/M1", "X3/M2"), "X1's strap"),
            ("s/t", ("X3/M1", "X3/M2"), "a nested subcell's"),
            ("", ("M1", "M2"), "X1's own group's"),
        )
        x1.place("X3", x3)
        x1.freeze()
        top = _waiving(
            "parent",
            ("", ("X1/X3/M2", "X1/X3/M1"), "the parent's track"),
            ("core", ("X1/X3/M1", "X1/X3/M2"), "core's column"),
            ("", ("X3/M1", "X3/M2"), "another path"),
            ("", ("X1/X3/M1",), "a part"),
        )
        top.place("X1", x1)
        top.freeze()
        modules = {
            "parent": circuit_pb2.Module(),
            "x1": circuit_pb2.Module(),
            "x3": _waived("M1", "M2"),
        }
        self.assertEqual(
            self._waivers(top, modules),
            {
                "X1/X3/M1+M2": [
                    ("", "the parent's track"),
                    ("X1", "X1's strap"),
                    ("X1/X3", "the pair's own"),
                    ("X1/s/t", "a nested subcell's"),
                    ("core", "core's column"),
                ]
            },
        )

    def test_a_parents_waiver_by_path_covers_its_own_crossing(self) -> None:
        """X1, a placed block that draws MA and MB and crosses MB's gate
        with its own m3, and its parent's m4 over MA's: the parent waives
        X1's group by its members' paths for its own routing, and a
        flattened subcell of the parent's, `core`, does for its own. Each
        crossing is its own drawing's, the parent's 60 % of MA's gate and
        X1's 20 % of MB's, and each waiver is at its own drawing; X1's
        crossing is no waiver's, as a parent's waiver covers its own
        routing over a placed block, never the block's own."""
        block = _shapes_pair(pdk_testing.load("gf180mcuD"))
        x1 = _two(block)
        # MA's channel is from x = 0.6 to 1.1 um, MB's from 3.3 to 3.8.
        x1.add("m3", Rect(3400, -1000, 3500, 2000), "y")
        x1.freeze()
        netlist = Netlist()
        netlist.add("X1", block, a="a1", b="b1", g="g", s="s", vss="vss")
        parent = fragment(netlist, "parent")
        top = Cell(parent.name)
        top.place("X1", x1)
        top.add("m4", Rect(700, -1000, 1000, 2000), "x")
        top.allow_unrelated_conductors = [
            AllowUnrelatedStatement(("X1/MB", "X1/MA"), "the parent's track")
        ]
        top.subcells = [
            SubcellScope(
                "core",
                Transform(),
                Rect(0, 0, 100, 100),
                allow_unrelated_conductors=(
                    AllowUnrelatedStatement(("X1/MA", "X1/MB"), "core's column"),
                ),
            )
        ]
        top.freeze()
        (group,) = _report(top, parent.package, "gf180mcuD", status=1).groups
        self.assertEqual(group.name, "X1/MA+MB")
        rule = _rules_of(group)["no_unrelated_conductors"]
        self.assertEqual(
            {c.drawing: round(c.percent, 6) for c in rule.crossings},
            {"": 60.0, "X1": 20.0},
        )
        self.assertEqual(
            [(w.drawing, w.why) for w in group.waivers],
            [("", "the parent's track"), ("core", "core's column")],
        )

    def test_a_tiles_crossing_is_no_waiver_of_the_blocks(self) -> None:
        """CA and CB, two units each, drawn in two tiles, subcells that each
        draw one unit of each (parallel passives, step 3a), flattened into
        the block's cell, the first tile's own m3 of x under CA's plate: a
        group drawn in tiles is the block's own layout's to waive, and its
        waiver covers its own drawing alone, so the report gives the
        crossing the tile's drawing, which no waiver covers, and the waiver
        the block's own."""
        mim = self.pdk.capacitor_class("mim").capacitor(
            w=units.um(6), l=units.um(6), multiplier=2
        )
        netlist = Netlist()
        netlist.add("CA", mim, a="top", b="ba")
        netlist.add("CB", mim, a="top", b="bb")
        netlist.add_intents(*precise_match(("CA", "CB")))
        block = netlist.build(
            "tiled",
            [
                inout("top"),
                inout("ba"),
                inout("bb"),
                inout("x", no_connect=True),
                ground("vss", no_connect=True),
            ],
        )

        def tile(crossed: bool) -> Cell:
            cell = Cell("tile")
            for name, bottom, x in (("CA", "ba", 0), ("CB", "bb", 9000)):
                cell.add("capm", Rect(x, -2500, x + 6000, 3500), "top")
                cell.add("m4", Rect(x - 600, -3100, x + 6600, 4100), bottom)
            if crossed:
                cell.add("m3", Rect(1000, -4000, 2000, 5000), "x")
            cell.subcell = True
            cell.freeze()
            return cell

        top = Cell(block.name)
        top.place("t0", tile(crossed=True))
        top.place("t1", tile(crossed=False)).transform = Transform(0, 12000)
        subcells.flatten(top, block.module)
        top.allow_unrelated_conductors = [
            AllowUnrelatedStatement(("CA", "CB"), "the block's columns")
        ]
        top.freeze()
        (group,) = _report(top, block.package, "gf180mcuD", status=1).groups
        self.assertEqual(group.name, "CA+CB")
        rule = _rules_of(group)["no_unrelated_conductors"]
        self.assertFalse(rule.passed)
        self.assertEqual([c.drawing for c in rule.crossings], ["t0"])
        self.assertEqual(
            [(w.drawing, w.why) for w in group.waivers],
            [("", "the block's columns")],
        )

    def test_a_parents_crossing_fails_whatever_a_subcells_allowance(self) -> None:
        """MA and MB drawn by a subcell `first`, which allows other nets'
        conductors over their gates, flattened into a cell whose own m3 of
        another net crosses MA's gate: the group falls short of no
        unrelated conductors by the cell's crossing, which the subcell's
        allowance covers not: the report gives the crossing the cell's own
        drawing, which waives nothing, and the waiver the subcell's; the
        subcell's drawing alone meets the rule."""
        block = _shapes_pair(pdk_testing.load("gf180mcuD"))
        for crossed in (False, True):
            with self.subTest(crossed=crossed):
                sub = _two(block)
                sub.allow_unrelated_conductors = [
                    AllowUnrelatedStatement(("MA", "MB"), "its straps")
                ]
                sub.subcell = True
                sub.freeze()
                top = Cell(block.name)
                top.place("first", sub)
                if crossed:
                    # MA's channel is from x = 0.6 to 1.1 um.
                    top.add("m3", Rect(700, -1000, 1000, 2000), "x")
                subcells.flatten(top, block.module)
                top.freeze()
                (group,) = _report(top, block.package, "gf180mcuD", status=1).groups
                rule = _rules_of(group)["no_unrelated_conductors"]
                self.assertEqual(rule.passed, not crossed)
                self.assertEqual(
                    [(c.drawing, round(c.percent, 6)) for c in rule.crossings],
                    [("", 60.0)] if crossed else [],
                )
                self.assertEqual(
                    [(w.drawing, w.why) for w in group.waivers],
                    [("first", "its straps")],
                )

    def test_each_crossing_is_its_own_drawings(self) -> None:
        """MA and MB drawn by a subcell `first`, whose own m3 of y crosses
        MB's gate and which waives the group for it, flattened into a cell
        whose own m4 of x crosses MA's and which waives the group for its
        straps, as a block restates a waiver for its straps over a
        subcell's group: each crossing is reported with its own drawing's
        share, the cell's 60 % of MA's gate and the subcell's 20 % of MB's,
        and each waiver at its own drawing, the cell's for its straps and
        the subcell's for its columns, neither for the other's."""
        block = _shapes_pair(pdk_testing.load("gf180mcuD"))
        sub = _two(block)
        # MB's channel is from x = 3.3 to 3.8 um.
        sub.add("m3", Rect(3400, -1000, 3500, 2000), "y")
        sub.allow_unrelated_conductors = [
            AllowUnrelatedStatement(("MA", "MB"), "its columns")
        ]
        sub.subcell = True
        sub.freeze()
        top = Cell(block.name)
        top.place("first", sub)
        top.add("m4", Rect(700, -1000, 1000, 2000), "x")
        top.allow_unrelated_conductors = [
            AllowUnrelatedStatement(("MB", "MA"), "the block's straps")
        ]
        subcells.flatten(top, block.module)
        top.freeze()
        (group,) = _report(top, block.package, "gf180mcuD", status=1).groups
        rule = _rules_of(group)["no_unrelated_conductors"]
        self.assertEqual(
            [(c.drawing, round(c.percent, 6)) for c in rule.crossings],
            [("", 60.0), ("first", 20.0)],
        )
        self.assertEqual(
            [(w.drawing, w.why) for w in group.waivers],
            [("", "the block's straps"), ("first", "its columns")],
        )

    def test_a_placed_blocks_nested_drawings_keep_their_paths(self) -> None:
        """X1, a placed block whose cell flattened its subcell `first`,
        which flattened its own, `inner`, turned a quarter: inner draws MA
        and MB, its own m3 over MB's gate, and waives the group; first's
        own m2 crosses MB's, waiving nothing; X1's own drawing passes a pin
        of inner's on, a copy over MA's gate that is inner's metal
        (`Layout.pass_pin`), widens it by a strip of its own (G13's), and
        waives the group for it; and the parent's m4 crosses MA's, waiving
        nothing. Each crossing is measured at its drawing's path in the
        parent, the copy at inner's with inner's own m3, and each waiver at
        its own; first's crossing and the parent's are no waiver's."""
        block = _shapes_pair(pdk_testing.load("gf180mcuD"))
        turn = Transform(0, 0, 90, False)
        inner = _two(block)
        # MA's channel is from x = 0.6 to 1.1 um, MB's from 3.3 to 3.8, as
        # inner draws them, which first turns a quarter.
        inner.add("m3", Rect(3400, -1000, 3500, 2000), "y")
        inner.allow_unrelated_conductors = [
            AllowUnrelatedStatement(("MA", "MB"), "its columns")
        ]
        inner.subcell = True
        inner.freeze()
        first = Cell(f"{block.name}/first")
        first.place("inner", inner).transform = turn
        first.add("m2", turn.rect(Rect(3300, -1000, 3350, 2000)), "w")
        first.subcell = True
        subcells.flatten(first, block.module)
        first.freeze()
        x1 = Cell(block.name)
        x1.place("first", first)
        subcells.flatten(x1, block.module)
        x1.add(
            "m3",
            turn.rect(Rect(700, -1000, 1000, 2000)),
            "z",
            cell_pb2.Shape.GENERATED,
            scope="first/inner",
        )
        x1.add(
            "m3",
            turn.rect(Rect(3600, -1000, 3700, 2000)),
            "z",
            cell_pb2.Shape.GENERATED,
            relaxed_strip=True,
        )
        x1.allow_unrelated_conductors = [
            AllowUnrelatedStatement(("MA", "MB"), "its strips")
        ]
        x1.freeze()
        parent, top = _parent(
            "parent", [(block, x1)], ("m4", turn.rect(Rect(600, -1000, 650, 2000)), "x")
        )
        (group,) = _report(top, parent.package, "gf180mcuD", status=1).groups
        self.assertEqual(group.name, "X1/MA+MB")
        rule = _rules_of(group)["no_unrelated_conductors"]
        shares = {c.drawing: round(c.percent, 6) for c in rule.crossings}
        self.assertEqual(
            shares,
            {"": 10.0, "X1": 20.0, "X1/first": 10.0, "X1/first/inner": 60.0},
        )
        waivers = {w.drawing: w.why for w in group.waivers}
        self.assertEqual(waivers, {"X1": "its strips", "X1/first/inner": "its columns"})
        self.assertEqual(sorted(shares.keys() - waivers.keys()), ["", "X1/first"])


if __name__ == "__main__":
    unittest.main()
