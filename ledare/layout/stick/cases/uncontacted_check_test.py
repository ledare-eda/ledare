# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The regions drawn without a contact on a PDK (fixture_goldens.py's
`UNCONTACTED`, uncontacted.py; steps 2 and 4 of
proposals/done/uncontacted_stacks.md): a series pair, a chain of three on three
gate nets and a mirrored pair of stacks, at the least length and at twice
it, of the narrowest fingers that hold a contact, each region
drawn without a contact by the rows' rule, as nothing but its two
transistors joins its net, and drawn contacted where the case's diagram
writes `.` on it (`WithoutContacts.contacted`). Each region is drawn without
a contact, straps or metal, its heads placed beside it, and the cell records
it with the row's plan; each case passes its PDK's DRC and LVS, and the
sign-off checks read it without an error, the source's distance to its taps
drawing its row again from the record, by gf180mcuD's 14.3.4 item 3 on both
PDKs as the checks' fixtures hold it, and the contact coverage leaving the
recorded regions out where its figure is Ledare's estimate, gf180mcuD's,
whatever rectangles the cell tiles them with. The source's distance to its
taps is the drawing again's test here, not the fixtures' to pass: each held
source is a finding, as these diagrams run their rows' wires to pins on
tracks between the rows and their tap rows, and the test holds each
finding's distance and its least, the least that of the same case drawn with
every region contacted. A
cell whose record of them is taken out fails both: its row drawn again isn't
the cell's, and on gf180mcuD the region is a finding past the estimate.

Each case marked `.` draws the same GDS, byte for byte, and the same shapes as
the case unmarked on a descriptor without the length of a region without a
contact, which draws every region contacted, as the rows drew before their
rule; its cell records the marks. The series pair matched, which x would
leave contacted unalike, MNA's source and MNB's drain with a contact and
MNA's drain and MNB's source on x without, keeps x's contact (rule 8): it
draws as marked, byte for byte, and passes the matching test's same contact
positions, as two stacks side by side matched member by member do, contacted
alike, each drain or each source without a contact. The series pair inside
a guard ring of vss and an outer ring of x, which a wire joins to x's
contacts, keeps x's contact, as the outer ring's tap row is a third thing on
x (rule 2): it draws as marked, byte for byte, and passes DRC and LVS.

No extraction here: each case's node, which has no metal, is labelled on its
diffusion, and uncontacted_names_test.py extracts each with a clean names
check (step 3).

Usage: uncontacted_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, dummies, gds, reference_netlist
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.stick.cases import fixture_goldens, uncontacted, untaken
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import check_estimates, estimates_pb2, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff import report_pb2
from ledare.signoff.matching import matching_program, matching_report_pb2
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.signoff.program import measuring

PDK = MAGIC = NETGEN = ""

# Each case's regions without a contact, by its family: its nets.
_NETS = {
    "series": ("x",),
    "chain": ("x", "z"),
    "mirrored": ("xl", "xr"),
}


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def _family(case: fixture_goldens.WithoutContacts) -> str:
    return case.case.name.removesuffix("_longer")


def _passes_drc_and_lvs(
    test: unittest.TestCase,
    case: fixture_goldens.Fixture,
    drawn: diagram_drawer.DrawnLayout,
) -> None:
    """`drawn`, of `case` on the test's PDK, passes its PDK's DRC and LVS."""
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    pdk = case.pdk(PDK)
    block = case.block(PDK)
    cell = drawn.cell
    directory = root / f"uncontacted_{case.name}"
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    gds.write(cell, Tech(pdk), drawing)
    drc = drc_check.drc_report(pdk, drawing, directory / "drc")
    test.assertEqual(drc.violations, 0, drc)
    spice = directory / "schematic.spice"
    spice.write_text(
        reference_netlist.netlist(block.package, dummies.by_module(cell), pdk)
    )
    lvs = lvs_check.lvs_report(
        runfile(MAGIC), runfile(NETGEN), pdk, drawing, spice, directory / "lvs"
    )
    test.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)


def _draws_as_marked(
    test: unittest.TestCase,
    case: fixture_goldens.WithoutContacts,
    drawn: diagram_drawer.DrawnLayout,
) -> None:
    """`drawn`, of `case` on the test's PDK, writes the GDS of `case` drawn
    with its row's string marked, byte for byte."""
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    written = []
    for name, cell in (("unmarked", drawn.cell), ("marked", case.contacted(PDK).cell)):
        path = root / f"{case.case.name}_{name}.gds"
        gds.write(cell, Tech(case.case.pdk(PDK)), path)
        written.append(path.read_bytes())
    test.assertEqual(written[0], written[1])


def _filled(pdk: pdk_lib.Pdk) -> check_estimates.Filled[signoff_pb2.HazardAnswers]:
    """`pdk`'s answers filled with its package's estimates, as the sign-off
    tool's fill fills them, its source's distance to its taps by gf180mcuD's
    14.3.4 item 3, as the checks' fixtures hold it on both PDKs."""
    answers = signoff_pb2.HazardAnswers()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.source_tap_distance.CopyFrom(
        signoff_lib.answers(pdk_testing.load("gf180mcuD")).source_tap_distance
    )
    estimated = check_estimates.load(
        pdk, check_estimates.SIGNOFF_ANSWERS, estimates_pb2.PdkEstimate
    )
    return check_estimates.filled(answers, estimated)


def _report(
    case: fixture_goldens.Fixture,
    library: cell_pb2.Library,
    package: circuit_pb2.Package | None = None,
) -> report_pb2.SignoffReport:
    """The sign-off report of `library`, `case`'s cells, as the action's
    program writes it (`measuring.measure`), of `package`, by default the
    case's circuit."""
    pdk = case.pdk(PDK)
    if package is None:
        package = case.block(PDK).package
    return measuring.measure(library, package, pdk, filled=_filled(pdk))


def _placed(
    library: cell_pb2.Library, package: circuit_pb2.Package
) -> tuple[cell_pb2.Library, circuit_pb2.Package, cell_pb2.Shape]:
    """`library`'s top placed as X1, where it stands, in a parent of its
    ports, the parent's own net x besides, and a shape of the parent's own on
    x over X1's region of x: the parent's library and circuit, and that
    shape."""
    placed = cell_pb2.Library()
    placed.CopyFrom(library)
    parents = circuit_pb2.Package()
    parents.CopyFrom(package)
    (child,) = [m for m in parents.modules if m.name == package.top]
    parent = parents.modules.add(name="parent", kind=child.kind)
    parent.ports.extend(child.ports)
    parent.netlist.nets.extend(sorted(p.name for p in child.ports))
    instance = parent.netlist.instances.add(name="X1", module=child.name)
    for net in parent.netlist.nets:
        instance.connections.add(port=net, net=net)
    parent.netlist.nets.append("x")
    parents.top = parent.name
    (region,) = [
        s
        for c in placed.cells
        for s in c.geometry.shapes
        if s.layer == "diff" and s.net == "x"
    ]
    cell = placed.cells.add(name=parent.name)
    cell.geometry.placements.add(name="X1", cell=placed.top)
    placed.top = parent.name
    own = cell.geometry.shapes.add()
    own.CopyFrom(region)
    return placed, parents, own


def _hierarchy(
    library: cell_pb2.Library,
    package: circuit_pb2.Package,
    placements: list[tuple[str, str, cell_pb2.Placement]],
) -> tuple[cell_pb2.Library, circuit_pb2.Package]:
    """`library`'s top, a module of `package`, placed by `placements`, each
    a cell's name, "parent" or "middle", that places it, and the placement,
    whose cell is "child" for `library`'s top or "middle": the parent and
    the middle cell modules of the child's ports, each instance joined to
    the nets of their names, the parent the top."""
    placed = cell_pb2.Library()
    placed.CopyFrom(library)
    parents = circuit_pb2.Package()
    parents.CopyFrom(package)
    (child,) = [m for m in parents.modules if m.name == package.top]
    names = {"child": child.name, "middle": "middle", "parent": "parent"}
    for name in ("middle", "parent"):
        module = parents.modules.add(name=name, kind=child.kind)
        module.ports.extend(child.ports)
        module.netlist.nets.extend(sorted(p.name for p in child.ports))
        placed.cells.add(name=name)
    cells = {c.name: c for c in placed.cells}
    modules = {m.name: m for m in parents.modules}
    for owner, cell, placement in placements:
        instance = modules[owner].netlist.instances.add(
            name=placement.name, module=names[cell]
        )
        for net in modules[owner].netlist.nets:
            instance.connections.add(port=net, net=net)
        added = cells[owner].geometry.placements.add()
        added.CopyFrom(placement)
        added.cell = names[cell]
    parents.top = "parent"
    placed.top = "parent"
    return placed, parents


def _regions(drawn: diagram_drawer.DrawnLayout, net: str) -> list[Rect]:
    """`net`'s diffusion in `drawn`'s cell."""
    return [s.rect for s in drawn.cell.shapes if s.layer == "diff" and s.net == net]


def _source_taps(report: report_pb2.SignoffReport) -> list[tuple[str, float, float]]:
    """The source's distance to its taps' findings of `report`: each held
    device, its source's distance and its least, in um."""
    return sorted(
        (f.item, round(f.value, 6), round(f.limit, 6))
        for f in report.findings
        if f.hazard == "source_tap_distance"
    )


# Each case's devices whose sources the source's distance to its taps
# holds, their sources and drains off their bodies, by its family.
_HELD = {
    "series": ["MNB"],
    "chain": ["MNB", "MNC"],
    "mirrored": ["MCL", "MCR", "MIL", "MIR"],
}

# By PDK and family, each held source's distance to its nearest tap and the
# least that the rows stack a tap row beside its row, in um, the same at
# both lengths: these diagrams run the drain's wire, or the outputs' and the
# tail's, to a pin on a track between the row and its tap row, which stands
# each source past the least.
_SOURCE_TAPS = {
    "gf180mcuD": {
        "series": (0.93, 0.39),
        "chain": (0.93, 0.39),
        "mirrored": (1.695, 0.39),
    },
    "sky130A": {
        "series": (0.61, 0.27),
        "chain": (0.61, 0.27),
        "mirrored": (1.235, 0.27),
    },
}


def _contact_positions(
    case: fixture_goldens.Fixture,
    drawn: diagram_drawer.DrawnLayout,
    group: str | None = None,
) -> matching_report_pb2.MatchingRule:
    """The same contact positions' rule of the matched group `group`, the
    case's one group where it is None, as the matching check measures
    `drawn`, `case`'s cell."""
    report = matching_program.report(drawn.cell, case.block(PDK).package, case.pdk(PDK))
    assert report.error == "", report.error
    (found,) = [g for g in report.groups if group is None or g.name == group]
    (rule,) = [r for r in found.rules if r.rule == "same_contact_positions"]
    return rule


def _contacted(drawn: diagram_drawer.DrawnLayout, region: Rect) -> bool:
    return any(
        s.layer == "contact" and region.overlaps(s.rect) for s in drawn.cell.shapes
    )


class UncontactedCheckTest(unittest.TestCase):
    def test_regions_without_a_contact_pass_drc_lvs_with_their_signoff_findings(
        self,
    ) -> None:
        for case in fixture_goldens.UNCONTACTED:
            fixture = case.case
            with self.subTest(case=fixture.name):
                drawn = case.drawn(PDK)
                figure = fixture.pdk(PDK).descriptor.source_drain.uncontacted_nm
                lengths = []
                for net in _NETS[_family(case)]:
                    (region,) = _regions(drawn, net)
                    self.assertFalse(_contacted(drawn, region), net)
                    # Nothing but its diffusion: no contact, strap or pin.
                    self.assertEqual(
                        [
                            s
                            for s in drawn.cell.shapes
                            if s.net == net and s.layer != "diff"
                        ],
                        [],
                        net,
                    )
                    self.assertGreaterEqual(region.width, figure, net)
                    lengths.append(region.width)
                if _family(case) == "series":
                    self.assertEqual(lengths, [figure])
                if fixture.name == "chain":
                    middle = {"gf180mcuD": 280, "sky130A": 300}[PDK]
                    self.assertEqual(lengths, [middle, middle])
                if _family(case) == "mirrored":
                    # A region and its image of one length: the figure on
                    # gf180mcuD; on sky130A at the least length, 300 nm, as
                    # the contacted region at the axis, 390 nm long with the
                    # heads centred, leaves the inner heads no room to move
                    # into it, and each stands its whole overhang, 90 nm,
                    # past its gate into the region.
                    (xl,) = _regions(drawn, "xl")
                    (xr,) = _regions(drawn, "xr")
                    self.assertEqual((xl.x0, xl.x1), (-xr.x1, -xr.x0))
                    if fixture.name == "mirrored":
                        self.assertEqual(
                            lengths, 2 * [{"gf180mcuD": figure, "sky130A": 300}[PDK]]
                        )
                # The cell records them with the row's plan.
                recorded = [
                    tuple(r.uncontacted)
                    for r in drawn.cell.transistor_rows
                    if r.uncontacted
                ]
                self.assertEqual(recorded, [case.joins])
                _passes_drc_and_lvs(self, fixture, drawn)
                report = _report(fixture, drawn.cell.library(PDK))
                self.assertEqual(list(report.errors), [])
                self.assertIn("source_tap_distance", report.checked)
                self.assertIn("contact_coverage", report.checked)
                coverage = [
                    f for f in report.findings if f.hazard == "contact_coverage"
                ]
                self.assertEqual([f for f in coverage if f.ratio > 1], [])
                if PDK == "gf180mcuD":
                    # Ledare's estimate: the recorded regions left out.
                    items = {f.item for f in coverage}
                    for net in _NETS[_family(case)]:
                        self.assertNotIn(f"{net}: diff", items)
                # The source's distance to its taps, of the row drawn again
                # from its record, its regions without a contact and its
                # heads placed by the rows' rule: each held source a finding
                # past its least (`_SOURCE_TAPS`), and its least, which the
                # row drawn again gives, the same case's drawn with every
                # region contacted, whose sources stand no nearer.
                distance, least = _SOURCE_TAPS[PDK][_family(case)]
                found = _source_taps(report)
                self.assertEqual(
                    found, [(item, distance, least) for item in _HELD[_family(case)]]
                )
                contacted = _source_taps(
                    _report(fixture, case.contacted(PDK).cell.library(PDK))
                )
                self.assertEqual(
                    [(item, least) for item, _, least in contacted],
                    [(item, least) for item, _, least in found],
                )
                self.assertTrue(
                    all(a[1] >= b[1] for a, b in zip(contacted, found, strict=True))
                )

    def test_a_matched_pair_in_series_keeps_its_node_s_contact(self) -> None:
        # The series pair matched: x without a contact would leave MNA's
        # drain and MNB's source without one and their other ends with one,
        # which the matching test fails, as it reads a side with no cut as
        # no contacts and compares each role's among the members. The rows
        # keep x's contact (rule 8), the only layout that can pass, as each
        # member's outer end keeps its own: the pair draws as with `.` on x,
        # byte for byte, records no region, and passes.
        matched = fixture_goldens.WithoutContacts(
            fixture_goldens.Fixture(
                "matched",
                "uncontacted_series.stk",
                uncontacted.matched,
                CaseParameters(),
                tuned=untaken.tuned,
            ),
            (),
            "MNA MNB",
            "MNA . MNB",
        )
        drawn = matched.drawn(PDK)
        self.assertEqual(
            [tuple(r.uncontacted) for r in drawn.cell.transistor_rows], [()]
        )
        (region,) = _regions(drawn, "x")
        self.assertTrue(_contacted(drawn, region))
        _draws_as_marked(self, matched, drawn)
        rule = _contact_positions(matched.case, drawn)
        self.assertTrue(rule.passed, rule)

    def test_a_ring_in_the_frame_beside_keeps_the_node_s_contact(self) -> None:
        # The series pair in a frame of its own, x joined by a strap to an
        # outer ring of x in the frame beside it: the ring's tap rows are a
        # third thing on x in every frame of the placement, not in their own
        # alone (rule 2), so x keeps its contact, which the strap's via
        # stands over, and the layout draws as with `.` on x. The PMOS pair
        # on both PDKs, the NMOS pair, the review's, on gf180mcuD alone, as
        # its outer ring is an n-well's around the substrate's.
        rings = [
            (
                "beside_pmos",
                "uncontacted_ring_beside_pmos.stk",
                uncontacted.pmos_ring_beside,
            )
        ]
        if PDK == "gf180mcuD":
            rings.append(
                ("beside", "uncontacted_ring_beside.stk", uncontacted.ring_beside)
            )
        for name, diagram, schematic in rings:
            with self.subTest(case=name):
                pattern = "MPA MPB" if "pmos" in name else "MNA MNB"
                ring = fixture_goldens.WithoutContacts(
                    fixture_goldens.Fixture(
                        name,
                        diagram,
                        schematic,
                        CaseParameters(),
                        tuned=uncontacted.longer,
                    ),
                    (),
                    pattern,
                    pattern.replace(" ", " . "),
                )
                drawn = ring.drawn(PDK)
                self.assertEqual(
                    [tuple(r.uncontacted) for r in drawn.cell.transistor_rows],
                    [(), ()],
                )
                (region,) = _regions(drawn, "x")
                self.assertTrue(_contacted(drawn, region))
                _draws_as_marked(self, ring, drawn)

    def test_a_ring_on_the_node_keeps_its_contact(self) -> None:
        # A series pair inside a guard ring of its bulk and an outer ring of
        # x, which a wire joins to x's contacts: the outer ring's tap row is
        # a third thing on x, which the module doesn't hold, as x is no
        # device's bulk (rule 2). x keeps its contact, so the wire joins it,
        # and the pair draws as with `.` on x, byte for byte, and passes DRC
        # and LVS. The PMOS pair on both PDKs, its outer ring the
        # substrate's; the NMOS pair, the review's, on gf180mcuD alone, as
        # its outer ring is an n-well's around the substrate's, which
        # sky130A allows only over a deep n-well.
        rings = [("ring_pmos", "uncontacted_ring_pmos.stk", uncontacted.pmos_series)]
        if PDK == "gf180mcuD":
            rings.append(("ring", "uncontacted_ring.stk", uncontacted.series))
        for name, diagram, schematic in rings:
            with self.subTest(case=name):
                pattern = "MPA MPB" if "pmos" in name else "MNA MNB"
                ring = fixture_goldens.WithoutContacts(
                    fixture_goldens.Fixture(
                        name,
                        diagram,
                        schematic,
                        CaseParameters(),
                        tuned=uncontacted.longer,
                    ),
                    (),
                    pattern,
                    pattern.replace(" ", " . "),
                )
                drawn = ring.drawn(PDK)
                self.assertEqual(
                    [tuple(r.uncontacted) for r in drawn.cell.transistor_rows], [()]
                )
                (region,) = _regions(drawn, "x")
                self.assertTrue(_contacted(drawn, region))
                _draws_as_marked(self, ring, drawn)
                _passes_drc_and_lvs(self, ring.case, drawn)

    def test_a_matched_group_contacted_alike_without_contacts_passes(self) -> None:
        # Two stacks side by side, MNA0 and MNA1 matched, each drain on its
        # own node without a contact and each source at a row's end with
        # one, and MNB0 and MNB1, each source without and both drains on y
        # with one: each role alike in every member.
        stacks = fixture_goldens.Fixture(
            "stacks_matched",
            "uncontacted_stacks.stk",
            uncontacted.stacks_matched,
            CaseParameters(),
            tuned=untaken.tuned,
        )
        drawn = stacks.drawn(PDK)
        recorded = [tuple(r.uncontacted) for r in drawn.cell.transistor_rows]
        self.assertEqual(recorded, [(0, 2)])
        for group in ("MNA0/MNA1", "MNB0/MNB1"):
            rule = _contact_positions(stacks, drawn, group)
            self.assertTrue(rule.passed, rule)

    def test_a_region_marked_dot_draws_as_before_the_rule(self) -> None:
        # Each case with `.` on its regions draws the GDS, byte for byte, and
        # the shapes and pins of the same case unmarked on a descriptor
        # without the length of a region without a contact, which draws every
        # region contacted, as the rows drew before their rule; its cell
        # records the marks, which the GDS doesn't hold.
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for case in fixture_goldens.UNCONTACTED:
            fixture = case.case
            with self.subTest(case=fixture.name):
                marked = case.contacted(PDK)
                descriptor = pdk_pb2.Pdk()
                descriptor.CopyFrom(fixture.pdk(PDK).descriptor)
                descriptor.source_drain.ClearField("uncontacted_nm")
                without = pdk_lib.Pdk(descriptor)
                before = fixture.layout().drawn(fixture.on(PDK), without)
                self.assertEqual(
                    sorted(map(repr, marked.cell.shapes)),
                    sorted(map(repr, before.cell.shapes)),
                )
                written = []
                for name, drawn, pdk in (
                    ("marked", marked, fixture.pdk(PDK)),
                    ("before", before, without),
                ):
                    path = root / f"{fixture.name}_{name}.gds"
                    gds.write(drawn.cell, Tech(pdk), path)
                    written.append(path.read_bytes())
                self.assertEqual(written[0], written[1])
                marks = [tuple(r.marks) for r in marked.cell.transistor_rows]
                self.assertTrue(all("." in m for m in marks), marks)
                self.assertEqual(
                    [tuple(r.uncontacted) for r in marked.cell.transistor_rows],
                    [()] * len(marks),
                )

    def test_a_recorded_region_tiled_otherwise_is_left_out_still(self) -> None:
        # x's region drawn as two abutting rectangles of its net, as the
        # drawing again holds the diffusion's area whatever tiles it: the
        # contact coverage leaves both out, as the region's area, and the
        # source's distance to its taps measures as before.
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        whole = drawn.cell.library(PDK)
        split = cell_pb2.Library()
        split.CopyFrom(whole)
        (shape,) = [
            s
            for c in split.cells
            for s in c.geometry.shapes
            if s.layer == "diff" and s.net == "x"
        ]
        (cell,) = [c for c in split.cells if shape in c.geometry.shapes]
        other = cell.geometry.shapes.add()
        other.CopyFrom(shape)
        middle = (shape.rect.x0 + shape.rect.x1) // 2
        shape.rect.x1 = middle
        other.rect.x0 = middle
        report = _report(case.case, split)
        self.assertEqual(list(report.errors), [])
        self.assertEqual(_source_taps(report), _source_taps(_report(case.case, whole)))
        if PDK == "gf180mcuD":
            self.assertNotIn(
                "x: diff",
                {f.item for f in report.findings if f.hazard == "contact_coverage"},
            )

    def test_a_recorded_region_leaves_out_only_its_own_cells_shapes(self) -> None:
        # The series case placed as X1 in a parent, which draws a shape of
        # its own net x over X1's region of its x: on gf180mcuD the contact
        # coverage leaves X1's recorded region out, and reads the parent's
        # shape as its own net's, another than X1's, a finding past the
        # estimate as it is on a net of another name, y; sky130A reads both
        # as before, within its figure.
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        library, package, own = _placed(
            drawn.cell.library(PDK), case.case.block(PDK).package
        )
        for net in ("x", "y"):
            own.net = net
            report = _report(case.case, library, package)
            self.assertEqual(list(report.errors), [])
            coverage = {
                f.item: f.ratio
                for f in report.findings
                if f.hazard == "contact_coverage"
            }
            if PDK == "gf180mcuD":
                self.assertNotIn("X1/x: diff", coverage)
                self.assertGreater(coverage[f"{net}: diff"], 1)
            else:
                # sky130A's published figure reads every region as before.
                self.assertTrue(all(ratio <= 1 for ratio in coverage.values()))

    def test_a_recorded_region_leaves_out_only_its_own_placements_shapes(
        self,
    ) -> None:
        # The series case placed twice in a parent, X1 where it stands and X2
        # 10 um to its left, its cell drawing a second shape of x 10 um to
        # the right of its recorded region, unrecorded: X2's lands on X1's
        # region. On gf180mcuD each placement's second shape is a finding of
        # its own, X2's too, which X1's region, of the same cell, scope, net
        # and area in the top, leaves in as another placement's.
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        top = drawn.cell.library(PDK)
        library, package, own = _placed(top, case.case.block(PDK).package)
        offset = 10_000
        (parent,) = [c for c in library.cells if c.name == library.top]
        (child,) = [c for c in library.cells if c.name == top.top]
        del parent.geometry.shapes[:]
        parent.geometry.placements.add(name="X2", cell=top.top, x=-offset)
        (module,) = [m for m in package.modules if m.name == package.top]
        second = module.netlist.instances.add()
        second.CopyFrom(module.netlist.instances[0])
        second.name = "X2"
        extra = child.geometry.shapes.add()
        extra.CopyFrom(own)
        extra.rect.x0 += offset
        extra.rect.x1 += offset
        report = _report(case.case, library, package)
        self.assertEqual(list(report.errors), [])
        coverage = {
            f.item: f.ratio for f in report.findings if f.hazard == "contact_coverage"
        }
        if PDK == "gf180mcuD":
            self.assertGreater(coverage["X1/x: diff"], 1)
            self.assertGreater(coverage["X2/x: diff"], 1)
        else:
            self.assertTrue(all(ratio <= 1 for ratio in coverage.values()))

    def test_two_placements_of_one_path_leave_out_only_their_own_shapes(
        self,
    ) -> None:
        # The series case's cell drawing a second shape of x, unrecorded, 10
        # um to the right of its recorded region, placed twice with one
        # path, "A/B": by an instance named "A/B", where it stands, and by
        # B in the middle cell that A places, turned about the middle
        # between its region and that shape, so that each placement's second
        # shape stands over the other's region. On gf180mcuD the second
        # shapes are a finding of their item, the two placements' internal x
        # of one name, which no recorded region of the other placement
        # leaves out, as a placement is told by the walk's count of its
        # entries, not by its path.
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        top = drawn.cell.library(PDK)
        (child,) = [c for c in top.cells if c.name == top.top]
        (region,) = [
            s for s in child.geometry.shapes if s.layer == "diff" and s.net == "x"
        ]
        offset = 10_000
        second = child.geometry.shapes.add()
        second.CopyFrom(region)
        second.rect.x0 += offset
        second.rect.x1 += offset
        turned = cell_pb2.Placement(
            name="B",
            x=region.rect.x0 + region.rect.x1 + offset,
            y=region.rect.y0 + region.rect.y1,
            rotation=180,
        )
        library, package = _hierarchy(
            top,
            case.case.block(PDK).package,
            [
                ("parent", "child", cell_pb2.Placement(name="A/B")),
                ("parent", "middle", cell_pb2.Placement(name="A")),
                ("middle", "child", turned),
            ],
        )
        report = _report(case.case, library, package)
        self.assertEqual(
            [e for e in report.errors if e.hazard == "contact_coverage"], []
        )
        coverage = {
            f.item: f.ratio for f in report.findings if f.hazard == "contact_coverage"
        }
        if PDK == "gf180mcuD":
            self.assertGreater(coverage["A/B/x: diff"], 1)
        else:
            self.assertTrue(all(ratio <= 1 for ratio in coverage.values()))

    def test_a_region_below_an_instance_of_no_name_is_left_out(self) -> None:
        # The series case placed as X1 in a middle cell that the parent
        # places by an instance of no name: its recorded region is left
        # out on gf180mcuD as where it is placed by named instances alone.
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        library, package = _hierarchy(
            drawn.cell.library(PDK),
            case.case.block(PDK).package,
            [
                ("parent", "middle", cell_pb2.Placement(name="")),
                ("middle", "child", cell_pb2.Placement(name="X1")),
            ],
        )
        report = _report(case.case, library, package)
        self.assertEqual(
            [e for e in report.errors if e.hazard == "contact_coverage"], []
        )
        items = [f.item for f in report.findings if f.hazard == "contact_coverage"]
        if PDK == "gf180mcuD":
            self.assertTrue(items)
            self.assertEqual([i for i in items if i.endswith("x: diff")], [])

    def test_without_the_record_the_checks_read_the_regions_as_drawn(self) -> None:
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        library = drawn.cell.library(PDK)
        for cell in library.cells:
            for row in cell.geometry.transistor_rows:
                del row.uncontacted[:]
        report = _report(case.case, library)
        # The row drawn again from a plan of every region contacted isn't
        # the cell's, which the source's distance to its taps can't measure.
        errors = [e for e in report.errors if e.hazard == "source_tap_distance"]
        self.assertEqual(len(errors), 1, report.errors)
        self.assertIn("drawn again from its plan", errors[0].reason)
        if PDK == "gf180mcuD":
            (x,) = [
                f
                for f in report.findings
                if f.hazard == "contact_coverage" and f.item == "x: diff"
            ]
            self.assertGreater(x.ratio, 1)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
