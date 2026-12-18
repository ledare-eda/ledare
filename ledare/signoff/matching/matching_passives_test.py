# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the matching check's rules on groups of resistors and of MIM
capacitors (the crate `matching_measures`' passives.rs, and its rules that
read places alone, through the check's program, matching_program.py): for each rule, strips or plates drawn with shapes that
meet it and that fall short of it; the rules that don't apply to a kind;
and a placed block's group under its parent's wire."""

from __future__ import annotations

import dataclasses
import unittest
from collections.abc import Collection, Sequence

from ledare import units
from ledare.layout import subcells
from ledare.layout.cell import Cell, PassiveUnitRecord, Shape
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows import inputs as rows_inputs
from ledare.layout.tech import Tech
from ledare.pdk import check_estimates, pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic import parts
from ledare.schematic.intents import minimal_match, moderate_match, precise_match
from ledare.schematic.schematic import Block, Netlist, ground, inout, inp
from ledare.signoff import passive_units, reports_pb2
from ledare.signoff.matching import judged_testing, matching_program

# The same wiring, and a MIM capacitor's top plate.
SAME_WIRING = "equal_wiring"
MIM = "capm"

# The strips' width and length, and the space between them: twice
# gf180mcuD's poly_high least, as the non-minimum size asks.
WIDTH = 2000
LENGTH = 5000
SPACE = 1000


def _resistors(
    pdk: Pdk,
    precise: bool = False,
    multiplier: int = 2,
    width: int = WIDTH,
    dummies: int = 0,
    other: bool = False,
    resistor_class: str = "poly_high",
    mim: bool = False,
) -> Block:
    """R1 and R2, loads from p to n1 and n2, of `multiplier` strips each,
    a group at moderate, or precise; with `dummies`, a dummy RD of that many
    strips, both its ends on vss; with `other`, RX, a strip of another
    net, from p to x; their bodies on vss; with `mim`, a MIM capacitor CM,
    from c to d, 5 um square."""
    netlist = Netlist()
    cls = pdk.resistor_class(resistor_class)
    w = None if cls.descriptor.fixed_width_nm else width
    for name, b in (("R1", "n1"), ("R2", "n2")):
        unit = cls.resistor(l=LENGTH, w=w, multiplier=multiplier)
        netlist.add(name, unit, a="p", b=b, body="vss")
    if dummies:
        unit = cls.resistor(l=LENGTH, w=w, multiplier=dummies)
        netlist.add("RD", unit, a="vss", b="vss", body="vss")
    if other:
        netlist.add("RX", cls.resistor(l=LENGTH, w=w), a="p", b="x", body="vss")
    if mim:
        capacitor = pdk.capacitor_class("mim").capacitor(w=5000, l=5000)
        netlist.add("CM", capacitor, a="c", b="d")
    netlist.add_intents(*(precise_match if precise else moderate_match)(("R1", "R2")))
    nets = ["p", "n1", "n2", *(["x"] if other else []), *(["c", "d"] if mim else [])]
    return netlist.build("loads", [*(inout(n) for n in nets), ground("vss")])


# Each letter of a row: the device whose strip it is, and its terminals' nets.
_LETTERS = {
    "A": ("R1", "p", "n1"),
    "B": ("R2", "p", "n2"),
    "D": ("RD", "vss", "vss"),
    "X": ("RX", "p", "x"),
}


def strip(
    cell: Cell,
    x: int,
    a: str,
    b: str,
    *,
    y: int = 0,
    width: int = WIDTH,
    length: int = LENGTH,
    flipped: bool = False,
    cuts: tuple[int, int] = (1, 1),
    head: int = 1000,
) -> None:
    """A strip drawn with shapes, upright at (x, y): its body on
    "resistor", a head `head` nm long on "poly" at each end, 1 um by
    default, terminal a at the top, or the bottom where `flipped`, with
    `cuts` contacts in the lower head and the upper, at its outer end."""
    below, above = (a, b) if flipped else (b, a)
    cell.add("resistor", Rect(x, y, x + width, y + length))
    # Each head from the body outwards, its contacts 0.4 um from its end.
    for net, y0, y1, cut, count in (
        (below, y - head, y, y - head + 400, cuts[0]),
        (above, y + length, y + length + head, y + length + head - 600, cuts[1]),
    ):
        cell.add("poly", Rect(x, y0, x + width, y1), net)
        for k in range(count):
            left = x + 100 + 300 * k
            cell.add("contact", Rect(left, cut, left + 200, cut + 200), net)


def row(
    cell: Cell,
    order: str,
    y: int = 0,
    gap: int = SPACE,
    flipped: Collection[str] = (),
) -> None:
    """Strips side by side from x = 0, `gap` apart, one a letter of
    `order` (`_LETTERS`; " " leaves a strip's room empty), the devices
    in `flipped` with terminal a at the bottom."""
    for k, letter in enumerate(order):
        if letter == " ":
            continue
        device, a, b = _LETTERS[letter]
        strip(cell, k * (WIDTH + gap), a, b, y=y, flipped=device in flipped)


def _group(block: Block, cell: Cell, pdk: Pdk) -> reports_pb2.MatchingGroup:
    """`block`'s one group in `cell`, as the check's action measures it,
    the non-minimum size by the PDK's figure or Ledare's estimate of it."""
    cell.freeze()
    report = matching_program.report(
        cell, block.package, pdk, filled=matching_program.answers(pdk)
    )
    assert not report.error, report.error
    (group,) = report.groups
    return group


def _rules(block: Block, cell: Cell, pdk: Pdk) -> dict[str, reports_pb2.MatchingRule]:
    return {rule.rule: rule for rule in _group(block, cell, pdk).rules}


def _verdicts(
    block: Block, cell: Cell, pdk: Pdk, names: Sequence[str]
) -> dict[str, bool]:
    rules = _rules(block, cell, pdk)
    return {name: rules[name].passed for name in names}


class ResistorsTest(unittest.TestCase):
    """Each rule on strips drawn with shapes."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _cell(self, block: Block, order: str, flipped: Collection[str] = ()) -> Cell:
        cell = Cell(block.name)
        row(cell, order, flipped=flipped)
        return cell

    def test_a_group_of_resistors_is_measured(self) -> None:
        """A row of dummies around R1 and R2 interdigitated meets moderate,
        each rule that its intents ask for measured, but those that guard
        against what a strip doesn't have, which pass with why."""
        block = _resistors(self.pdk, dummies=2)
        group = _group(block, self._cell(block, "DABBAD"), self.pdk)
        self.assertEqual(group.unchecked, "")
        self.assertEqual(group.meets, "moderate")
        self.assertEqual(
            [r.rule for r in group.rules],
            [
                "unit_devices",
                "gate_direction",
                "proximity",
                "current_direction",
                "interdigitation",
                "end_dummies",
                "equal_diffusion_lengths",
                "equal_metal_coverage",
                "no_mim_above",
                "non_minimum_size",
                "same_well",
                "equal_wiring",
                "same_contact_positions",
            ],
        )
        inapplicable = {r.rule: r.inapplicable for r in group.rules if r.inapplicable}
        self.assertEqual(
            list(inapplicable), ["equal_diffusion_lengths", "same_contact_positions"]
        )
        self.assertTrue(all(r.passed for r in group.rules))
        rules = {r.rule: r for r in group.rules}
        self.assertEqual(
            rules["unit_devices"].detail, "every strip 2 x 5 um, each head of 1 cut"
        )
        self.assertEqual(rules["same_well"].detail, "every strip in no n-well")
        self.assertEqual(
            rules["current_direction"].detail,
            "terminal a below: 0 of R1's 2 strips and 0 of R2's 2, 0 % apart",
        )

    def test_unit_devices(self) -> None:
        """A strip drawn narrower, or a head with another number of cuts, is
        another unit."""
        block = _resistors(self.pdk, multiplier=1)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1")
        strip(cell, 3000, "p", "n2", width=1800)
        rule = _rules(block, cell, self.pdk)["unit_devices"]
        self.assertFalse(rule.passed)
        self.assertAlmostEqual(rule.value, 0.2)
        self.assertIn("strips of 2 sizes", rule.detail)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1")
        strip(cell, 3000, "p", "n2", cuts=(1, 2))
        rule = _rules(block, cell, self.pdk)["unit_devices"]
        self.assertFalse(rule.passed)
        self.assertIn(
            "heads of 2 kinds, by their cuts: 1 and 2 (1 of R2); 1 and 1 (1 of R1)",
            rule.detail,
        )

    def test_same_well(self) -> None:
        """Every strip in one connected n-well, or every one in none, meets
        the same well, MP.13's; strips in two n-wells apart, a strip across
        a well's edge, or strips in an n-well beside strips in none, fall
        short of it, and unit devices, which holds their sizes and heads
        alone, still passes."""
        block = _resistors(self.pdk, dummies=2)

        def rules(*wells: Rect) -> dict[str, reports_pb2.MatchingRule]:
            # R1's strips at x = 3 and 12 um, R2's at 6 and 9 um, each 2 um
            # wide.
            cell = self._cell(block, "DABBAD")
            for well in wells:
                cell.add("nwell", well, "vdd")
            return _rules(block, cell, self.pdk)

        # One well under the row, and two that touch, as one region, their
        # edges across R2's left strip.
        for wells in (
            [Rect(-1000, -2000, 18000, 7000)],
            [Rect(-1000, -2000, 7000, 7000), Rect(7000, -2000, 18000, 7000)],
        ):
            with self.subTest(wells=wells):
                found = rules(*wells)
                self.assertTrue(found["same_well"].passed)
                self.assertEqual(found["same_well"].detail, "every strip in one n-well")
        # Two wells 0.1 um apart, between R2's strips.
        found = rules(Rect(-1000, -2000, 8500, 7000), Rect(8600, -2000, 18000, 7000))
        self.assertFalse(found["same_well"].passed)
        self.assertEqual(found["same_well"].value, 2)
        self.assertEqual(
            found["same_well"].detail,
            "strips in 2 n-wells: 2 in one (1 of R1 and 1 of R2), 2 in another (1 "
            "of R1 and 1 of R2)",
        )
        # A well's edge across R1's left strip.
        found = rules(Rect(4000, -2000, 18000, 7000))
        self.assertFalse(found["same_well"].passed)
        self.assertEqual(found["same_well"].value, 1)
        self.assertEqual(
            found["same_well"].detail,
            "strips in an n-well: 1 of R1 and 2 of R2; across an n-well's edge: 1 "
            "of R1",
        )
        self.assertTrue(found["unit_devices"].passed)
        # A well under the right half of the row, its edge between strips.
        found = rules(Rect(8500, -2000, 18000, 7000))
        self.assertFalse(found["same_well"].passed)
        self.assertEqual(found["same_well"].value, 2)
        self.assertEqual(
            found["same_well"].detail,
            "strips in an n-well: 1 of R1 and 1 of R2; in no n-well: 1 of R1 and 1 "
            "of R2",
        )
        self.assertTrue(found["unit_devices"].passed)

    def test_same_well_is_listed_apart_from_unit_devices(self) -> None:
        """A block lists the same well as a rule of its own: listed so, the
        test passes; listed as unit devices, which the group meets, it fails
        on both, the same well unlisted and unit devices listed for
        nothing."""
        block = _resistors(self.pdk, dummies=2)
        cell = self._cell(block, "DABBAD")
        cell.add("nwell", Rect(8500, -2000, 18000, 7000), "vdd")
        cell.freeze()
        filled = matching_program.answers(self.pdk)

        guideline_rules = pdk_testing.pdk_list(self.pdk.name).guideline_matching_rules

        def problems(rule: str, expected: list[str]) -> list[str]:
            """What the test printed of `expected`, the problems that it
            should fail with, `rule` listed (`Judged.printed_problems`)."""
            report = matching_program.report(
                cell, block.package, self.pdk, filled=filled
            )
            judged = judged_testing.judged(
                report,
                {"R2+R1": {rule: "why"}},
                guideline_rules=guideline_rules,
                status=1 if expected else 0,
            )
            return judged.printed_problems(expected)

        self.assertEqual(problems("same_well", []), [])
        expected = [
            "known_violations lists R1+R2: unit_devices for matching, which "
            "R1+R2 meets: remove it from the list",
            "R1+R2: same_well falls short, which guideline_declines doesn't list "
            "for matching on gf180mcuD",
            "matching: decline what guideline_declines doesn't list in the "
            'target\'s exceptions file: guideline_decline { check: "matching" '
            'pdk: "gf180mcuD" target: "<target>" why: "<why>" '
            'item { name: "R1+R2: same_well" } }',
        ]
        self.assertEqual(problems("unit_devices", expected), expected)

    def test_gate_direction(self) -> None:
        """A strip whose current runs along x, beside one along y."""
        block = _resistors(self.pdk, multiplier=1)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1")
        cell.add("resistor", Rect(4000, 0, 4000 + LENGTH, WIDTH))
        cell.add("poly", Rect(3000, 0, 4000, WIDTH), "n2")
        cell.add("poly", Rect(4000 + LENGTH, 0, 5000 + LENGTH, WIDTH), "p")
        rule = _rules(block, cell, self.pdk)["gate_direction"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 1)
        self.assertEqual(rule.detail, "currents along y: 1 of R1; along x: 1 of R2")

    def test_distance(self) -> None:
        block = _resistors(self.pdk, multiplier=1)
        for gap, passed in ((1000, True), (25000, False)):
            cell = Cell(block.name)
            strip(cell, 0, "p", "n1")
            strip(cell, WIDTH + gap, "p", "n2")
            rule = _rules(block, cell, self.pdk)["proximity"]
            self.assertEqual(rule.passed, passed)
            self.assertEqual(rule.value, gap / 1000)
        self.assertEqual(rule.detail, "their nearest strips 25 um apart")

    def test_current_direction(self) -> None:
        """R2 turned over carries its current the other way; a dummy, its
        ends on one net, carries none."""
        block = _resistors(self.pdk, dummies=2)
        rules = _rules(block, self._cell(block, "DABBAD", flipped=("R2",)), self.pdk)
        rule = rules["current_direction"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 100)
        self.assertEqual(
            rule.detail,
            "terminal a below: 0 of R1's 2 strips and 2 of R2's 2, 100 % apart",
        )
        rules = _rules(block, self._cell(block, "DABBAD", flipped=("RD",)), self.pdk)
        self.assertTrue(rules["current_direction"].passed)

    def test_interdigitation_common_centroid_and_dispersion(self) -> None:
        """ABBA interdigitates on a common centroid, but spreads A further
        than B; ABBA over BAAB spreads them alike; AABB spreads them alike,
        side by side."""
        block = _resistors(self.pdk, precise=True)
        names = ("interdigitation", "common_centroid", "equal_second_moments")
        self.assertEqual(
            _verdicts(block, self._cell(block, "AABB"), self.pdk, names),
            {
                "interdigitation": False,
                "common_centroid": False,
                "equal_second_moments": True,
            },
        )
        self.assertEqual(
            _verdicts(block, self._cell(block, "ABBA"), self.pdk, names),
            {
                "interdigitation": True,
                "common_centroid": True,
                "equal_second_moments": False,
            },
        )
        block = _resistors(self.pdk, precise=True, multiplier=4)
        cell = Cell(block.name)
        row(cell, "ABBA")
        row(cell, "BAAB", y=LENGTH + 4000)
        self.assertEqual(
            _verdicts(block, cell, self.pdk, names), dict.fromkeys(names, True)
        )

    def test_dummies(self) -> None:
        """A strip at a row's end has no identical strip beside it; a dummy
        there gives it one, but not one further than the group's own
        strips are apart, nor one of another length."""
        block = _resistors(self.pdk, dummies=2)
        rule = _rules(block, self._cell(block, "DABBAD"), self.pdk)["end_dummies"]
        self.assertTrue(rule.passed)
        self.assertEqual(
            rule.detail,
            "an identical strip beside every strip on each side, within 1 um, the "
            "group's widest gap between its strips",
        )
        bare = _resistors(self.pdk)
        rule = _rules(bare, self._cell(bare, "ABBA"), self.pdk)["end_dummies"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 2)
        self.assertIn(": 2 of R1's 2 strips", rule.detail)
        rule = _rules(block, self._cell(block, "D ABBA D"), self.pdk)["end_dummies"]
        self.assertFalse(rule.passed)
        cell = Cell(block.name)
        row(cell, " ABBA ")
        strip(cell, 0, "vss", "vss", length=LENGTH - 1000)
        strip(cell, 5 * (WIDTH + SPACE), "vss", "vss", length=LENGTH - 1000)
        self.assertFalse(_rules(block, cell, self.pdk)["end_dummies"].passed)

    def test_dummies_of_strips_end_to_end(self) -> None:
        """Strips end to end face none of the group's own on their long
        sides: the reach is then their widest gap to each other, so that
        identical dummies beside them, that near, count."""
        block = _resistors(self.pdk, multiplier=1, dummies=4)
        cell = Cell(block.name)
        for k, (a, b) in enumerate((("p", "n1"), ("p", "n2"))):
            y = k * (LENGTH + 3000)
            strip(cell, 0, a, b, y=y)
            for x in (-WIDTH - SPACE, WIDTH + SPACE):
                strip(cell, x, "vss", "vss", y=y)
        rule = _rules(block, cell, self.pdk)["end_dummies"]
        self.assertTrue(rule.passed, rule.detail)
        self.assertIn("within 3 um", rule.detail)

    def test_metal_over_the_strips(self) -> None:
        """Metal over one member's strip and not the other's breaks the same
        metal; another net's, the no unrelated conductors; a MIM's top plate,
        the no MIM above."""
        block = _resistors(self.pdk, precise=True, multiplier=1)

        def with_metal(*shapes: tuple[str, Rect, str]) -> dict[str, bool]:
            cell = Cell(block.name)
            row(cell, "AB")
            for layer, rect, net in shapes:
                cell.add(layer, rect, net)
            names = ("equal_metal_coverage", "no_unrelated_conductors")
            return _verdicts(block, cell, self.pdk, names)

        self.assertEqual(
            with_metal(),
            {"equal_metal_coverage": True, "no_unrelated_conductors": True},
        )
        # p, both members' terminal, over R1's strip alone.
        self.assertEqual(
            with_metal(("m2", Rect(0, 1000, WIDTH, 2000), "p")),
            {"equal_metal_coverage": False, "no_unrelated_conductors": True},
        )
        # x, across both alike.
        self.assertEqual(
            with_metal(("m2", Rect(-500, 1000, 6000, 2000), "x")),
            {"equal_metal_coverage": True, "no_unrelated_conductors": False},
        )
        # Another net's diffusion under both, which GF180MCU's MP.10 names
        # with metal and poly; the strips' body's own, vss, isn't unrelated.
        for net, passed in (("x", False), ("vss", True)):
            with self.subTest(diffusion=net):
                self.assertEqual(
                    with_metal(("diff", Rect(-500, 1000, 6000, 2000), net)),
                    {"equal_metal_coverage": True, "no_unrelated_conductors": passed},
                )
        block = _resistors(self.pdk, precise=True, multiplier=1, mim=True)
        cell = Cell(block.name)
        row(cell, "AB")
        cell.add(MIM, Rect(-500, 1000, 4500, 6000), "c")
        cell.add("m4", Rect(-1100, 400, 5100, 6600), "d")
        rule = _rules(block, cell, self.pdk)["no_mim_above"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 80)
        self.assertEqual(
            rule.detail,
            "a MIM's top plate (capm) over 80 % of R1's area and 60 % of R2's",
        )

    def test_non_minimum_size(self) -> None:
        """Strips as wide as their class's least fall short of twice it,
        gf180mcuD's MP.9; so do sky130A's poly_high's, whose descriptor
        draws one width, its least, of the five that SKY130 publishes, by
        Ledare's estimate there."""
        block = _resistors(self.pdk, multiplier=1, width=1000)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1", width=1000)
        strip(cell, 2000, "p", "n2", width=1000)
        rule = _rules(block, cell, self.pdk)["non_minimum_size"]
        self.assertFalse(rule.passed)
        self.assertEqual((rule.value, rule.limit), (1, 2))
        self.assertEqual(
            rule.detail,
            "the W of R1 and R2, 1 um, 1.00 times the least, 1 um: below 2 times",
        )
        sky130 = pdk_testing.load("sky130A")
        block = _resistors(sky130, multiplier=1)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1", width=350)
        strip(cell, 1000, "p", "n2", width=350)
        rule = _rules(block, cell, sky130)["non_minimum_size"]
        self.assertFalse(rule.passed)
        self.assertEqual(
            rule.detail,
            "the W of R1 and R2, 0.35 um, 1.00 times the least, 0.35 um: below 2 times",
        )
        self.assertEqual(rule.estimate, "estimated_matched_sizes")

    def test_compactness(self) -> None:
        """Another device's strip, or a transistor's finger, in the group's
        array, or a gap wider than 5 um in it, but not a dummy."""
        block = _resistors(self.pdk, precise=True, dummies=1)
        names = ("compact_placement",)
        self.assertEqual(
            _verdicts(block, self._cell(block, "ABDBA"), self.pdk, names),
            {"compact_placement": True},
        )
        block = _resistors(self.pdk, precise=True, other=True)
        rule = _rules(block, self._cell(block, "ABXBA"), self.pdk)["compact_placement"]
        self.assertFalse(rule.passed)
        self.assertEqual(
            rule.detail,
            "RX's strips in the group's array; its widest gaps 4 um in a row and 0 um "
            "between rows",
        )
        block = _resistors(self.pdk, precise=True)
        rule = _rules(block, self._cell(block, "AB  BA"), self.pdk)["compact_placement"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 7)

    def test_a_resistor_of_diffusion(self) -> None:
        """A resistor class whose heads are of diffusion, not of poly, has
        the diffusion's stress and the wells' proximity that the same
        diffusion lengths and well edges weigh: a group of it that asks for
        them isn't checked, as no rule measures them on a strip; one that
        doesn't is."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        layout = descriptor.layout
        layout.resistors.add(cell="fixture_diffusion", head="diff", body="resistor")
        unit = parts.PdkResistor("fixture_diffusion", "diffusion", WIDTH, LENGTH)
        for helper, checked in ((moderate_match, False), (minimal_match, True)):
            netlist = Netlist()
            netlist.add("R1", unit, a="p", b="n1", body="vss")
            netlist.add("R2", unit, a="p", b="n2", body="vss")
            netlist.add_intents(*helper(("R1", "R2")))
            block = netlist.build(
                "diffused", [inout("p"), inout("n1"), inout("n2"), ground("vss")]
            )
            cell = Cell(block.name)
            for x, b in ((0, "n1"), (WIDTH + SPACE, "n2")):
                cell.add("resistor", Rect(x, 0, x + WIDTH, LENGTH))
                cell.add("diff", Rect(x, -1000, x + WIDTH, 0), b)
                cell.add("diff", Rect(x, LENGTH, x + WIDTH, LENGTH + 1000), "p")
            cell.freeze()
            report = matching_program.report(
                cell,
                block.package,
                dataclasses.replace(self.pdk, descriptor=descriptor),
            )
            (group,) = report.groups
            with self.subTest(checked=checked):
                if checked:
                    self.assertEqual(group.unchecked, "")
                    self.assertTrue(group.rules)
                else:
                    self.assertEqual(
                        group.unchecked,
                        "its members are resistors of diff, whose equal diffusion "
                        "lengths no rule measures on a strip",
                    )

    def test_a_finger_in_the_array(self) -> None:
        """A transistor's finger between the strips is another device in the
        array."""
        netlist = Netlist()
        cls = self.pdk.resistor_class("poly_high")
        for name, b in (("R1", "n1"), ("R2", "n2")):
            netlist.add(name, cls.resistor(l=LENGTH, w=WIDTH), a="p", b=b, body="vss")
        core = self.pdk.device_class("core")
        netlist.add("M1", core.nmos(w=1000, l=500), d="p", g="g", s="vss", b="vss")
        netlist.add_intents(*precise_match(("R1", "R2")))
        block = netlist.build(
            "mixed", [inout("p"), inout("n1"), inout("n2"), inp("g"), ground("vss")]
        )
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1")
        strip(cell, 6000, "p", "n2")
        cell.add("diff", Rect(3000, 2000, 3600, 3000), "p")
        cell.add("diff", Rect(3600, 2000, 4100, 3000))
        cell.add("diff", Rect(4100, 2000, 4700, 3000), "vss")
        cell.add("poly", Rect(3600, 1700, 4100, 3300), "g")
        rule = _rules(block, cell, self.pdk)["compact_placement"]
        self.assertFalse(rule.passed)
        self.assertTrue(rule.detail.startswith("M1's fingers in the group's array"))


def _capacitors(pdk: Pdk, dummies: int = 0, size: int = 10000) -> Block:
    """C1 and C2, from top to b1 and b2, two plates `size` square each, a
    group at precise; with `dummies`, a dummy CD of that many plates, both
    its plates on vss."""
    netlist = Netlist()
    mim = pdk.capacitor_class("mim")
    unit = mim.capacitor(w=size, l=size, multiplier=2)
    netlist.add("C1", unit, a="top", b="b1")
    netlist.add("C2", unit, a="top", b="b2")
    if dummies:
        unit = mim.capacitor(w=size, l=size, multiplier=dummies)
        netlist.add("CD", unit, a="vss", b="vss")
    netlist.add_intents(*precise_match(("C1", "C2")))
    ports = [inout("top"), inout("b1"), inout("b2")]
    return netlist.build("array", [*ports, *([ground("vss")] if dummies else [])])


# Each letter of an array: its plates' nets.
_PLATES = {"A": ("top", "b1"), "B": ("top", "b2"), "D": ("vss", "vss")}
PITCH = 12000


def array(cell: Cell, rows: Sequence[str], size: int = 10000) -> None:
    """Plates drawn with gf180mcuD's layers, a letter of `rows` each, the
    first row at the bottom, `PITCH` apart: a top plate `size` square on
    "capm" over a bottom plate of its own on "m4"."""
    for r, letters in enumerate(rows):
        for c, letter in enumerate(letters):
            top, bottom = _PLATES[letter]
            x, y = c * PITCH, r * PITCH
            cell.add("capm", Rect(x, y, x + size, y + size), top)
            cell.add(
                "m4", Rect(x - 600, y - 600, x + size + 600, y + size + 600), bottom
            )


class CapacitorsTest(unittest.TestCase):
    """Each rule on plates drawn with shapes."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_a_ring_of_dummies(self) -> None:
        """C1 and C2 cross-coupled in a ring of dummies meet precise, and
        the rules that guard against what a plate doesn't have pass with
        why."""
        block = _capacitors(self.pdk, dummies=12)
        cell = Cell(block.name)
        array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
        group = _group(block, cell, self.pdk)
        self.assertEqual(group.meets, "precise")
        self.assertTrue(all(r.passed for r in group.rules))
        self.assertEqual(
            [r.rule for r in group.rules if r.inapplicable],
            [
                "gate_direction",
                "current_direction",
                "equal_diffusion_lengths",
                "equal_well_edges",
                "no_mim_above",
                "same_well",
                "same_contact_positions",
            ],
        )
        rules = {r.rule: r for r in group.rules}
        self.assertEqual(
            rules["same_well"].detail,
            "doesn't apply: a MIM's plates are metal, with no well of their own",
        )
        self.assertEqual(
            rules["current_direction"].detail,
            "doesn't apply: a capacitor's current crosses its dielectric, the same "
            "way in every plate",
        )
        self.assertEqual(rules["unit_devices"].detail, "every plate 10 x 10 um")

    def test_no_mim_above_stays_inapplicable_in_a_parent(self) -> None:
        child = _capacitors(self.pdk, dummies=12)
        inner = Cell(child.name)
        array(inner, ["DDDD", "DABD", "DBAD", "DDDD"])
        inner.freeze()
        netlist = Netlist()
        netlist.add("X1", child, top="top", b1="b1", b2="b2", vss="vss")
        parent = netlist.build(
            "parent", [inout("top"), inout("b1"), inout("b2"), ground("vss")]
        )
        cell = Cell(parent.name)
        cell.place("X1", inner)
        cell.freeze()
        report = matching_program.report(cell, parent.package, self.pdk, tested=[inner])
        (group,) = report.groups
        self.assertEqual(group.name, "X1/C1+C2")
        rule = next(r for r in group.rules if r.rule == "no_mim_above")
        self.assertTrue(rule.inapplicable)
        self.assertTrue(rule.passed)

    def test_listing_a_rule_that_doesnt_apply(self) -> None:
        block = _capacitors(self.pdk, dummies=12)
        cell = Cell(block.name)
        array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
        cell.freeze()
        report = matching_program.report(cell, block.package, self.pdk)
        report = judged_testing.judged(
            report, {"C1+C2": {"current_direction": "why"}}, status=1
        ).report
        self.assertEqual(
            list(report.unknown),
            [
                "C1+C2: current_direction for matching, which doesn't apply to "
                "C1+C2: a capacitor's current crosses its dielectric, the same way "
                "in every plate"
            ],
        )

    def test_same_well_doesnt_apply_to_plates(self) -> None:
        """An n-well under some plates and not others leaves the same well
        passed, as it doesn't apply to a plate, which a block can't list."""
        block = _capacitors(self.pdk, dummies=12)
        cell = Cell(block.name)
        array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
        cell.add("nwell", Rect(-2000, -2000, 17000, 50000), "vdd")
        cell.freeze()
        report = matching_program.report(cell, block.package, self.pdk)
        (group,) = report.groups
        self.assertEqual(group.meets, "precise")
        (rule,) = [r for r in group.rules if r.rule == "same_well"]
        self.assertTrue(rule.passed)
        self.assertEqual(
            rule.inapplicable, "a MIM's plates are metal, with no well of their own"
        )
        guideline_rules = pdk_testing.pdk_list(self.pdk.name).guideline_matching_rules
        judged = judged_testing.judged(
            report,
            {"C1+C2": {"same_well": "why"}},
            guideline_rules=guideline_rules,
            status=1,
        )
        self.assertEqual(
            list(judged.report.unknown),
            [
                "C1+C2: same_well for matching, which doesn't apply to C1+C2: a "
                "MIM's plates are metal, with no well of their own"
            ],
        )
        expected_unknown = [
            "guideline_declines lists C1+C2: same_well for matching, which "
            "doesn't apply to C1+C2: a MIM's plates are metal, with no well "
            "of their own"
        ]
        self.assertEqual(judged.printed_problems(expected_unknown), expected_unknown)

    def test_dummies_on_every_side(self) -> None:
        """A plate's four sides need identical plates beside them: a row of
        dummies on either side of the pair leaves its upper and lower sides
        bare."""
        block = _capacitors(self.pdk, dummies=4)
        cell = Cell(block.name)
        array(cell, ["DABD", "DBAD"])
        rule = _rules(block, cell, self.pdk)["end_dummies"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 4)

    def test_unit_devices(self) -> None:
        """A plate turned by a quarter is another unit, as its width is
        along x."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        netlist.add("C1", mim.capacitor(w=10000, l=12000), a="top", b="b1")
        netlist.add("C2", mim.capacitor(w=10000, l=12000), a="top", b="b2")
        netlist.add_intents(*moderate_match(("C1", "C2")))
        block = netlist.build("pair", [inout("top"), inout("b1"), inout("b2")])
        cell = Cell(block.name)
        cell.add("capm", Rect(0, 0, 10000, 12000), "top")
        cell.add("m4", Rect(-600, -600, 10600, 12600), "b1")
        cell.add("capm", Rect(14000, 0, 26000, 10000), "top")
        cell.add("m4", Rect(13400, -600, 26600, 10600), "b2")
        rule = _rules(block, cell, self.pdk)["unit_devices"]
        self.assertFalse(rule.passed)
        self.assertEqual(
            rule.detail,
            "plates of 2 sizes, W x L: 12 x 10 um (1 of C2); 10 x 12 um (1 of C1)",
        )

    def test_unit_devices_read_plates_where_a_turned_subcell_stands_them(
        self,
    ) -> None:
        """C1 and C2, each 10 um wide and 12 um long, drawn upright by
        subcells of the block's stick diagram and flattened into its cell
        (layout/subcells.py): turned a quarter alike, each plate reads 12
        by 10 where the turn stands it, one size; one subcell turned a
        quarter and the other upright, the plates are two sizes, the turned
        one C1's, as unit devices reads each where its placement puts it."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        netlist.add("C1", mim.capacitor(w=10000, l=12000), a="top", b="b1")
        netlist.add("C2", mim.capacitor(w=10000, l=12000), a="top", b="b2")
        netlist.add_intents(*moderate_match(("C1", "C2")))
        block = netlist.build("pair", [inout("top"), inout("b1"), inout("b2")])

        def drawn(bottom: str) -> Cell:
            sub = Cell(f"pair/{bottom}")
            sub.add("capm", Rect(0, 0, 10000, 12000), "top")
            sub.add("m4", Rect(-600, -600, 10600, 12600), bottom)
            sub.subcell = True
            sub.freeze()
            return sub

        for turns, passed, sizes in (
            ((90, 270), True, "every plate 12 x 10 um"),
            (
                (90, 0),
                False,
                "plates of 2 sizes, W x L: 12 x 10 um (1 of C1); 10 x 12 um (1 of C2)",
            ),
        ):
            with self.subTest(turns=turns):
                cell = Cell(block.name)
                for k, (bottom, turn) in enumerate(zip(("b1", "b2"), turns)):
                    cell.place(f"s{k}", drawn(bottom)).transform = Transform(
                        k * 20000, 0, turn
                    )
                subcells.flatten(cell, block.module)
                rule = _rules(block, cell, self.pdk)["unit_devices"]
                self.assertEqual((rule.passed, rule.detail), (passed, sizes))

    def test_metal_over_and_under_the_plates(self) -> None:
        """Metal above the top plates counts, as over a strip; metal under
        the bottom plates, the PDK's lower metals, doesn't."""
        block = _capacitors(self.pdk, dummies=12)

        def same_metal(*shapes: tuple[str, Rect, str]) -> bool:
            cell = Cell(block.name)
            array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
            for layer, rect, net in shapes:
                cell.add(layer, rect, net)
            return _rules(block, cell, self.pdk)["equal_metal_coverage"].passed

        # Over the lower left A plate alone.
        a = Rect(PITCH, PITCH, PITCH + 10000, PITCH + 5000)
        self.assertFalse(same_metal(("m5", a, "x")))
        self.assertTrue(same_metal(("m1", a, "x")))

    def test_compactness(self) -> None:
        """Another capacitor's plate in the group's array, or its rows
        further apart than 5 um; a dummy plate is no other device there."""
        block = _capacitors(self.pdk, dummies=1)
        cell = Cell(block.name)
        array(cell, ["ADB", "BA"])
        rule = _rules(block, cell, self.pdk)["compact_placement"]
        self.assertTrue(rule.detail.startswith("nothing else in the group's array"))
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        unit = mim.capacitor(w=10000, l=10000, multiplier=2)
        netlist.add("C1", unit, a="top", b="b1")
        netlist.add("C2", unit, a="top", b="b2")
        netlist.add("CX", mim.capacitor(w=10000, l=10000), a="x", b="y")
        netlist.add_intents(*precise_match(("C1", "C2")))
        other = netlist.build(
            "other", [inout(n) for n in ("top", "b1", "b2", "x", "y")]
        )
        cell = Cell(other.name)
        array(cell, ["AB", "BA"])
        # In the gap at the array's centre, its bottom plate clear of the
        # others'.
        cell.add("capm", Rect(10800, 10800, 11200, 11200), "x")
        cell.add("m4", Rect(10700, 10700, 11300, 11300), "y")
        rule = _rules(other, cell, self.pdk)["compact_placement"]
        self.assertFalse(rule.passed)
        self.assertTrue(rule.detail.startswith("CX's plates in the group's array"))
        block = _capacitors(self.pdk)
        cell = Cell(block.name)
        for r, letters in enumerate(("AB", "BA")):
            for c, letter in enumerate(letters):
                top, bottom = _PLATES[letter]
                x, y = c * PITCH, r * (10000 + 6000)
                cell.add("capm", Rect(x, y, x + 10000, y + 10000), top)
                cell.add("m4", Rect(x - 600, y - 600, x + 10600, y + 10600), bottom)
        rule = _rules(block, cell, self.pdk)["compact_placement"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 6)

    def test_members_in_parallel_that_their_cell_records(self) -> None:
        """C7_0 and C7_2, of one plate and of three, in parallel from top
        to b7, and C6, of four plates from top to b6, one precise group,
        each plate recorded with its device (`Cell.passives`): each
        member's plates are its own, as the record names them, and
        compactness finds CX, a capacitor on b7's nets outside the group,
        by its own record, in the group's array, and not where it stands
        beside it. Without the record, the report refuses the cell's
        passives whole, as their nets can't tell C7_0's plates from
        C7_2's."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        for name, bottom, multiplier in (
            ("C6", "b6", 4),
            ("C7_0", "b7", 1),
            ("C7_2", "b7", 3),
            ("CX", "b7", 1),
        ):
            unit = mim.capacitor(w=10000, l=10000, multiplier=multiplier)
            netlist.add(name, unit, a="top", b=bottom)
        netlist.add_intents(*precise_match(("C6", "C7_0", "C7_2")))
        block = netlist.build("split", [inout(n) for n in ("top", "b6", "b7")])
        rows = (("C7_0", "C6", "C7_2", "C6"), ("C6", "C7_2", "C6", "C7_2"))

        def drawn(cx: Rect, recorded: bool) -> Cell:
            """The rows of 10 um plates, `PITCH` apart, the first row at
            the bottom, and CX's plate at `cx`, over a bottom plate of its
            own 0.1 um beyond it."""
            cell = Cell(block.name)
            records = []
            for r, names in enumerate(rows):
                for c, name in enumerate(names):
                    x, y = c * PITCH, r * PITCH
                    plate = Rect(x, y, x + 10000, y + 10000)
                    bottom = "b6" if name == "C6" else "b7"
                    cell.add("capm", plate, "top")
                    cell.add("m4", Rect(x - 600, y - 600, x + 10600, y + 10600), bottom)
                    records.append(PassiveUnitRecord(name, plate))
            cell.add("capm", cx, "top")
            cell.add(
                "m4", Rect(cx.x0 - 100, cx.y0 - 100, cx.x1 + 100, cx.y1 + 100), "b7"
            )
            records.append(PassiveUnitRecord("CX", cx))
            if recorded:
                cell.passives = records
            cell.freeze()
            return cell

        # In the gap at the array's centre, its bottom plate clear of the
        # others'; and 30 um right of the array.
        inside = Rect(10800, 10800, 11200, 11200)
        beside = Rect(4 * PITCH + 30000, 0, 4 * PITCH + 30400, 400)
        for cx, passed, others in ((inside, False, "CX's plates"), (beside, True, "")):
            with self.subTest(cx=cx):
                cell = drawn(cx, True)
                counted: dict[str, int] = {}
                for u in passive_units.units(
                    cell, block.package, self.pdk.descriptor.layout
                ):
                    counted[u.device] = counted.get(u.device, 0) + 1
                self.assertEqual(counted, {"C6": 4, "C7_0": 1, "C7_2": 3, "CX": 1})
                group = _group(block, cell, self.pdk)
                self.assertEqual(group.name, "C6+C7_0+C7_2")
                self.assertEqual(group.unchecked, "")
                rules = {r.rule: r for r in group.rules}
                # Each member's own plates' centres: C7_0's at x = 5 um,
                # C7_2's at 17, 29 and 41 um and C6's at 5, 17, 29 and 41
                # um, 29 and 23 um on average, 24 um apart at most; along y
                # 5, 13 and 11 um, 8 um apart. Moving C7_0's plate to one of
                # C7_2's places would move both centroids.
                centred = rules["common_centroid"]
                self.assertEqual(
                    (centred.passed, centred.value, centred.detail),
                    (
                        False,
                        24.0,
                        "centroids 24 um apart along x: C6 0, C7_0 -18 and C7_2 +6 um "
                        "from the group's centroid",
                    ),
                )
                rule = rules["compact_placement"]
                # Plates 10 um square 12 um apart: 2 um between them in a
                # row and between the rows.
                self.assertEqual(
                    (rule.passed, rule.value, rule.limit, rule.detail),
                    (
                        passed,
                        2.0,
                        5.0,
                        f"{others or 'nothing else'} in the group's array; its "
                        "widest gaps 2 um in a row and 2 um between rows",
                    ),
                )
        report = matching_program.report(drawn(inside, False), block.package, self.pdk)
        self.assertIn(
            "(from top to b7) is C7_0 or C7_2 or CX, which are on the same nets: "
            "the units of parallel capacitors can't be told apart",
            report.error,
        )

    def test_no_unrelated_conductors(self) -> None:
        """Another net's metal above a plate, but not the top plate's own
        net's over every plate alike; and, as GF180MCU's MP.10 asks of what
        lies under a matched device too, another net's metal or poly under
        the bottom plates, but not a member's own bottom plate's net's."""
        block = _capacitors(self.pdk, dummies=12)

        def unrelated(*shapes: tuple[str, Rect, str]) -> reports_pb2.MatchingRule:
            cell = Cell(block.name)
            array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
            for layer, rect, net in shapes:
                cell.add(layer, rect, net)
            return _rules(block, cell, self.pdk)["no_unrelated_conductors"]

        across = Rect(PITCH, PITCH + 2000, 3 * PITCH, PITCH + 3000)
        self.assertTrue(unrelated(("m5", across, "top")).passed)
        self.assertFalse(unrelated(("m5", across, "x")).passed)
        # Under the lower left A plate, one of C1's two, alone: a tenth of
        # it, a twentieth of C1's area.
        under = Rect(PITCH, PITCH, PITCH + 10000, PITCH + 1000)
        below = unrelated(("m1", under, "x"))
        self.assertFalse(below.passed)
        self.assertEqual(below.value, 5)
        self.assertEqual(below.detail, "5 % of C1's area over m1 of x")
        self.assertFalse(unrelated(("poly", under, "x")).passed)
        self.assertTrue(unrelated(("m1", under, "b1")).passed)

    def test_non_minimum_size(self) -> None:
        """Plates at gf180mcuD's least, 5 um, fall short of twice it."""
        block = _capacitors(self.pdk, size=5000)
        cell = Cell(block.name)
        array(cell, ["AB", "BA"], size=5000)
        rule = _rules(block, cell, self.pdk)["non_minimum_size"]
        self.assertFalse(rule.passed)
        self.assertEqual((rule.value, rule.limit), (1, 2))


def _joined(pdk: Pdk, kind: str, reversed_: bool) -> tuple[Block, Cell]:
    """Two matched passives of `kind`, "resistor" or "capacitor", 1 and 2,
    whose a is on mid, a net without a pin, and a third, 3, on mid by its b
    or, `reversed_`, by its a, as the PDK's device library draws each
    (`passives`), 1 far from 2 and 3,
    which stand side by side: each terminal on mid joined up to an m-layer
    bar over them, as long from 1 as it is short from 2, so that 1's wiring
    to 3, mid's node, is unlike 2's."""
    netlist = Netlist()
    prefix = "R" if kind == "resistor" else "C"
    third = {"a": "mid", "b": "out"} if reversed_ else {"a": "out", "b": "mid"}
    if kind == "resistor":
        unit: parts.Part = pdk.resistor_class("poly_high").resistor(l=units.um(5))
        body = {"body": "vss"}
    else:
        unit = pdk.capacitor_class("mim").capacitor(w=units.um(10), l=units.um(10))
        body = {}
    netlist.add(f"{prefix}1", unit, a="mid", b="p1", **body)
    netlist.add(f"{prefix}2", unit, a="mid", b="p2", **body)
    netlist.add(f"{prefix}3", unit, **third, **body)
    netlist.add_intents(*moderate_match((f"{prefix}1", f"{prefix}2")))
    ports = [inout(n) for n in ("p1", "p2", "out")]
    block = netlist.build("joined", ports + ([ground("vss")] if body else []))
    tech = Tech(pdk)
    # The matched devices, whose heads' cuts the resistors enclose as the
    # PDK asks for a matched device's.
    matched = rows_inputs.matched(block.module, ())
    devices = {d.name: d for d in block.module.netlist.devices}
    cell = Cell(block.name)
    x = 0
    ends: list[Rect] = []
    bodies: list[Shape] = []
    for k in (1, 2, 3):
        name = f"{prefix}{k}"
        flipped = (name,) if kind == "resistor" and k == 3 and not reversed_ else ()
        drawing = (
            passives.matched_heads(
                tech,
                passives.resistors(
                    tech,
                    [(name, devices[name].pdk_resistor)],
                    flipped,
                    matched,
                    tap="down",
                ),
            )
            if kind == "resistor"
            else passives.capacitor(tech, name, devices[name].pdk_capacitor)
        )
        drawn = Rect.bounding(s.rect for s in drawing.shapes)
        moved = Transform(x - drawn.x0, 0)
        for shape in drawing.shapes:
            placed = shape.transformed(moved)
            cell.add(placed.layer, placed.rect, placed.net)
        side = "a" if k < 3 or reversed_ else "b"
        (terminal,) = {
            t.shape.transformed(moved)
            for t in drawing.terminals
            if (t.device, t.name) == (name, side)
        }
        ends.append(terminal.rect)
        bodies += [
            t.shape.transformed(moved)
            for t in drawing.terminals
            if (t.device, t.name) == (name, "body")
        ]
        layer = terminal.layer
        x = moved.rect(drawn).x1 + (80_000 if k == 1 else 2_000)
    width = tech.width(layer)
    top = max(r.y1 for r in ends) + 20_000
    for r in ends:
        cell.add(layer, Rect(r.cx - width // 2, r.cy, r.cx + width // 2, top), "mid")
    cell.add(
        layer,
        Rect(ends[0].cx - width // 2, top - width, ends[2].cx + width // 2, top),
        "mid",
    )
    # The resistors' body rails, each its own tap's, joined at their height,
    # so that vss is one net.
    if bodies:
        rail = bodies[0]
        span = Rect.bounding(b.rect for b in bodies)
        cell.add(rail.layer, Rect(span.x0, rail.rect.y0, span.x1, rail.rect.y1), "vss")
    cell.freeze()
    return block, cell


class JoinedTest(unittest.TestCase):
    """The same wiring of passives on a net without a pin, whose node is
    another passive's terminal there."""

    def test_another_passives_b_is_its_node(self) -> None:
        """Another resistor's or capacitor's b on the members' net is a
        live end, where its node is, as its a is: reversed, the third
        passive gives the same verdict, the members' wiring unlike, where a
        b left out as a MOSFET's bulk is would leave nothing but the
        members on the net."""
        pdk = pdk_testing.load("gf180mcuD")
        for kind in ("resistor", "capacitor"):
            for reversed_ in (False, True):
                with self.subTest(kind=kind, reversed=reversed_):
                    block, cell = _joined(pdk, kind, reversed_)
                    rule = _rules(block, cell, pdk)[SAME_WIRING]
                    self.assertFalse(rule.passed, rule.detail)
                    self.assertIn("on mid to its other terminals", rule.detail)
                    self.assertGreater(rule.value, 10)


def _fed_gates(pdk: Pdk, run: int) -> tuple[Block, Cell]:
    """MA and MB, a moderate pair, NMOS fingers 1 um wide and 0.5 um long,
    their gates on g, a net without a pin, which R1's b, a strip whose
    heads are 10 um long, is the node of: each gate's pad contacted, its m1
    up to R1's lower head's contact, MA's 1 um wide and MB's `run`."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for name, d in (("MA", "a"), ("MB", "b")):
        netlist.add(name, core.nmos(w=1000, l=500), d=d, g="g", s="s", b="vss")
    resistor = pdk.resistor_class("poly_high").resistor(l=LENGTH, w=WIDTH)
    netlist.add("R1", resistor, a="out", b="g", body="vss")
    netlist.add_intents(*moderate_match(("MA", "MB")))
    ports = [inout(n) for n in ("a", "b", "s", "out")]
    block = netlist.build("fed", [*ports, ground("vss")])
    cell = Cell(block.name)
    top = 30_000
    strip(cell, 1500, "out", "g", y=top, head=10_000)
    contact = 1700
    for x, d, width in ((0, "a", 1000), (3000, "b", run)):
        cell.add("diff", Rect(x, 0, x + 600, 1000), "s")
        cell.add("diff", Rect(x + 600, 0, x + 1100, 1000))
        cell.add("diff", Rect(x + 1100, 0, x + 1700, 1000), d)
        cell.add("poly", Rect(x + 600, -300, x + 1100, 2000), "g")
        centre = x + 850
        cell.add("contact", Rect(centre - 110, 1540, centre - 110 + 220, 1760), "g")
        cell.add("m1", Rect(centre - 250, 1400, centre + 250, 1900), "g")
        low, high = sorted((centre, contact))
        y = top - 10_000 + 500
        cell.add("m1", Rect(centre - width // 2, 1900, centre + width // 2, y), "g")
        cell.add("m1", Rect(low - width // 2, y - width, high + width // 2, y), "g")
    cell.add("m1", Rect(1500, top + LENGTH + 200, 3500, top + LENGTH + 800), "out")
    cell.pin("out", "m1", Rect(1500, top + LENGTH + 200, 3500, top + LENGTH + 800))
    return block, cell


def _routed_in_poly(pdk: Pdk, width: int) -> tuple[Block, Cell]:
    """R1 and R2, a moderate group from p to n1 and n2, single strips, no
    contact in their upper heads, on p: each head's poly runs on up 10 um,
    R1's `width` nm wide and R2's 2 um, to a contact under an m1 bar to
    p's pin, midway between them."""
    block = _resistors(pdk, multiplier=1)
    cell = Cell(block.name)
    top = LENGTH + 1000
    end = top + 10_000
    for x, run, net in ((0, width, "n1"), (3000, WIDTH, "n2")):
        strip(cell, x, "p", net, cuts=(1, 0))
        centre = x + WIDTH // 2
        cell.add("poly", Rect(centre - run // 2, top, centre + run // 2, end), "p")
        cell.add("contact", Rect(centre - 100, end - 600, centre + 100, end - 400), "p")
        cell.add("m1", Rect(centre - 200, end - 800, centre + 200, end + 1000), "p")
    bar = Rect(0, end + 1000, 3000 + WIDTH, end + 1600)
    cell.add("m1", bar, "p")
    cell.pin("p", "m1", Rect(2300, bar.y0, 2700, bar.y1))
    return block, cell


class HeadsTest(unittest.TestCase):
    """A resistor's head is no wiring where its model holds it, whichever
    group the same wiring compares; the poly beyond it is."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_a_resistor_on_a_transistor_groups_net(self) -> None:
        """A resistor whose b is the node of a pair's gates, on a net without
        a pin, has its head held by its model: the gates' wiring ends at it,
        whole, not at its edge with the body, so its 10 um of poly, common to
        both, doesn't make MB's narrower run look alike. Their runs alike,
        they pass."""
        block, cell = _fed_gates(self.pdk, 230)
        unlike = _rules(block, cell, self.pdk)[SAME_WIRING]
        self.assertFalse(unlike.passed, unlike.detail)
        self.assertGreater(unlike.value, 15)
        self.assertIn("on g to its other terminals", unlike.detail)
        block, cell = _fed_gates(self.pdk, 1000)
        alike = _rules(block, cell, self.pdk)[SAME_WIRING]
        self.assertTrue(alike.passed, alike.detail)
        self.assertLess(alike.value, 1)

    def test_poly_beyond_a_resistors_head(self) -> None:
        """A resistor group whose shared net runs on in poly past its heads:
        the heads are held by their models, but the run is wiring, R1's a
        quarter of R2's width, which falls short; alike, they pass."""
        block, cell = _routed_in_poly(self.pdk, 500)
        unlike = _rules(block, cell, self.pdk)[SAME_WIRING]
        self.assertFalse(unlike.passed, unlike.detail)
        self.assertGreater(unlike.value, 50)
        block, cell = _routed_in_poly(self.pdk, WIDTH)
        alike = _rules(block, cell, self.pdk)[SAME_WIRING]
        self.assertTrue(alike.passed, alike.detail)
        self.assertLess(alike.value, 1e-6)


class PlacedTest(unittest.TestCase):
    """A placed block's group of resistors, measured in its parent."""

    def test_wire_over_a_placed_block(self) -> None:
        """A parent's wire over one member's strip falls short of the same
        metal in the parent, its own; what the block falls short of by
        itself, as its own test checks it, is the block's."""
        pdk = pdk_testing.load("gf180mcuD")
        child = _resistors(pdk, multiplier=1)
        inner = Cell(child.name)
        row(inner, "AB")
        inner.freeze()
        netlist = Netlist()
        netlist.add("X1", child, p="p", n1="n1", n2="n2", vss="vss")
        parent = netlist.build(
            "parent", [inout("p"), inout("n1"), inout("n2"), ground("vss")]
        )
        cell = Cell(parent.name)
        cell.place("X1", inner)
        cell.add("m4", Rect(0, 1000, WIDTH, 2000), "q")
        cell.freeze()
        filled = matching_program.answers(pdk)
        report = matching_program.report(
            cell,
            parent.package,
            pdk,
            tested=[inner],
            filled=check_estimates.Filled(filled.answers, ()),
        )
        (group,) = report.groups
        self.assertEqual(group.name, "X1/R1+R2")
        rules = {r.rule: r for r in group.rules}
        self.assertFalse(rules["equal_metal_coverage"].passed)
        self.assertFalse(rules["equal_metal_coverage"].inner)
        for rule in ("end_dummies", "interdigitation"):
            self.assertFalse(rules[rule].passed)
            self.assertTrue(rules[rule].inner)


if __name__ == "__main__":
    unittest.main()
