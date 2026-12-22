# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests fingers.py on the rows of the placement's tests, as native
placement places them (`testing.placed`): the pictures of
rows/testing.py, the random ones of `testing.random_pictures`, and the
rows of rows_check_test.py: each device has as many fingers as the
placement drew, each finger its source where the rows' flips put it, and
each its run of diffusion where the rows' shared regions and gaps put
it; and the finished layouts of rows_check_test. Then transistors drawn
with shapes, their gates along y and along x; blocks placed as they are,
mirrored and turned, and beside a parent's diffusion and wells; the
n-wells' edges near NMOS beside a well and PMOS in one; and channels that
are no finger of one device. Every block's golden test recognises the
fingers of its layouts too (see block_golden.py)."""

from __future__ import annotations

import itertools
import unittest
from collections import defaultdict
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from pathlib import Path
from typing import Any, cast

from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, placed_rows_testing, rows_check_test
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, DeviceRectRecord, from_library
from ledare.layout.devices import mos
from ledare.layout.fingers import Edge, Finger, FingerError, Side
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows import placement_pb2, testing
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    Block,
    Netlist,
    inout,
)
from ledare.schematic.testing import fragment
from ledare.tests.chain_fixture import testing as shared_chain

chain = block_lib.load("//ledare/tests/chain_fixture:chain").generator

_TESTDATA = Path(__file__).parent / "testdata"
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")

# The side of a channel that each side is on in its mirror image across a
# vertical axis.
_ACROSS: dict[Side | None, Side | None] = {
    "left": "right",
    "right": "left",
    "bottom": "bottom",
    "top": "top",
    None: None,
}


def _package(devices: Mapping[str, circuit_pb2.Mosfet]) -> circuit_pb2.Package:
    """A circuit of one module, "rows", of `devices`."""
    module = circuit_pb2.Module(
        name="rows",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        netlist=circuit_pb2.Netlist(
            devices=[
                circuit_pb2.Device(name=name, mosfet=m) for name, m in devices.items()
            ]
        ),
    )
    return circuit_pb2.Package(modules=[module], top="rows")


def _cell(placed: placement_pb2.Placed) -> Cell:
    """The shapes of rows placed on their own, as a cell of the module
    "rows"."""
    cell = Cell("rows")
    for shape in placed.rows.shapes:
        cell.add(shape.layer, Rect.of(shape.rect), shape.net)
    cell.freeze()
    return cell


def _sides(
    group: placement_pb2.PlannedGroup,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[tuple[str, Side | None]]:
    """Each finger of `group`, left to right, with the side of its source:
    a group's regions alternate between its source and drain, from the
    source unless it is flipped."""
    m = devices[group.device]
    first, second = (m.d, m.s) if group.flipped else (m.s, m.d)
    regions = [first if i % 2 == 0 else second for i in range(group.fingers + 1)]
    sides: list[tuple[str, Side | None]] = []
    for k in range(group.fingers):
        side: Side | None = None
        if m.s != m.d:
            side = "left" if regions[k] == m.s else "right"
        sides.append((group.device, side))
    return sides


def _planned(placed: placement_pb2.Placed) -> list[placement_pb2.Plan]:
    """The transistor rows of `placed`, bottom up, as native placement
    planned them (`PlacedRow.plan`)."""
    return [r.plan for r in reversed(placed.placed_rows) if r.HasField("plan")]


def _flips(
    placed: placement_pb2.Placed,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[list[tuple[str, Side | None]]]:
    """The fingers of each transistor row of `placed`, bottom up, from left
    to right, with their sources' sides, as the rows' flips put them: a
    mirrored row's right half is its images' groups, mirrored; and the
    row's dummies at its outer ends, named "dummy", whose sources and
    drains are on one net."""
    found: list[list[tuple[str, Side | None]]] = []
    for row in _planned(placed):
        places = [place for group in row.groups for place in _sides(group, devices)]
        if row.symmetric:
            for group in reversed(row.images):
                places += [
                    (device, _ACROSS[side])
                    for device, side in reversed(_sides(group, devices))
                ]
        dummies: list[tuple[str, Side | None]] = [("dummy", None)] * row.dummies
        found.append(dummies + places + dummies)
    return found


def _runs(placed: placement_pb2.Placed) -> list[tuple[list[int], dict[int, str]]]:
    """The run of diffusion of each finger of each transistor row of
    `placed`, bottom up, from left to right, numbered from 0 in each row,
    and the steps between runs, as the rows drew them: each channel of the
    row's diffusion, a `diff` shape without a net, left to right, the
    dummies' among them; neighbouring channels in one run where a region
    of the row's diffusion, on a net, touches both, at one width, and a
    gap apart where none does; where one joins them at two widths, a step,
    they are in two runs, the step's side of the narrower one by the run
    before it ("left" or "right"), whose diffusion, as the recognition
    reads it, runs on past the step. That the rows join neighbours where
    their marks and ends say they share is the rows' crate's to test
    (rows/planning_tests.rs's
    `the_rows_draw_their_runs_where_their_neighbours_share`)."""
    found: list[tuple[list[int], dict[int, str]]] = []
    diff_shapes = [
        (Rect.of(s.rect), s.net) for s in placed.rows.shapes if s.layer == "diff"
    ]
    for row in reversed(placed.placed_rows):
        if not row.HasField("plan"):
            continue
        active = Rect.of(row.active)
        diffusion = [(rect, net) for rect, net in diff_shapes if active.contains(rect)]
        channels = sorted(
            (rect for rect, net in diffusion if not net), key=lambda r: r.x0
        )
        regions = [rect for rect, net in diffusion if net]
        runs: list[int] = [0]
        steps: dict[int, str] = {}
        run = 0
        for before, channel in itertools.pairwise(channels):
            if not any(r.touches(before) and r.touches(channel) for r in regions):
                run += 1
            elif before.height != channel.height:
                steps[run] = "left" if before.height < channel.height else "right"
                run += 1
            runs.append(run)
        found.append((runs, steps))
    return found


def _clusters(found: list[Finger]) -> list[list[Finger]]:
    """The fingers of each row of transistors, bottom up, each row from
    left to right: rows are fingers whose channels overlap in y."""
    clusters: list[list[Finger]] = []
    for finger in sorted(found, key=lambda f: f.channel.y0):
        if clusters and finger.channel.y0 < max(f.channel.y1 for f in clusters[-1]):
            clusters[-1].append(finger)
        else:
            clusters.append([finger])
    return [sorted(row, key=lambda f: f.channel.x0) for row in clusters]


def _rows(found: list[Finger]) -> list[list[tuple[str, Side | None]]]:
    """The fingers of each row of transistors, bottom up, from left to
    right, with their sources' sides; the dummies that the cell reports
    named "dummy"."""
    return [
        [("dummy" if f.dummy else f.device, f.source) for f in row]
        for row in _clusters(found)
    ]


def _counts(found: list[Finger]) -> dict[str, int]:
    """The fingers of each device, without the dummies."""
    counts: dict[str, int] = defaultdict(int)
    for finger in found:
        if not finger.dummy:
            counts[finger.name] += 1
    return dict(counts)


def _dummies(found: list[Finger]) -> dict[str, int]:
    """The fingers of each dummy that the cells report."""
    counts: dict[str, int] = defaultdict(int)
    for finger in found:
        if finger.dummy:
            counts[finger.name] += 1
    return dict(counts)


def _mosfets(block: Block) -> dict[str, circuit_pb2.Mosfet]:
    return {
        d.name: d.mosfet
        for d in block.module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }


# A butted row's ends (mos.rs's `butted_dimensions` and `butt`) at
# the gates of rows_check_test's butted cases, 0.28 um long on gf180mcuD
# and 0.15 um on sky130A, by the PDK: the least end of a run beyond its
# outer gate, 440 and 265 nm; the end of a run that a tap butts, its
# contacts within its diffusion by the PDK's figure for a butted tap's
# contacts (gf180mcuD's CO.5a and CO.5b, 0.1 um; sky130A's licon.5b,
# 0.06 um), 470 and 285 nm; and a butted outer region, from its end gate
# to the butting edge, 495 and 320 nm.
_BUTTED = {"gf180mcuD": (440, 470, 495), "sky130A": (265, 285, 320)}

# A wider gate's end region where a row steps to narrower neighbours
# (tech.rs's `relaxed_step_end`), by the PDK and the least end: at the
# gates of rows_check_test's `marked` cases, gf180mcuD's 440 nm lengthened
# to the drawn figure, DFM.11's 110 %, on its 5 nm grid; sky130A's, which
# has no such figure, as it is.
_STEP_END = {("gf180mcuD", 440): 485, ("sky130A", 265): 265}


def _declared_butted(picture: str, butted: Collection[int] = ()) -> list[bool]:
    """Whether each transistor row of `picture`, bottom up, is declared
    `butted` in the fixture's declaration (never read from the placement's own
    plan)."""
    lines = [
        clean for raw in picture.splitlines() if (clean := raw.split("#", 1)[0].strip())
    ]
    flagged = set(butted)
    return [k in flagged for k, line in enumerate(lines) if line.split()[0] != "tap"][
        ::-1
    ]


class RowsTest(unittest.TestCase):
    """The fingers of rows of transistors: as many of each device as the
    rows drew, their gates along y, their sources where the rows' flips put
    them, and their runs of diffusion where the rows share it and where
    they leave a gap."""

    def _check(
        self,
        name: str,
        tech: Tech,
        cell: Cell,
        package: circuit_pb2.Package,
        placed: placement_pb2.Placed,
        devices: Mapping[str, circuit_pb2.Mosfet],
        declared_butted: Sequence[bool],
    ) -> list[Finger]:
        found = fingers_lib.fingers(cell, package, tech.pdk.descriptor.layout)
        self.assertEqual(
            _counts(found), {c.name: c.count for c in placed.fingers}, name
        )
        self.assertEqual(
            sum(_dummies(found).values()), sum(m.fingers for m in placed.dummies), name
        )
        self.assertEqual(
            {d.name: d.mosfet.fingers for d in cell.dummies}, _dummies(found), name
        )
        self.assertEqual({f.direction for f in found}, {"y"}, name)
        self.assertEqual(_rows(found), _flips(placed, devices), name)
        # The lengths of diffusion at a run's ends and between runs don't
        # depend on the gates' length.
        d = mos.dimensions(tech, min(m.length_nm for m in devices.values()))
        clusters, runs = _clusters(found), _runs(placed)
        # Bottom up, as the clusters and the runs are.
        for k, (row, (numbers, steps), is_butted) in enumerate(
            zip(clusters, runs, declared_butted, strict=True)
        ):
            # A butted row's ends hold its contacts within its diffusion by
            # the PDK's figure, and its outer ends are as long as its
            # butted taps need (`_BUTTED`).
            butted_end, outer = None, 0
            if is_butted:
                least, butted_end, outer = _BUTTED[tech.pdk.name]
                self.assertEqual(d.end, least, name)
            self._check_runs(
                tech,
                f"{name}, row {k}",
                row,
                numbers,
                d,
                steps,
                outer,
                devices,
                butted_end,
            )
        return found

    def _check_runs(
        self,
        tech: Tech,
        name: str,
        row: list[Finger],
        runs: list[int],
        d: mos.Dimensions,
        steps: Mapping[int, str],
        outer: int = 0,
        devices: Mapping[str, circuit_pb2.Mosfet] | None = None,
        butted_end: int | None = None,
    ) -> None:
        """Checks that the fingers of `row`, left to right, are in the runs
        of diffusion that `runs` numbers: the fingers of a run in one,
        which ends `d.end` beyond its outer gates, each run at least `d.gap`
        from the one before it; but at a step (`steps`, `_numbered`), the
        wider run ends beyond its gate, at the step, by `d.end` lengthened
        to `tech`'s drawn figure (`_STEP_END`, GF180MCU's DFM.11), and the
        narrower one's diffusion runs on past it; and where `outer` is
        given, a butted row's, its outer ends that are sources on their
        bulk, by `devices`, `outer` beyond its outer gates, and the other
        end of a run that a tap butts `butted_end` beyond its gate."""

        def butted(finger: Finger, side: Side) -> bool:
            mosfet = (devices or {}).get(finger.device)
            if not outer or mosfet is None:
                # A dummy shares the bulk's region at a butted row's end.
                return bool(outer)
            if finger.source is None:
                return mosfet.s == mosfet.b
            return (mosfet.s if finger.source == side else mosfet.d) == mosfet.b

        by_run: dict[int, list[Finger]] = defaultdict(list)
        for finger, run in zip(row, runs, strict=True):
            by_run[run].append(finger)
        previous: Rect | None = None
        first, last = min(by_run), max(by_run)
        for run, members in sorted(by_run.items()):
            where = f"{name}, run {run}: {', '.join(f.name for f in members)}"
            diffusion = members[0].diffusion
            self.assertEqual({f.diffusion for f in members}, {diffusion}, where)
            left = run == first and butted(by_run[first][0], "left")
            right = run == last and butted(by_run[last][-1], "right")
            own = butted_end if butted_end is not None and (left or right) else d.end
            if steps.get(run - 1) != "right":
                end = outer if left else own
                if steps.get(run - 1) == "left":
                    end = _STEP_END[(tech.pdk.name, own)]
                self.assertEqual(members[0].sa, end, where)
            if steps.get(run) != "left":
                end = outer if right else own
                if steps.get(run) == "right":
                    end = _STEP_END[(tech.pdk.name, own)]
                self.assertEqual(members[-1].sb, end, where)
            if previous is not None and run - 1 not in steps:
                self.assertGreaterEqual(diffusion.x0 - previous.x1, d.gap, where)
            previous = diffusion

    def test_pictures(self) -> None:
        """`testing`'s pictures, each row's sources and drains up, all of
        which native placement places: in `stuck`, M2 and M7 are on the
        same nets, which the error names. `cascoded_load`'s rows, 8.26 um
        from their taps on sky130A, are beyond its 6 um, so it draws at
        Magic's 15 um (decisions/rows.md, "A fixture of Ledare's whose
        subject isn't the tap distance ...")."""
        for pdk in testing.PDKS:
            at_15 = Tech(fixture_pdk(pdk))
            for name, (picture, devices) in testing.pictures(at_15.pdk).items():
                tech = at_15 if name == "cascoded_load" else testing.tech(pdk)
                with self.subTest(pdk=pdk, picture=name):
                    placed = testing.placed(tech, picture, devices)
                    assert placed.placed is not None
                    self._parallel(
                        name, tech, placed.placed, devices, _declared_butted(picture)
                    )

    def test_random_pictures(self) -> None:
        """The random pictures (`testing.random_pictures`), all of which
        native placement places, as `test_pictures` checks them. A third of
        them, as their seed draws them, are beyond sky130A's 6 um, about
        7.05 um from their taps, so the family draws at Magic's 15 um
        (decisions/rows.md, "A fixture of Ledare's whose subject isn't the
        tap distance ...")."""
        for pdk in testing.PDKS:
            tech = Tech(fixture_pdk(pdk))
            for name, picture, devices in testing.random_pictures(tech):
                with self.subTest(pdk=pdk, picture=name):
                    placed = testing.placed(tech, picture, devices)
                    assert placed.placed is not None
                    self._parallel(
                        name, tech, placed.placed, devices, _declared_butted(picture)
                    )

    def _parallel(
        self,
        name: str,
        tech: Tech,
        placed: placement_pb2.Placed,
        devices: Mapping[str, circuit_pb2.Mosfet],
        declared_butted: Sequence[bool],
    ) -> None:
        """Checks the fingers of rows placed on their own, as `_check` does;
        or, where devices are on the same nets, that the error names
        them."""
        nets: dict[tuple[str, frozenset[str]], list[str]] = defaultdict(list)
        for device, m in sorted(devices.items()):
            nets[(m.g, frozenset((m.s, m.d)))].append(device)
        parallel = [names for names in nets.values() if len(names) > 1]
        cell, package = _cell(placed), _package(devices)
        if not parallel:
            self._check(name, tech, cell, package, placed, devices, declared_butted)
            return
        with self.assertRaises(FingerError) as raised:
            fingers_lib.fingers(cell, package, tech.pdk.descriptor.layout)
        for names in parallel:
            self.assertIn(
                f"is {' or '.join(names)}, which are on the same nets",
                str(raised.exception),
            )

    def test_rows_check_cases(self) -> None:
        """The rows that rows_check_test places and checks with DRC: rows of
        one polarity and both, of fingers, widths, lengths and multipliers,
        interdigitated, mirrored and with dummies, as `_check` checks rows,
        each device's fingers the schematic's; and its other cases (rows in
        frames, and any that it adds to `_cases` alone), whose fingers must
        be the schematic's."""
        for pdk_name in testing.PDKS:
            checked: set[str] = set()
            # Each case on the PDK that rows_check_test draws it on
            # (`case_pdk`), its rows made on it.
            for at_15 in (False, True):
                pdk = fixture_pdk(pdk_name) if at_15 else pdk_testing.load(pdk_name)
                tech = Tech(pdk)
                for name, rows in _rows_check(pdk):
                    if (name in rows_check_test.AT_15_UM) != at_15:
                        continue
                    checked.add(name)
                    with self.subTest(pdk=pdk_name, case=name):
                        cell, placed = rows_check_test._placed(rows, pdk)
                        devices = _mosfets(rows.block)
                        package = rows.block.package
                        found = self._check(
                            name,
                            tech,
                            cell,
                            package,
                            placed.rows,
                            devices,
                            _declared_butted(rows.picture, rows.butted),
                        )
                        self.assertEqual(
                            _counts(found),
                            {n: m.fingers * m.multiplier for n, m in devices.items()},
                        )
            pdk = pdk_testing.load(pdk_name)
            others = rows_check_test._cases(pdk)
            self.assertIn("rings_in_frames", set(others) - checked)
            for name, make in others.items():
                if name in checked:
                    continue
                with self.subTest(pdk=pdk_name, case=name):
                    case = make()
                    self.assertTrue(
                        fingers_lib.fingers(
                            case.cell, case.block.package, pdk.descriptor.layout
                        )
                    )

    def test_exact_runs(self) -> None:
        """SA and SB as the rows' dimensions give them: in rows_check_test's
        `fingers`, devices of one to four fingers each alone in a row; in
        its `symmetric`, M3 and M4 in one run across the axis (whose region
        there is as long as one between gates, as their gates' head joins
        across it), and M5 and M6 a gap apart at the axis."""
        for pdk_name in testing.PDKS:
            pdk = pdk_testing.load(pdk_name)
            n = rows_check_test._Kind(pdk, nmos=True)
            d = mos.dimensions(Tech(pdk), n.length)
            pitch = n.length + d.shared

            def lengths(count: int) -> list[tuple[int, int]]:
                """SA and SB of `count` fingers in a run, at the pitch."""
                return [
                    (d.end + k * pitch, d.end + (count - 1 - k) * pitch)
                    for k in range(count)
                ]

            with self.subTest(pdk=pdk_name, case="fingers"):
                found = _placed(pdk, rows_check_test._fingers(n))
                for count in range(1, 5):
                    self.assertEqual(
                        [(f.sa, f.sb) for f in found if f.device == f"M{count}"],
                        lengths(count),
                    )
            with self.subTest(pdk=pdk_name, case="symmetric"):
                found = _placed(pdk, rows_check_test._symmetric(n))
                across = sorted(
                    (f for f in found if f.device in ("M3", "M4")),
                    key=lambda f: f.channel.x0,
                )
                self.assertEqual([f.device for f in across], ["M3"] * 2 + ["M4"] * 2)
                self.assertEqual([(f.sa, f.sb) for f in across], lengths(4))
                m5, m6 = (
                    next(f for f in found if f.device == name) for name in ("M5", "M6")
                )
                self.assertEqual((m5.sa, m5.sb, m6.sa, m6.sb), (d.end,) * 4)
                self.assertGreaterEqual(m6.diffusion.x0 - m5.diffusion.x1, d.gap)

    def test_dummies_lengthen_the_end_fingers_diffusion(self) -> None:
        """In rows_check_test's `dummies_at_bulk`, the pair's run of
        diffusion with two dummies at each end: every finger's run is the
        row's, its ends `d.end` beyond the outer dummies' gates, so that
        the pair's outer fingers have two gates and their regions beyond
        them, where they would have `d.end` alone."""
        for pdk_name in testing.PDKS:
            pdk = pdk_testing.load(pdk_name)
            n = rows_check_test._Kind(pdk, nmos=True)
            d = mos.dimensions(Tech(pdk), n.length)
            found = _placed(pdk, rows_check_test._dummies_at_bulk(n))
            with self.subTest(pdk=pdk_name):
                pair = [f for f in found if f.device in ("M3", "M4")]
                dummies = [
                    f for f in found if f.dummy and f.channel.y0 == pair[0].channel.y0
                ]
                self.assertEqual(len(dummies), 4)
                self.assertEqual(
                    {f.diffusion for f in pair + dummies}, {pair[0].diffusion}
                )
                outer = min(pair, key=lambda f: f.channel.x0)
                self.assertGreaterEqual(outer.sa, d.end + 2 * (n.length + d.shared))
                first = min(dummies, key=lambda f: f.channel.x0)
                self.assertEqual(first.sa, d.end)

    def test_blocks_of_blocks(self) -> None:
        """Ledare's shared chain of two stages, each placed as it is, the
        second mirrored, as its build drew it: each stage's fingers, by its
        path, of its module."""
        for pdk_name in testing.PDKS:
            pdk = pdk_testing.load(pdk_name)
            block = chain(shared_chain.parameters(pdk_name), pdk)
            cell = from_library(
                cell_pb2.Library.FromString(
                    shared_chain.built("chain", pdk_name).cells.read_bytes()
                )
            )
            found = fingers_lib.fingers(cell, block.package, pdk.descriptor.layout)
            self.assertEqual(
                _counts(found),
                {"X1/M1": 1, "X1/M2": 1, "X2/M1": 1, "X2/M2": 1},
            )
            self.assertEqual(
                {(f.path, f.module) for f in found},
                {(name, block.instance(name).name) for name in ("X1", "X2")},
            )


def _placed(pdk: Pdk, rows: rows_check_test._Rows) -> list[Finger]:
    """The fingers of a rows_check_test case's rows, placed on `pdk` as it
    places them, with the dummies that the cell reports."""
    cell, _ = rows_check_test._placed(rows, pdk)
    return fingers_lib.fingers(cell, rows.block.package, pdk.descriptor.layout)


def _rows_check(pdk: Pdk) -> Iterator[tuple[str, rows_check_test._Rows]]:
    """rows_check_test's cases of rows, by name: each block and its
    picture, with the dummies that the case states."""
    n = rows_check_test._Kind(pdk, nmos=True)
    p = rows_check_test._Kind(pdk, nmos=False)
    for name, one in rows_check_test._ONE.items():
        for kind in (n, p):
            yield f"{name}_{kind.name}", one(kind)
    for name, both in rows_check_test._BOTH.items():
        yield name, both(n, p)


# --- Transistors drawn with shapes -----------------------------------------


def _transistors(pdk: Pdk, *devices: tuple[str, str, str, str, bool]) -> Block:
    """A block of core transistors 1 um wide and 0.5 um long: (name, drain,
    gate, source, PMOS) each, the PMOS on bulk vdd, the NMOS on vss; its
    every net a port."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for name, d, g, s, pmos in devices:
        if pmos:
            netlist.add(name, core.pmos(w=1000, l=500), d=d, g=g, s=s, b="vdd")
        else:
            netlist.add(name, core.nmos(w=1000, l=500), d=d, g=g, s=s, b="vss")
    return fragment(netlist, "shapes")


def _along_y(cell: Cell, x: int, left: str, gate: str, right: str) -> None:
    """A finger 1 um wide with its gate 0.5 um long along y, at x, between
    diffusion 0.6 um long on `left` and on `right`."""
    cell.add("diff", Rect(x, 0, x + 600, 1000), left)
    cell.add("diff", Rect(x + 600, 0, x + 1100, 1000))
    cell.add("diff", Rect(x + 1100, 0, x + 1700, 1000), right)
    cell.add("poly", Rect(x + 600, -300, x + 1100, 1300), gate)


def _along_x(cell: Cell, x: int, below: str, gate: str, above: str) -> None:
    """A finger as `_along_y` draws it, turned: its gate along x."""
    cell.add("diff", Rect(x, 0, x + 1000, 600), below)
    cell.add("diff", Rect(x, 600, x + 1000, 1100))
    cell.add("diff", Rect(x, 1100, x + 1000, 1700), above)
    cell.add("poly", Rect(x - 300, 600, x + 1300, 1100), gate)


class ShapesTest(unittest.TestCase):
    """Transistors drawn with shapes, not rows."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_gates_either_way(self) -> None:
        """MA's gate runs along y, its source on the left; MB's along x, its
        source above; MC is a PMOS in an n-well, beside which MB is."""
        block = _transistors(
            self.pdk,
            ("MA", "y", "a", "vss", False),
            ("MB", "z", "b", "vss", False),
            ("MC", "w", "c", "vdd", True),
        )
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        _along_x(cell, 3000, "z", "b", "vss")
        cell.add("nwell", Rect(5000, -1000, 8000, 3000))
        _along_y(cell, 6000, "vdd", "c", "w")
        cell.freeze()
        found = {
            f.device: f
            for f in fingers_lib.fingers(
                cell, block.package, self.pdk.descriptor.layout
            )
        }
        ma, mb, mc = found["MA"], found["MB"], found["MC"]
        self.assertEqual(
            (ma.channel, ma.direction, ma.source, ma.length, ma.width),
            (Rect(600, 0, 1100, 1000), "y", "left", 500, 1000),
        )
        self.assertEqual(
            (ma.diffusion, ma.sa, ma.sb), (Rect(0, 0, 1700, 1000), 600, 600)
        )
        self.assertEqual(
            (mb.channel, mb.direction, mb.source, mb.length, mb.width),
            (Rect(3000, 600, 4000, 1100), "x", "top", 500, 1000),
        )
        self.assertEqual(
            (mb.diffusion, mb.sa, mb.sb), (Rect(3000, 0, 4000, 1700), 600, 600)
        )
        # MB's source's diffusion is above its channel, its drain's below.
        self.assertEqual((mb.source_diffusion, mb.drain_diffusion), (6, 4))
        self.assertEqual((ma.path, ma.module, ma.name), ("", block.name, "MA"))
        # The well's edges, nearest first: its left edge 1 um from MB, and
        # from MC 0.9 um its right edge, 1 um its bottom, 1.6 um its left
        # and 2 um its top.
        self.assertEqual((mb.well, mc.well), ("out", "in"))
        self.assertEqual(mb.wells[0], Edge(5000, -1000, 5000, 3000))
        self.assertEqual(mb.wells[0].distance(mb.channel), 1000)
        self.assertEqual(
            mc.wells,
            (
                Edge(8000, -1000, 8000, 3000),
                Edge(5000, -1000, 8000, -1000),
                Edge(5000, -1000, 5000, 3000),
                Edge(5000, 3000, 8000, 3000),
            ),
        )
        self.assertEqual(len(ma.wells), 4)

    def test_wells_within_20_um(self) -> None:
        """A well's edges 20 um from a finger are the finger's, and those
        of a well 20.7 um away aren't: the well on the left's right edge,
        and its lower and upper edges, which end 20 um from the channel."""
        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        cell.add("nwell", Rect(-22000, 0, -19400, 1000))
        cell.add("nwell", Rect(21800, 0, 25000, 1000))
        cell.freeze()
        (ma,) = fingers_lib.fingers(cell, block.package, self.pdk.descriptor.layout)
        self.assertEqual(
            ma.wells,
            (
                Edge(-22000, 0, -19400, 0),
                Edge(-22000, 1000, -19400, 1000),
                Edge(-19400, 0, -19400, 1000),
            ),
        )
        self.assertEqual({e.distance(ma.channel) for e in ma.wells}, {20000})

    def test_poly_past_every_side(self) -> None:
        """Poly past all four sides of a channel crosses it the way that
        has diffusion on the other two: MA's gate along y, between its
        source and drain left and right of it; MB's along x, between theirs
        below and above it."""
        block = _transistors(
            self.pdk, ("MA", "y", "a", "vss", False), ("MB", "z", "b", "vss", False)
        )
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        cell.add("poly", Rect(500, -300, 1200, 1300), "a")
        _along_x(cell, 3000, "z", "b", "vss")
        cell.add("poly", Rect(2700, 500, 4300, 1200), "b")
        cell.freeze()
        found = {
            f.device: f
            for f in fingers_lib.fingers(
                cell, block.package, self.pdk.descriptor.layout
            )
        }
        self.assertEqual((found["MA"].direction, found["MA"].source), ("y", "left"))
        self.assertEqual((found["MB"].direction, found["MB"].source), ("x", "top"))

    def test_neighbours_share_diffusion(self) -> None:
        """Two fingers sharing their drain's diffusion are in one run, which
        ends at the outer regions' ends."""
        block = _transistors(
            self.pdk, ("MA", "y", "a", "vss", False), ("MB", "y", "b", "vss", False)
        )
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        cell.add("diff", Rect(1700, 0, 2200, 1000))
        cell.add("diff", Rect(2200, 0, 2800, 1000), "vss")
        cell.add("poly", Rect(1700, -300, 2200, 1300), "b")
        cell.freeze()
        found = {
            f.device: f
            for f in fingers_lib.fingers(
                cell, block.package, self.pdk.descriptor.layout
            )
        }
        self.assertEqual(found["MA"].diffusion, Rect(0, 0, 2800, 1000))
        self.assertEqual((found["MA"].sa, found["MA"].sb), (600, 1700))
        self.assertEqual((found["MB"].sa, found["MB"].sb), (1700, 600))
        self.assertEqual((found["MA"].source, found["MB"].source), ("left", "right"))
        # The diffusion that each's source and drain enter, by its index
        # among the cell's shapes: the drain's, between them, is both's.
        ma, mb = found["MA"], found["MB"]
        self.assertEqual((ma.source_diffusion, ma.drain_diffusion), (0, 2))
        self.assertEqual((mb.source_diffusion, mb.drain_diffusion), (5, 2))

    def test_a_run_is_its_own_drawings_in_its_cell(self) -> None:
        """Diffusion of vss against MA's source, drawn by a subcell that the
        cell flattened (`Shape.scope`), is no part of MA's run, which ends
        where the cell's own drawing ends it; drawn by the cell itself, it
        is."""
        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        for scope, run, sa in (
            ("first", Rect(0, 0, 1700, 1000), 600),
            ("", Rect(-500, 0, 1700, 1000), 1100),
        ):
            with self.subTest(scope=scope):
                cell = Cell(block.name)
                _along_y(cell, 0, "vss", "a", "y")
                cell.add("diff", Rect(-500, 0, 0, 1000), "vss", scope=scope)
                cell.freeze()
                (ma,) = fingers_lib.fingers(
                    cell, block.package, self.pdk.descriptor.layout
                )
                self.assertEqual((ma.source, ma.diffusion, ma.sa), ("left", run, sa))

    def test_source_and_drain_on_one_net(self) -> None:
        block = _transistors(self.pdk, ("MA", "vss", "a", "vss", False))
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "vss")
        cell.freeze()
        (ma,) = fingers_lib.fingers(cell, block.package, self.pdk.descriptor.layout)
        self.assertIsNone(ma.source)
        # The source's diffusion is the one on the left.
        self.assertEqual((ma.source_diffusion, ma.drain_diffusion), (0, 2))


class ErrorTest(unittest.TestCase):
    """Channels that are no finger of one device, and devices with other
    than their fingers."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def _problems(self, block: Block, cell: Cell) -> list[str]:
        cell.freeze()
        with self.assertRaises(FingerError) as raised:
            fingers_lib.fingers(cell, block.package, self.pdk.descriptor.layout)
        return raised.exception.problems

    def test_parallel_devices(self) -> None:
        """MA and MB are on the same nets: their fingers can't be told
        apart."""
        block = _transistors(
            self.pdk, ("MA", "y", "a", "vss", False), ("MB", "vss", "a", "y", False)
        )
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        _along_y(cell, 3000, "vss", "a", "y")
        problems = self._problems(block, cell)
        self.assertEqual(
            problems[0],
            f"{block.name}: channel at (0.6, 0)-(1.1, 1) um (gate a, between vss "
            "and y) is MA or MB, which are on the same nets: the fingers of "
            "parallel devices can't be told apart (LVS merges those of one cell "
            "and length)",
        )
        self.assertEqual(len(problems), 4)

    def test_no_such_device(self) -> None:
        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "b", "y")
        self.assertEqual(
            self._problems(block, cell),
            [
                f"{block.name}: channel at (0.6, 0)-(1.1, 1) um (gate b, between vss "
                "and y) is no MOSFET of the module",
                f"{block.name}: MA has 1 finger in the schematic but 0 in the cell",
            ],
        )

    def test_reported_dummies(self) -> None:
        """A cell's dummies are its fingers on their nets: MA's beside a
        dummy whose source and drain are on y and whose gate is on vss, as
        many as the cell reports; a dummy of other than its fingers, a
        channel that is neither the module's nor a dummy, and a dummy and a
        device on the same nets are errors."""
        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        dummy = circuit_pb2.Device(
            name="dummy1",
            mosfet=circuit_pb2.Mosfet(
                d="y", g="vss", s="y", b="vss", fingers=2, multiplier=1
            ),
        )
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        _along_y(cell, 3000, "y", "vss", "y")
        _along_y(cell, 6000, "y", "vss", "y")
        cell.dummy(dummy)
        cell.freeze()
        found = fingers_lib.fingers(cell, block.package, self.pdk.descriptor.layout)
        self.assertEqual(
            [(f.device, f.dummy, f.source) for f in found],
            [("MA", False, "left"), ("dummy1", True, None), ("dummy1", True, None)],
        )
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        _along_y(cell, 3000, "y", "vss", "y")
        _along_y(cell, 6000, "y", "b", "y")
        cell.dummy(dummy)
        self.assertEqual(
            self._problems(block, cell),
            [
                f"{block.name}: channel at (6.6, 0)-(7.1, 1) um (gate b, between y "
                "and y) is no MOSFET of the module or dummy of the cell",
                f"{block.name}: dummy dummy1 has 2 fingers as the cell reports it "
                "but 1 drawn",
            ],
        )
        on_vss = _transistors(self.pdk, ("MA", "vss", "a", "vss", False))
        cell = Cell(on_vss.name)
        _along_y(cell, 0, "vss", "a", "vss")
        cell.dummy(
            circuit_pb2.Device(
                name="dummy1",
                mosfet=circuit_pb2.Mosfet(
                    d="vss", g="a", s="vss", b="vss", fingers=1, multiplier=1
                ),
            )
        )
        self.assertIn(
            "is MA or dummy1, which are on the same nets",
            self._problems(on_vss, cell)[0],
        )

    def test_dummies_on_one_set_of_nets_are_told_apart_by_size(self) -> None:
        """A cell reports the dummies of each size apart, as beside rows of
        two widths that end on one net: each channel is the one of its
        width and length."""
        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        # 1 um wide, as _along_y draws them, and 2 um wide.
        _along_y(cell, 3000, "y", "vss", "y")
        cell.add("diff", Rect(6000, 0, 6600, 2000), "y")
        cell.add("diff", Rect(6600, 0, 7100, 2000))
        cell.add("diff", Rect(7100, 0, 7700, 2000), "y")
        cell.add("poly", Rect(6600, -300, 7100, 2300), "vss")
        for name, width in (("dummy1", 1000), ("dummy2", 2000)):
            cell.dummy(
                circuit_pb2.Device(
                    name=name,
                    mosfet=circuit_pb2.Mosfet(
                        d="y",
                        g="vss",
                        s="y",
                        b="vss",
                        finger_width_nm=width,
                        length_nm=500,
                        fingers=1,
                        multiplier=1,
                    ),
                )
            )
        cell.freeze()
        found = fingers_lib.fingers(cell, block.package, self.pdk.descriptor.layout)
        self.assertEqual([f.device for f in found], ["MA", "dummy1", "dummy2"])

    def test_an_nmos_and_a_pmos_dummy_of_one_size_by_their_implants(self) -> None:
        """An NMOS and a PMOS dummy of one size on vss, all four nets, as a
        cell that flattened two subcells' rows reports them: each channel
        is the one of its implant's polarity. Under neither implant, each
        is either, and refused; and two dummies of one polarity stay
        parallel under it."""

        def dummy(name: str, polarity: circuit_pb2.Polarity) -> circuit_pb2.Device:
            return circuit_pb2.Device(
                name=name,
                mosfet=circuit_pb2.Mosfet(
                    d="vss",
                    g="vss",
                    s="vss",
                    b="vss",
                    polarity=polarity,
                    finger_width_nm=1000,
                    length_nm=500,
                    fingers=1,
                    multiplier=1,
                ),
            )

        def drawn(implanted: bool, *dummies: circuit_pb2.Device) -> Cell:
            cell = Cell(block.name)
            _along_y(cell, 0, "vss", "a", "y")
            for k, device in enumerate(dummies):
                x = 3000 * (k + 1)
                _along_y(cell, x, "vss", "vss", "vss")
                pmos = device.mosfet.polarity == circuit_pb2.PMOS
                if implanted:
                    implant = "pplus" if pmos else "nplus"
                    cell.add(implant, Rect(x - 200, -200, x + 1900, 1200))
                cell.dummy(device)
            return cell

        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        nmos, pmos = (
            dummy("dummy1", circuit_pb2.NMOS),
            dummy("dummy2", circuit_pb2.PMOS),
        )
        cell = drawn(True, pmos, nmos)
        cell.freeze()
        found = fingers_lib.fingers(cell, block.package, self.pdk.descriptor.layout)
        self.assertEqual(
            [(f.device, f.channel.x0) for f in found],
            [("MA", 600), ("dummy2", 3600), ("dummy1", 6600)],
        )
        either = (
            "(gate vss, between vss and vss) is dummy1 or dummy2, which are on "
            "the same nets"
        )
        problems = self._problems(block, drawn(False, pmos, nmos))
        self.assertEqual(sum(either in p for p in problems), 2)
        twin = dummy("dummy3", circuit_pb2.NMOS)
        problems = self._problems(block, drawn(True, nmos, twin))
        self.assertIn("is dummy1 or dummy3, which are on the same nets", problems[0])

    def test_channels_that_no_gate_crosses(self) -> None:
        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        # No poly over it; poly of two nets; poly that ends on it.
        cell.add("diff", Rect(3000, 0, 3500, 1000))
        cell.add("diff", Rect(5000, 0, 5500, 1000))
        cell.add("poly", Rect(5000, -300, 5200, 1300), "a")
        cell.add("poly", Rect(5300, -300, 5500, 1300), "b")
        cell.add("diff", Rect(7000, 0, 7500, 1000))
        cell.add("poly", Rect(7000, -300, 7500, 500), "a")
        self.assertEqual(
            self._problems(block, cell),
            [
                f"{block.name}: channel at (3, 0)-(3.5, 1) um has no gate over it",
                f"{block.name}: channel at (5, 0)-(5.5, 1) um has gates of a and b "
                "over it",
                f"{block.name}: channel at (7, 0)-(7.5, 1) um (a): the poly over it "
                "doesn't cross it one way",
            ],
        )

    def test_diffusion_beside_the_channel(self) -> None:
        block = _transistors(self.pdk, ("MA", "y", "a", "vss", False))
        cell = Cell(block.name)
        cell.add("diff", Rect(600, 0, 1100, 1000))
        cell.add("diff", Rect(1100, 0, 1700, 500), "y")
        cell.add("diff", Rect(1100, 500, 1700, 1000), "z")
        cell.add("poly", Rect(600, -300, 1100, 1300), "a")
        self.assertEqual(
            self._problems(block, cell)[0],
            f"{block.name}: channel at (0.6, 0)-(1.1, 1) um (a): no diffusion on its "
            "left",
        )
        cell = Cell(block.name)
        cell.add("diff", Rect(0, 0, 600, 1000), "vss")
        cell.add("diff", Rect(600, 0, 1100, 1000))
        cell.add("diff", Rect(1100, 0, 1700, 500), "y")
        cell.add("diff", Rect(1100, 500, 1700, 1000), "z")
        cell.add("poly", Rect(600, -300, 1100, 1300), "a")
        self.assertEqual(
            self._problems(block, cell)[0],
            f"{block.name}: channel at (0.6, 0)-(1.1, 1) um (a): diffusion of y and z "
            "on its right",
        )

    def test_fingers_missing(self) -> None:
        core = self.pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "MA", core.nmos(w=2000, l=500, fingers=2), d="y", g="a", s="vss", b="vss"
        )
        block = fragment(netlist, "shapes")
        cell = Cell(block.name)
        _along_y(cell, 0, "vss", "a", "y")
        self.assertEqual(
            self._problems(block, cell),
            [f"{block.name}: MA has 2 fingers in the schematic but 1 in the cell"],
        )


# --- Blocks placed mirrored and turned --------------------------------------


class RecordTest(unittest.TestCase):
    """Cells that record their fingers, as their rows drew them
    (`Cell.fingers`), read through this module: each way that a record is
    wrong is the crate's to test (devices/fingers_tests.rs)."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.rules = self.pdk.descriptor.layout

    def _drawn(self) -> tuple[Block, Cell]:
        """MA and MB in parallel, and beside them a core and a thick-oxide
        dummy of one size on vss, each recorded."""
        block = _transistors(
            self.pdk, ("MA", "y", "a", "vss", False), ("MB", "y", "a", "vss", False)
        )
        core = block.module.netlist.devices[0].mosfet
        (thick,) = (
            c for c in self.pdk.descriptor.device_classes if c.name == "thick_oxide"
        )
        markers = {c.device_class: c.markers for c in self.rules.mos_classes}
        cell = Cell(block.name)
        for x, device, device_class in (
            (0, "MB", "core"),
            (3000, "MA", "core"),
            (6000, "", "thick_oxide"),
            (9000, "", "core"),
        ):
            nets = ("vss", "a", "y") if device else ("vss", "vss", "vss")
            _along_y(cell, x, *nets)
            for layer in ("nplus", *markers[device_class]):
                cell.add(layer, Rect(x - 200, -400, x + 1900, 1400))
            cell.fingers.append(
                DeviceRectRecord(device, Rect(x + 600, 0, x + 1100, 1000))
            )
        for name, device_class, model in (
            ("dummy1", "core", core.cell),
            ("dummy2", "thick_oxide", thick.nmos.cell),
        ):
            dummy = circuit_pb2.Device(name=name)
            dummy.mosfet.CopyFrom(core)
            dummy.mosfet.MergeFrom(
                circuit_pb2.Mosfet(
                    d="vss", g="vss", s="vss", device_class=device_class, cell=model
                )
            )
            cell.dummy(dummy)
        return block, cell

    def test_parallel_devices_and_dummies_of_two_classes(self) -> None:
        """MA from MB by the record, which stands them right to left, and
        the dummies by the marker over each."""
        block, cell = self._drawn()
        cell.freeze()
        found = fingers_lib.fingers(cell, block.package, self.rules)
        self.assertEqual(
            [(f.device, f.channel.x0) for f in found],
            [("MB", 600), ("MA", 3600), ("dummy2", 6600), ("dummy1", 9600)],
        )

    def test_a_placed_cells_record_stands_where_it_is_placed(self) -> None:
        """The cell placed mirrored and turned a quarter: each finger where
        its placement puts it, of the device that the record gives there."""
        block, cell = self._drawn()
        cell.freeze()
        netlist = Netlist()
        netlist.add("X1", block, a="a", vss="vss", y="y")
        parent = fragment(netlist, "parent")
        top = Cell(parent.name)
        turn = Transform(5000, 7000, rotation=90, mirror=True)
        top.place("X1", cell).transform = turn
        top.freeze()
        found = fingers_lib.fingers(top, parent.package, self.rules)
        self.assertEqual(
            {(f.name, f.channel) for f in found if not f.dummy},
            {
                ("X1/MB", turn.rect(Rect(600, 0, 1100, 1000))),
                ("X1/MA", turn.rect(Rect(3600, 0, 4100, 1000))),
            },
        )

    def test_a_wrong_record_is_a_finger_error(self) -> None:
        block, cell = self._drawn()
        cell.fingers[2] = DeviceRectRecord("MA", cell.fingers[2].rect)
        cell.freeze()
        with self.assertRaises(FingerError) as raised:
            fingers_lib.fingers(cell, block.package, self.rules)
        self.assertIn(
            f"channel at {cell.fingers[2].rect} (gate vss, between vss and vss) is "
            "recorded as a finger of MA, whose gate is a, between vss and y",
            raised.exception.problems[0],
        )


@schematic_script
def stage(p: NoParameters, pdk: Pdk) -> str:
    """An inverter whose NMOS has two fingers, a source on each side."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = 2000, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = 2000, l = {length}, fingers = 2)
    """


def _stage_cell(pdk: Pdk) -> Cell:
    """The stage's rows placed, MP above MN between their taps, and nothing
    routed, which fingers don't need (testdata/fingers_stage.stk, placed
    through Rust): the cell, frozen."""
    block = stage(NoParameters(), pdk)
    placed = placed_rows_testing.stick_placed(
        block,
        pdk,
        label="//ledare/layout:fingers_stage",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        path=_TESTDATA / "fingers_stage.stk",
        name="fingers_stage.stk",
    )
    return placed_rows_testing.cell_of_placed(block, placed)


# Each instance's orientation: its rotation, and whether it is mirrored.
_ORIENTATIONS = {
    "X1": (0, False),
    "X2": (0, True),
    "X3": (90, False),
    "X4": (180, False),
    "X5": (270, True),
}


# The stage five times, which `_placed` places turned.
stages = schematic_script(
    "stages",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    for name in ("X1", "X2", "X3", "X4", "X5"):
        instance(name, child("stage"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
    """,
    children={"stage": stage},
    module=__name__,
)


def _side(finger: Finger, transform: Transform) -> Side | None:
    """The side of `finger`'s channel, transformed, that its source is on."""
    if finger.source is None:
        return None
    c = finger.channel
    x, y = (c.x0 + c.x1) // 2, (c.y0 + c.y1) // 2
    point = {
        "left": (c.x0 - 1, y),
        "right": (c.x1 + 1, y),
        "bottom": (x, c.y0 - 1),
        "top": (x, c.y1 + 1),
    }[finger.source]
    px, py = transform.point(*point)
    moved = transform.rect(c)
    if px < moved.x0:
        return "left"
    if px > moved.x1:
        return "right"
    return "bottom" if py < moved.y0 else "top"


class PlacedTest(unittest.TestCase):
    """Fingers of blocks placed in a cell as they are, mirrored about the x
    axis, and turned by quarters; and beside their parent's shapes."""

    def test_mirrored_and_turned(self) -> None:
        pdk = pdk_testing.load("sky130A")
        block = stages(NoParameters(), pdk)
        child = _stage_cell(pdk)
        own = fingers_lib.fingers(
            child, stage(NoParameters(), pdk).package, pdk.descriptor.layout
        )
        # MN's two fingers share their drain, between their sources.
        mn = sorted((f for f in own if f.device == "MN"), key=lambda f: f.channel.x0)
        self.assertEqual([f.source for f in mn], ["left", "right"])
        cell = Cell(block.name)
        transforms: dict[str, Transform] = {}
        for k, (name, (rotation, mirror)) in enumerate(_ORIENTATIONS.items()):
            instance = cell.place(name, child).orient(rotation, mirror)
            instance.move(k * 20000, 0)
            transforms[name] = instance.transform
        cell.freeze()
        found = fingers_lib.fingers(cell, block.package, pdk.descriptor.layout)
        for name, transform in transforms.items():
            with self.subTest(instance=name):
                placed = sorted(
                    (f.channel, f.device, f.direction, f.source)
                    for f in found
                    if f.path == name
                )
                turned = transform.rotation in (90, 270)
                expected = sorted(
                    (
                        transform.rect(f.channel),
                        f.device,
                        "x" if turned else "y",
                        _side(f, transform),
                    )
                    for f in own
                )
                self.assertEqual(placed, expected)
        # Turned a quarter, a source on the left is below.
        x3 = {(f.device, f.source) for f in found if f.path == "X3"}
        x1 = {(f.device, f.source) for f in found if f.path == "X1"}
        quarter: dict[Side | None, Side | None] = {"left": "bottom", "right": "top"}
        self.assertEqual(x3, {(device, quarter[side]) for device, side in x1})

    def test_a_parents_diffusion_and_wells(self) -> None:
        """A placed block's fingers are in the diffusion that its parent
        draws beside them, and near the wells of its parent and of the
        parent's other blocks, as well as its own. Each block is MA, as
        `_along_y` draws it, with a well 1.9 um right of its channel; the
        parent places it as X1 and, 8 um to the left, as X2, and draws
        diffusion 0.6 um long on the right of X1's, and a well above it."""
        pdk = pdk_testing.load("gf180mcuD")
        child = _transistors(pdk, ("MA", "y", "a", "vss", False))
        netlist = Netlist()
        for i in (1, 2):
            netlist.add(f"X{i}", child, a=f"a{i}", vss="vss", y=f"y{i}")
        block = fragment(netlist, "parent")
        drawn = Cell(child.name)
        _along_y(drawn, 0, "vss", "a", "y")
        own = Rect(3000, -1000, 5000, 3000)
        drawn.add("nwell", own)
        drawn.freeze()
        cell = Cell(block.name)
        cell.place("X1", drawn)
        cell.place("X2", drawn).move(-8000, 0)
        cell.add("diff", Rect(1700, 0, 2300, 1000), "n")
        above = Rect(0, 5000, 2000, 7000)
        cell.add("nwell", above)
        cell.freeze()
        found = {
            f.name: f
            for f in fingers_lib.fingers(cell, block.package, pdk.descriptor.layout)
        }
        x1, x2 = found["X1/MA"], found["X2/MA"]
        self.assertEqual(
            (x1.diffusion, x1.sa, x1.sb), (Rect(0, 0, 2300, 1000), 600, 1200)
        )
        self.assertEqual(
            (x2.diffusion, x2.sa, x2.sb), (Rect(-8000, 0, -6300, 1000), 600, 600)
        )
        # X1's own well's left edge first, 1.9 um away; X2's well's right
        # edge 3.6 um away; the parent's well's lower edge 4 um away.
        # The outline of the three wells, which stand apart: each one's four
        # sides, as the crate `fingers`' `edges` gives them (fingers_tests.rs).
        neighbours = own.moved(-8000, 0)
        self.assertEqual(
            set(x1.wells),
            {
                side
                for r in (own, neighbours, above)
                for side in (
                    Edge(r.x0, r.y0, r.x0, r.y1),
                    Edge(r.x1, r.y0, r.x1, r.y1),
                    Edge(r.x0, r.y0, r.x1, r.y0),
                    Edge(r.x0, r.y1, r.x1, r.y1),
                )
            },
        )
        self.assertEqual(len(x1.wells), 12)
        self.assertEqual(
            [x1.wells[0], x1.wells[3], x1.wells[6]],
            [
                Edge(3000, -1000, 3000, 3000),
                Edge(-3000, -1000, -3000, 3000),
                Edge(0, 5000, 2000, 5000),
            ],
        )
        self.assertEqual(x1.well, "out")
        # Each's source and drain enter its own cell's diffusion, by their
        # indices among the parent's shapes flat: the parent's two, then
        # X1's five and X2's.
        self.assertEqual((x1.source_diffusion, x1.drain_diffusion), (2, 4))
        self.assertEqual((x2.source_diffusion, x2.drain_diffusion), (7, 9))


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class BoundaryTest(unittest.TestCase):
    def test_they_take_exactly_the_types_that_they_state(self) -> None:
        """A Cell, a Package and a LayoutRules, as protobuf's serializer
        writes them, each refused otherwise with the error that names it, never read another
        way, nor printed, as its `__repr__` could raise in the TypeError's
        place."""
        cell = Cell("empty")
        cell.freeze()
        package = circuit_pb2.Package(top="empty")
        package.modules.add(name="empty")
        rules = pdk_pb2.LayoutRules()
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "cell must be a Cell, not Unprintable",
                lambda: fingers_lib.fingers(cast(Any, Unprintable()), package, rules),
            ),
            (
                TypeError,
                "package must be a Package, not Module",
                lambda: fingers_lib.fingers(cell, cast(Any, package.modules[0]), rules),
            ),
            (
                ValueError,
                "package's bytes don't decode and encode back to themselves",
                lambda: fingers_lib.fingers(
                    cell,
                    circuit_pb2.Package.FromString(bytes.fromhex("a0068100")),
                    rules,
                ),
            ),
            (
                ValueError,
                "package's bytes don't decode and encode back to themselves",
                lambda: fingers_lib.fingers(
                    cell, circuit_pb2.Package.FromString(bytes.fromhex("0801")), rules
                ),
            ),
            (
                TypeError,
                "rules must be a LayoutRules, not Package",
                lambda: fingers_lib.fingers(cell, package, cast(Any, package)),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        self.assertEqual(fingers_lib.fingers(cell, package, rules), [])

    def test_a_name_that_no_check_reads_refuses_nothing(self) -> None:
        """A net that the recognition doesn't read, on a layer of none of
        its shapes, may hold what UTF-8 doesn't, as Python's str may: the
        finger is found as the Python found it."""
        pdk = pdk_testing.load("gf180mcuD")
        core = pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "M1", core.nmos(w=1000, l=core.min_length_nm), d="d", g="g", s="s", b="s"
        )
        block = netlist.build("one", [inout("d"), inout("g"), inout("s")])
        (module,) = block.package.modules
        cell = Cell(module.name)
        length = core.min_length_nm
        cell.add("diff", Rect(0, 0, length, 1000), "")
        cell.add("poly", Rect(0, -200, length, 1200), "g")
        cell.add("diff", Rect(-500, 0, 0, 1000), "s")
        cell.add("diff", Rect(length, 0, length + 500, 1000), "d")
        cell.add("m1", Rect(0, 2000, 500, 2500), "unused\ud800net")
        cell.freeze()
        (finger,) = fingers_lib.fingers(cell, block.package, pdk.descriptor.layout)
        self.assertEqual((finger.device, finger.source), ("M1", "left"))


if __name__ == "__main__":
    unittest.main()
