"""Tests the matching check's rules on groups of resistors and of MIM
capacitors (matching_passives.py, and matching.py's rules that read
places alone): for each rule, strips or plates drawn with shapes that
meet it and that fall short of it; the rules that don't apply to a kind;
and a placed block's group under its parent's wire."""

from __future__ import annotations

import unittest
from collections.abc import Collection, Mapping, Sequence

from ic.ledare.layout import (
    matching,
    matching_measures,
    matching_reading,
    verification_pb2,
)
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import parts
from ic.ledare.schematic.intents import minimal_match, moderate_match, precise_match
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
)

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
) -> None:
    """A strip drawn with shapes, upright at (x, y): its body on
    "resistor", a head 1 um long on "poly" at each end, terminal a at the
    top, or the bottom where `flipped`, with `cuts` contacts in the lower
    head and the upper."""
    below, above = (a, b) if flipped else (b, a)
    cell.add("resistor", Rect(x, y, x + width, y + length))
    for net, y0, count in ((below, y - 1000, cuts[0]), (above, y + length, cuts[1])):
        cell.add("poly", Rect(x, y0, x + width, y0 + 1000), net)
        for k in range(count):
            left = x + 100 + 300 * k
            cell.add("contact", Rect(left, y0 + 400, left + 200, y0 + 600), net)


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


def _group(
    block: Block,
    cell: Cell,
    pdk: Pdk,
    known: Mapping[str, Mapping[str, str]] | None = None,
) -> verification_pb2.MatchingGroup:
    """`block`'s one group in `cell`, as the check's action measures it,
    the non-minimum size by the PDK's figure or Ledare's estimate of it,
    marked with what the block lists, `known`."""
    cell.freeze()
    sizes, estimated = matching.checked_sizes(pdk)
    report = matching.report(
        cell, block.package, pdk.name, sizes=sizes, estimated=estimated
    )
    matching_reading.mark_known(report, known or {})
    assert not report.error, report.error
    (group,) = report.groups
    return group


def _rules(
    block: Block, cell: Cell, pdk: Pdk
) -> dict[str, verification_pb2.MatchingRule]:
    return {rule.rule: rule for rule in _group(block, cell, pdk).rules}


def _verdicts(
    block: Block, cell: Cell, pdk: Pdk, names: Sequence[str]
) -> dict[str, bool]:
    rules = _rules(block, cell, pdk)
    return {name: rules[name].passed for name in names}


class ResistorsTest(unittest.TestCase):
    """Each rule on strips drawn with shapes."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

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
                "unit devices",
                "gate direction",
                "distance",
                "current direction",
                "interdigitation",
                "dummies",
                "same diffusion lengths",
                "same metal",
                "no MIM above",
                "non-minimum size",
                "same well",
            ],
        )
        inapplicable = {r.rule: r.inapplicable for r in group.rules if r.inapplicable}
        self.assertEqual(list(inapplicable), ["same diffusion lengths"])
        self.assertTrue(all(r.passed for r in group.rules))
        rules = {r.rule: r for r in group.rules}
        self.assertEqual(
            rules["unit devices"].detail, "every strip 2 x 5 um, each head of 1 cut"
        )
        self.assertEqual(rules["same well"].detail, "every strip in no n-well")
        self.assertEqual(
            rules["current direction"].detail,
            "terminal a below: 0 of R1's 2 strips and 0 of R2's 2, 0 % apart",
        )

    def test_unit_devices(self) -> None:
        """A strip drawn narrower, or a head with another number of cuts, is
        another unit."""
        block = _resistors(self.pdk, multiplier=1)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1")
        strip(cell, 3000, "p", "n2", width=1800)
        rule = _rules(block, cell, self.pdk)["unit devices"]
        self.assertFalse(rule.passed)
        self.assertAlmostEqual(rule.value, 0.2)
        self.assertIn("strips of 2 sizes", rule.detail)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1")
        strip(cell, 3000, "p", "n2", cuts=(1, 2))
        rule = _rules(block, cell, self.pdk)["unit devices"]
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

        def rules(*wells: Rect) -> dict[str, verification_pb2.MatchingRule]:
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
                self.assertTrue(found["same well"].passed)
                self.assertEqual(found["same well"].detail, "every strip in one n-well")
        # Two wells 0.1 um apart, between R2's strips.
        found = rules(Rect(-1000, -2000, 8500, 7000), Rect(8600, -2000, 18000, 7000))
        self.assertFalse(found["same well"].passed)
        self.assertEqual(found["same well"].value, 2)
        self.assertEqual(
            found["same well"].detail,
            "strips in 2 n-wells: 2 in one (1 of R1 and 1 of R2), 2 in another (1 "
            "of R1 and 1 of R2)",
        )
        # A well's edge across R1's left strip.
        found = rules(Rect(4000, -2000, 18000, 7000))
        self.assertFalse(found["same well"].passed)
        self.assertEqual(found["same well"].value, 1)
        self.assertEqual(
            found["same well"].detail,
            "strips in an n-well: 1 of R1 and 2 of R2; across an n-well's edge: 1 "
            "of R1",
        )
        self.assertTrue(found["unit devices"].passed)
        # A well under the right half of the row, its edge between strips.
        found = rules(Rect(8500, -2000, 18000, 7000))
        self.assertFalse(found["same well"].passed)
        self.assertEqual(found["same well"].value, 2)
        self.assertEqual(
            found["same well"].detail,
            "strips in an n-well: 1 of R1 and 1 of R2; in no n-well: 1 of R1 and 1 "
            "of R2",
        )
        self.assertTrue(found["unit devices"].passed)

    def test_same_well_is_listed_apart_from_unit_devices(self) -> None:
        """A block lists the same well as a rule of its own: listed so, the
        test passes; listed as unit devices, which the group meets, it fails
        on both, the same well unlisted and unit devices listed for
        nothing."""
        block = _resistors(self.pdk, dummies=2)
        cell = self._cell(block, "DABBAD")
        cell.add("nwell", Rect(8500, -2000, 18000, 7000), "vdd")
        cell.freeze()
        sizes, estimated = matching.checked_sizes(self.pdk)

        def problems(rule: str) -> list[str]:
            report = matching.report(
                cell, block.package, self.pdk.name, sizes=sizes, estimated=estimated
            )
            matching_reading.mark_known(report, {"R2/R1": {rule: "why"}})
            return matching_reading.problems(report)

        self.assertEqual(problems("same well"), [])
        self.assertEqual(
            problems("unit devices"),
            [
                "known_violations lists R1/R2: unit devices for matching, which "
                "R1/R2 meets: remove it from the list",
                "R1/R2: same well falls short, which known_violations doesn't list "
                "for matching on gf180mcuD",
            ],
        )

    def test_gate_direction(self) -> None:
        """A strip whose current runs along x, beside one along y."""
        block = _resistors(self.pdk, multiplier=1)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1")
        cell.add("resistor", Rect(4000, 0, 4000 + LENGTH, WIDTH))
        cell.add("poly", Rect(3000, 0, 4000, WIDTH), "n2")
        cell.add("poly", Rect(4000 + LENGTH, 0, 5000 + LENGTH, WIDTH), "p")
        rule = _rules(block, cell, self.pdk)["gate direction"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 1)
        self.assertEqual(rule.detail, "currents along y: 1 of R1; along x: 1 of R2")

    def test_distance(self) -> None:
        block = _resistors(self.pdk, multiplier=1)
        for gap, passed in ((1000, True), (25000, False)):
            cell = Cell(block.name)
            strip(cell, 0, "p", "n1")
            strip(cell, WIDTH + gap, "p", "n2")
            rule = _rules(block, cell, self.pdk)["distance"]
            self.assertEqual(rule.passed, passed)
            self.assertEqual(rule.value, gap / 1000)
        self.assertEqual(rule.detail, "their nearest strips 25 um apart")

    def test_current_direction(self) -> None:
        """R2 turned over carries its current the other way; a dummy, its
        ends on one net, carries none."""
        block = _resistors(self.pdk, dummies=2)
        rules = _rules(block, self._cell(block, "DABBAD", flipped=("R2",)), self.pdk)
        rule = rules["current direction"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 100)
        self.assertEqual(
            rule.detail,
            "terminal a below: 0 of R1's 2 strips and 2 of R2's 2, 100 % apart",
        )
        rules = _rules(block, self._cell(block, "DABBAD", flipped=("RD",)), self.pdk)
        self.assertTrue(rules["current direction"].passed)

    def test_interdigitation_common_centroid_and_dispersion(self) -> None:
        """ABBA interdigitates on a common centroid, but spreads A further
        than B; ABBA over BAAB spreads them alike; AABB spreads them alike,
        side by side."""
        block = _resistors(self.pdk, precise=True)
        names = ("interdigitation", "common centroid", "dispersion")
        self.assertEqual(
            _verdicts(block, self._cell(block, "AABB"), self.pdk, names),
            {"interdigitation": False, "common centroid": False, "dispersion": True},
        )
        self.assertEqual(
            _verdicts(block, self._cell(block, "ABBA"), self.pdk, names),
            {"interdigitation": True, "common centroid": True, "dispersion": False},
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
        rule = _rules(block, self._cell(block, "DABBAD"), self.pdk)["dummies"]
        self.assertTrue(rule.passed)
        self.assertEqual(
            rule.detail,
            "an identical strip beside every strip on each side, within 1 um, the "
            "group's widest gap between its strips",
        )
        bare = _resistors(self.pdk)
        rule = _rules(bare, self._cell(bare, "ABBA"), self.pdk)["dummies"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 2)
        self.assertIn(": 2 of R1's 2 strips", rule.detail)
        rule = _rules(block, self._cell(block, "D ABBA D"), self.pdk)["dummies"]
        self.assertFalse(rule.passed)
        cell = Cell(block.name)
        row(cell, " ABBA ")
        strip(cell, 0, "vss", "vss", length=LENGTH - 1000)
        strip(cell, 5 * (WIDTH + SPACE), "vss", "vss", length=LENGTH - 1000)
        self.assertFalse(_rules(block, cell, self.pdk)["dummies"].passed)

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
        rule = _rules(block, cell, self.pdk)["dummies"]
        self.assertTrue(rule.passed, rule.detail)
        self.assertIn("within 3 um", rule.detail)

    def test_metal_over_the_strips(self) -> None:
        """Metal over one member's strip and not the other's breaks the same
        metal; another net's, the no unrelated metal; a MIM's top plate,
        the no MIM above."""
        block = _resistors(self.pdk, precise=True, multiplier=1)

        def with_metal(*shapes: tuple[str, Rect, str]) -> dict[str, bool]:
            cell = Cell(block.name)
            row(cell, "AB")
            for layer, rect, net in shapes:
                cell.add(layer, rect, net)
            names = ("same metal", "no unrelated metal")
            return _verdicts(block, cell, self.pdk, names)

        self.assertEqual(
            with_metal(),
            {"same metal": True, "no unrelated metal": True},
        )
        # p, both members' terminal, over R1's strip alone.
        self.assertEqual(
            with_metal(("m2", Rect(0, 1000, WIDTH, 2000), "p")),
            {"same metal": False, "no unrelated metal": True},
        )
        # x, across both alike.
        self.assertEqual(
            with_metal(("m2", Rect(-500, 1000, 6000, 2000), "x")),
            {"same metal": True, "no unrelated metal": False},
        )
        block = _resistors(self.pdk, precise=True, multiplier=1, mim=True)
        cell = Cell(block.name)
        row(cell, "AB")
        cell.add(matching_measures.MIM, Rect(-500, 1000, 4500, 6000), "c")
        cell.add("m4", Rect(-1100, 400, 5100, 6600), "d")
        rule = _rules(block, cell, self.pdk)["no MIM above"]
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
        rule = _rules(block, cell, self.pdk)["non-minimum size"]
        self.assertFalse(rule.passed)
        self.assertEqual((rule.value, rule.limit), (1, 2))
        self.assertEqual(
            rule.detail,
            "the W of R1 and R2, 1 um, 1.00 times the least, 1 um: below 2 times",
        )
        sky130 = pdk_lib.load("sky130A")
        block = _resistors(sky130, multiplier=1)
        cell = Cell(block.name)
        strip(cell, 0, "p", "n1", width=350)
        strip(cell, 1000, "p", "n2", width=350)
        rule = _rules(block, cell, sky130)["non-minimum size"]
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
        names = ("compactness",)
        self.assertEqual(
            _verdicts(block, self._cell(block, "ABDBA"), self.pdk, names),
            {"compactness": True},
        )
        block = _resistors(self.pdk, precise=True, other=True)
        rule = _rules(block, self._cell(block, "ABXBA"), self.pdk)["compactness"]
        self.assertFalse(rule.passed)
        self.assertEqual(
            rule.detail,
            "RX's strips in the group's array; its widest gaps 4 um in a row and 0 um "
            "between rows",
        )
        block = _resistors(self.pdk, precise=True)
        rule = _rules(block, self._cell(block, "AB  BA"), self.pdk)["compactness"]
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
            report = matching.report(cell, block.package, self.pdk.name, layout=layout)
            (group,) = report.groups
            with self.subTest(checked=checked):
                if checked:
                    self.assertEqual(group.unchecked, "")
                    self.assertTrue(group.rules)
                else:
                    self.assertEqual(
                        group.unchecked,
                        "its members are resistors of diff, whose same diffusion "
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
        rule = _rules(block, cell, self.pdk)["compactness"]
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
        self.pdk = pdk_lib.load("gf180mcuD")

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
                "gate direction",
                "current direction",
                "same diffusion lengths",
                "same well edges",
                "no MIM above",
                "same well",
            ],
        )
        rules = {r.rule: r for r in group.rules}
        self.assertEqual(
            rules["same well"].detail,
            "doesn't apply: a MIM's plates are metal, with no well of their own",
        )
        self.assertEqual(
            rules["current direction"].detail,
            "doesn't apply: a capacitor's current crosses its dielectric, the same "
            "way in every plate",
        )
        self.assertEqual(rules["unit devices"].detail, "every plate 10 x 10 um")

    def test_listing_a_rule_that_doesnt_apply(self) -> None:
        block = _capacitors(self.pdk, dummies=12)
        cell = Cell(block.name)
        array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
        cell.freeze()
        report = matching.report(cell, block.package, self.pdk.name)
        matching_reading.mark_known(report, {"C1/C2": {"current direction": "why"}})
        self.assertEqual(
            list(report.unknown),
            [
                "C1/C2: current direction for matching, which doesn't apply to "
                "C1/C2: a capacitor's current crosses its dielectric, the same way "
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
        report = matching.report(cell, block.package, self.pdk.name)
        (group,) = report.groups
        self.assertEqual(group.meets, "precise")
        (rule,) = [r for r in group.rules if r.rule == "same well"]
        self.assertTrue(rule.passed)
        self.assertEqual(
            rule.inapplicable, "a MIM's plates are metal, with no well of their own"
        )
        matching_reading.mark_known(report, {"C1/C2": {"same well": "why"}})
        self.assertEqual(
            list(report.unknown),
            [
                "C1/C2: same well for matching, which doesn't apply to C1/C2: a "
                "MIM's plates are metal, with no well of their own"
            ],
        )

    def test_dummies_on_every_side(self) -> None:
        """A plate's four sides need identical plates beside them: a row of
        dummies on either side of the pair leaves its upper and lower sides
        bare."""
        block = _capacitors(self.pdk, dummies=4)
        cell = Cell(block.name)
        array(cell, ["DABD", "DBAD"])
        rule = _rules(block, cell, self.pdk)["dummies"]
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
        rule = _rules(block, cell, self.pdk)["unit devices"]
        self.assertFalse(rule.passed)
        self.assertEqual(
            rule.detail,
            "plates of 2 sizes, W x L: 12 x 10 um (1 of C2); 10 x 12 um (1 of C1)",
        )

    def test_metal_over_and_under_the_plates(self) -> None:
        """Metal above the top plates counts, as over a strip; metal under
        the bottom plates, the PDK's lower metals, doesn't."""
        block = _capacitors(self.pdk, dummies=12)

        def same_metal(*shapes: tuple[str, Rect, str]) -> bool:
            cell = Cell(block.name)
            array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
            for layer, rect, net in shapes:
                cell.add(layer, rect, net)
            return _rules(block, cell, self.pdk)["same metal"].passed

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
        rule = _rules(block, cell, self.pdk)["compactness"]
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
        rule = _rules(other, cell, self.pdk)["compactness"]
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
        rule = _rules(block, cell, self.pdk)["compactness"]
        self.assertFalse(rule.passed)
        self.assertEqual(rule.value, 6)

    def test_no_unrelated_metal(self) -> None:
        """Another net's metal above a plate, but not the top plate's own
        net's over every plate alike."""
        block = _capacitors(self.pdk, dummies=12)

        def unrelated(*shapes: tuple[str, Rect, str]) -> bool:
            cell = Cell(block.name)
            array(cell, ["DDDD", "DABD", "DBAD", "DDDD"])
            for layer, rect, net in shapes:
                cell.add(layer, rect, net)
            return _rules(block, cell, self.pdk)["no unrelated metal"].passed

        across = Rect(PITCH, PITCH + 2000, 3 * PITCH, PITCH + 3000)
        self.assertTrue(unrelated(("m5", across, "top")))
        self.assertFalse(unrelated(("m5", across, "x")))

    def test_non_minimum_size(self) -> None:
        """Plates at gf180mcuD's least, 5 um, fall short of twice it."""
        block = _capacitors(self.pdk, size=5000)
        cell = Cell(block.name)
        array(cell, ["AB", "BA"], size=5000)
        rule = _rules(block, cell, self.pdk)["non-minimum size"]
        self.assertFalse(rule.passed)
        self.assertEqual((rule.value, rule.limit), (1, 2))


class PlacedTest(unittest.TestCase):
    """A placed block's group of resistors, measured in its parent."""

    def test_wire_over_a_placed_block(self) -> None:
        """A parent's wire over one member's strip falls short of the same
        metal in the parent, its own; what the block falls short of by
        itself, as its own test checks it, is the block's."""
        pdk = pdk_lib.load("gf180mcuD")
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
        sizes, _ = matching.checked_sizes(pdk)
        report = matching.report(
            cell, parent.package, pdk.name, tested=[inner], sizes=sizes
        )
        (group,) = report.groups
        self.assertEqual(group.name, "X1:R1/R2")
        rules = {r.rule: r for r in group.rules}
        self.assertFalse(rules["same metal"].passed)
        self.assertFalse(rules["same metal"].inner)
        for rule in ("dummies", "interdigitation"):
            self.assertFalse(rules[rule].passed)
            self.assertTrue(rules[rule].inner)


if __name__ == "__main__":
    unittest.main()
