# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows' rule of which shared regions a row draws without a contact
(step 4 of proposals/done/uncontacted_stacks.md, "Which regions"), case by case
on each PDK, the rows placed as `Layout.place_rows` places them through the
placement's request, which carries the block's module (rows/uncontacted.rs):
a series node of two transistors drawn without a contact, shorter than a
contacted region, with no contact, strap or terminal on it; each case that
keeps its contact, a port, a third terminal (a gate, a bulk, a resistor's
end, an instance's port), a device of two fingers and one of a multiplier of
two, `/`, `~` at two widths, `.`, a mirrored row's axis, a region whose
image doesn't qualify and an image whose region doesn't (rule 6), one
wider than sky130A's widest without a contact (rule 7), a PMOS pair's node
that an outer ring's tap rows take, in the pair's frame and in the frame
beside it (rule 2), and a matched pair in series (rule 8); and those drawn
without one, `~` at one width, a row's end dummies beside the region, a
chain of three, two stacks side by side written per finger, and two stacks
matched member by member, whose `.` on one keeps both contacts (rule 8). A `.` draws the row's shapes and contacts as a
descriptor without the figure draws them, every region contacted, as the
rows drew before the rule; the plan records the mark."""

from __future__ import annotations

import unittest
from collections.abc import Collection, Mapping, Sequence

from ledare.circuit import circuit_pb2
from ledare.layout.geometry import Rect
from ledare.layout.rows import native, testing
from ledare.layout.rows.declarations import Taps, row, tap
from ledare.layout.rows.native import Native
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import Netlist

PDKS = ("gf180mcuD", "sky130A")

# A transistor of the tests': its name, drain, gate and source, on the bulk
# vss, then its fingers' width in nm, its fingers and its multiplier.
Spec = tuple[str, str, str, str, int, int, int]


def _devices(tech: Tech, *specs: Spec) -> dict[str, circuit_pb2.Mosfet]:
    """Core NMOS of the least length, as layouts get them."""
    core = tech.pdk.device_class("core")
    netlist = Netlist()
    for name, d, g, s, width, fingers, m in specs:
        mosfet = core.nmos(
            w=width * fingers, l=core.min_length_nm, fingers=fingers, multiplier=m
        )
        netlist.add(name, mosfet, d=d, g=g, s=s, b="vss")
    return testing.devices(netlist)


def _series(
    tech: Tech, width: int = 1000, wide: int = 0
) -> dict[str, circuit_pb2.Mosfet]:
    """MNA from vss to x, gated by a, and MNB from x to y, gated by b, its
    fingers `wide` nm wide where that is given."""
    return _devices(
        tech,
        ("MNA", "x", "a", "vss", width, 1, 1),
        ("MNB", "y", "b", "x", wide or width, 1, 1),
    )


def _pmos_series(tech: Tech, *more: Spec) -> dict[str, circuit_pb2.Mosfet]:
    """MPA from vdd to x, gated by a, and MPB from x to y, gated by b, and
    `more` beside them, core PMOS of the least length on the bulk vdd."""
    core = tech.pdk.device_class("core")
    netlist = Netlist()
    specs = (("MPA", "x", "a", "vdd", 1000, 1, 1), ("MPB", "y", "b", "x", 1000, 1, 1))
    for name, d, g, s, width, fingers, m in (*specs, *more):
        mosfet = core.pmos(
            w=width * fingers, l=core.min_length_nm, fingers=fingers, multiplier=m
        )
        netlist.add(name, mosfet, d=d, g=g, s=s, b="vdd")
    return testing.devices(netlist)


def _placed(
    tech: Tech,
    pattern: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    *,
    ports: Collection[str] = (),
    dummies: int = 0,
    resistors: Mapping[str, circuit_pb2.PdkResistor] | None = None,
    instances: Sequence[circuit_pb2.Instance] = (),
) -> native.NativeRows:
    """The row `pattern`, named nmos, turned up, with `dummies`, above a tap
    row of vss, placed of a module of `devices`, `resistors` and
    `instances`, its ports `ports`."""
    rows: tuple[Native, ...] = (
        row(pattern, name="nmos", sd="up", dummies=dummies),
        tap("vss", name="ground"),
    )
    return testing.place(
        tech,
        rows,
        devices,
        resistors=resistors or {},
        instances=instances,
        ports=ports,
    )


def _uncontacted(placed: native.NativeRows) -> list[tuple[str, tuple[int, ...]]]:
    """Each row of transistors' joins whose regions it draws without a
    contact, by its name, of those that draw any."""
    return [
        (r.name, tuple(r.plan.uncontacted))
        for r in placed.rows
        if r.plan is not None and r.plan.uncontacted
    ]


def _regions(placed: native.NativeRows, net: str) -> list[Rect]:
    return [s.rect for s in placed.shapes if s.layer == "diff" and s.net == net]


def _contacted(placed: native.NativeRows, net: str) -> bool:
    """Whether `net`'s diffusion holds a contact, or a row a contact of it."""
    cuts = [s.rect for s in placed.shapes if s.layer == "contact"]
    held = any(c.overlaps(r) for r in _regions(placed, net) for c in cuts)
    named = any(c.shape.net == net for r in placed.rows for c in r.contacts)
    return held or named


def _without_figure(name: str) -> Tech:
    """PDK `name`'s rules with no length of a region without a contact,
    which draw every region contacted."""

    def cleared(descriptor: pdk_pb2.Pdk) -> None:
        descriptor.source_drain.ClearField("uncontacted_nm")

    return testing.varied(name, change=cleared)


class UncontactedRuleTest(unittest.TestCase):
    def test_a_series_pair_s_node_is_drawn_without_a_contact(self) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            with self.subTest(pdk=name):
                placed = _placed(tech, "MNA MNB", _series(tech))
                self.assertEqual(_uncontacted(placed), [("nmos", (0,))])
                self.assertFalse(_contacted(placed, "x"))
                figures = tech.pdk.descriptor.source_drain
                (region,) = _regions(placed, "x")
                self.assertGreaterEqual(region.width, figures.uncontacted_nm)
                self.assertLess(region.width, figures.shared_nm)
                # Nothing but its diffusion on x.
                self.assertEqual(
                    [s for s in placed.shapes if s.net == "x" and s.layer != "diff"], []
                )

    def test_a_port_keeps_its_contact(self) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            with self.subTest(pdk=name):
                placed = _placed(tech, "MNA MNB", _series(tech), ports=("x",))
                self.assertEqual(_uncontacted(placed), [])
                self.assertTrue(_contacted(placed, "x"))

    def test_a_third_terminal_keeps_the_contact(self) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            gate = _devices(tech, ("MG", "vss", "x", "vss", 1000, 1, 1))
            bulk = _devices(tech, ("MW", "vss", "a", "vss", 1000, 1, 1))
            bulk["MW"].b = "x"
            resistor = circuit_pb2.PdkResistor(
                a="x", b="y", body="vss", cell="r", multiplier=1
            )
            pin = circuit_pb2.Instance(
                name="X1",
                module="child",
                connections=[circuit_pb2.Connection(port="p", net="x")],
            )
            cases: dict[str, dict[str, object]] = {
                "a gate": {"devices": {**_series(tech), **gate}},
                "a bulk": {"devices": {**_series(tech), **bulk}},
                "a resistor's end": {"resistors": {"R1": resistor}},
                "an instance's port": {"instances": [pin]},
            }
            for what, given in cases.items():
                with self.subTest(pdk=name, third=what):
                    devices = given.get("devices", _series(tech))
                    assert isinstance(devices, dict)
                    resistors = given.get("resistors", {})
                    assert isinstance(resistors, dict)
                    instances = given.get("instances", [])
                    assert isinstance(instances, list)
                    placed = _placed(
                        tech,
                        "MNA MNB",
                        devices,
                        resistors=resistors,
                        instances=instances,
                    )
                    self.assertEqual(_uncontacted(placed), [])
                    self.assertTrue(_contacted(placed, "x"))

    def test_a_device_of_more_than_one_gate_keeps_its_contacts(self) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            for fingers, m in ((2, 1), (1, 2)):
                with self.subTest(pdk=name, fingers=fingers, m=m):
                    devices = _devices(
                        tech,
                        ("MNA", "x", "a", "vss", 1000, fingers, m),
                        ("MNB", "y", "b", "x", 1000, 1, 1),
                    )
                    placed = _placed(tech, "MNA MNB", devices)
                    self.assertEqual(_uncontacted(placed), [])
                    self.assertTrue(_contacted(placed, "x"))

    def test_the_marks(self) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            narrow, wide = _series(tech), _series(tech, wide=2000)
            cases = (
                ("MNA / MNB", narrow, []),
                ("MNA ~ MNB", narrow, [("nmos", (0,))]),
                ("MNA ~ MNB", wide, []),
                ("MNA . MNB", narrow, []),
                ("MNA . MNB", wide, []),
            )
            for pattern, devices, expected in cases:
                with self.subTest(pdk=name, pattern=pattern, wide=devices is wide):
                    placed = _placed(tech, pattern, devices)
                    self.assertEqual(_uncontacted(placed), expected)
                    self.assertEqual(_contacted(placed, "x"), not expected)
            # A `.` on a region that keeps its contact anyway, a port's, is
            # accepted, as it says what is drawn.
            with self.subTest(pdk=name, pattern="MNA . MNB", port=True):
                placed = _placed(tech, "MNA . MNB", narrow, ports=("x",))
                self.assertEqual(_uncontacted(placed), [])
                self.assertTrue(_contacted(placed, "x"))

    def test_a_kept_contact_draws_the_row_as_before_the_rule(self) -> None:
        for name in PDKS:
            tech, without = testing.tech(name), _without_figure(name)
            with self.subTest(pdk=name):
                marked = _placed(tech, "MNA . MNB", _series(tech))
                before = _placed(without, "MNA MNB", _series(without))
                self.assertEqual(_uncontacted(before), [])
                self.assertEqual(
                    sorted(marked.shapes, key=repr), sorted(before.shapes, key=repr)
                )
                self.assertEqual(
                    [r.contacts for r in marked.rows], [r.contacts for r in before.rows]
                )
                # The plan records the mark, as the cell's record holds it.
                plan = marked.rows[0].plan
                assert plan is not None
                self.assertEqual(tuple(plan.marks), (".",))

    def test_dummies_beside_the_row_s_ends_leave_its_node_without_a_contact(
        self,
    ) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            with self.subTest(pdk=name):
                placed = _placed(tech, "MNA MNB", _series(tech), dummies=1)
                self.assertEqual(_uncontacted(placed), [("nmos", (0,))])
                self.assertFalse(_contacted(placed, "x"))
                self.assertTrue(_contacted(placed, "vss"))
                self.assertTrue(_contacted(placed, "y"))

    def test_a_chain_of_three_and_two_stacks_side_by_side(self) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            chain = _devices(
                tech,
                ("MNA", "x", "a", "vss", 1000, 1, 1),
                ("MNB", "z", "b", "x", 1000, 1, 1),
                ("MNC", "y", "c", "z", 1000, 1, 1),
            )
            stacks = _devices(
                tech,
                ("MNA0", "xa", "a", "vss", 1000, 1, 1),
                ("MNB0", "y", "b", "xa", 1000, 1, 1),
                ("MNA1", "xb", "a", "vss", 1000, 1, 1),
                ("MNB1", "y", "b", "xb", 1000, 1, 1),
            )
            with self.subTest(pdk=name):
                placed = _placed(tech, "MNA MNB MNC", chain)
                self.assertEqual(_uncontacted(placed), [("nmos", (0, 1))])
                self.assertFalse(_contacted(placed, "x"))
                self.assertFalse(_contacted(placed, "z"))
                # y, of the two MNBs' drains alone, a port of the block's, as
                # uncontacted.py's `stacks` has it; else a series node too.
                placed = _placed(tech, "MNA0 MNB0 MNB1 MNA1", stacks)
                self.assertEqual(_uncontacted(placed), [("nmos", (0, 1, 2))])
                placed = _placed(tech, "MNA0 MNB0 MNB1 MNA1", stacks, ports=("y",))
                self.assertEqual(_uncontacted(placed), [("nmos", (0, 2))])
                self.assertFalse(_contacted(placed, "xa"))
                self.assertFalse(_contacted(placed, "xb"))
                self.assertTrue(_contacted(placed, "y"))

    def test_a_mirrored_row_s_regions_and_its_axis(self) -> None:
        for name in PDKS:
            tech = testing.tech(name)
            specs: tuple[Spec, ...] = (
                ("MIL", "xl", "inp", "tail", 1000, 1, 1),
                ("MCL", "outl", "casc", "xl", 1000, 1, 1),
                ("MIR", "xr", "inn", "tail", 1000, 1, 1),
                ("MCR", "outr", "casc", "xr", 1000, 1, 1),
            )
            stacks = _devices(tech, *specs)
            with self.subTest(pdk=name):
                placed = _placed(tech, "MCL MIL | MIR MCR", stacks)
                self.assertEqual(_uncontacted(placed), [("nmos", (0,))])
                self.assertFalse(_contacted(placed, "xl"))
                self.assertFalse(_contacted(placed, "xr"))
                # tail, on MIL's and MIR's sources alone, at the axis.
                self.assertTrue(_contacted(placed, "tail"))
                (xl,) = _regions(placed, "xl")
                (xr,) = _regions(placed, "xr")
                self.assertEqual((xl.x0, xl.x1), (-xr.x1, -xr.x0))
                # A gate on one side's node alone, xl or xr: only the other
                # side's region qualifies, so both keep their contacts (rule
                # 6). With the gate on xr, the left half's region qualifies,
                # so only the images' check keeps it.
                for gated in ("xl", "xr"):
                    with self.subTest(gate=gated):
                        gate = ("MG", "vss", gated, "vss", 1000, 1, 1)
                        placed = _placed(
                            tech, "MCL MIL | MIR MCR", _devices(tech, *specs, gate)
                        )
                        self.assertEqual(_uncontacted(placed), [])
                        self.assertTrue(_contacted(placed, "xl"))
                        self.assertTrue(_contacted(placed, "xr"))

    def test_a_tap_row_on_the_node_keeps_its_contact(self) -> None:
        # The PMOS pair inside a ring of vdd and an outer ring of x, the
        # substrate's: the outer ring's tap rows are a third thing on x,
        # which the module doesn't hold (rule 2), so x keeps its contact,
        # in the pair's frame and in the frame beside it, as the request's
        # tap rows are every frame's. PMOS on both PDKs, as sky130A allows
        # no ring of an n-well around the substrate's.
        top = (
            Taps("x", name="otop", ring="otop", around="ringtop"),
            Taps("vdd", name="ringtop", ring="ringtop"),
        )
        bottom = (
            Taps("vdd", name="bottom", ring="ringtop"),
            Taps("x", name="obot", ring="otop", around="ringtop"),
        )
        pair = row("MPA MPB", name="pmos", sd="up")
        for name in PDKS:
            tech = testing.tech(name)
            with self.subTest(pdk=name):
                devices = _pmos_series(tech)
                placed = testing.place(tech, (pair, tap("vdd", name="taps")), devices)
                self.assertEqual(_uncontacted(placed), [("pmos", (0,))])
                placed = testing.place(tech, (*top, pair, *bottom), devices)
                self.assertEqual(_uncontacted(placed), [])
                self.assertTrue(_contacted(placed, "x"))
                beside = _pmos_series(tech, ("MPC", "d", "g", "vdd", 1000, 1, 1))
                frames = (
                    native.frame("left", pair, tap("vdd", name="taps")),
                    native.frame(
                        "right", *top, row("MPC", name="other", sd="up"), *bottom
                    ),
                )
                placed = testing.place_frames(tech, frames, beside, align="top")
                self.assertEqual(_uncontacted(placed), [])
                self.assertTrue(_contacted(placed, "x"))

    def test_a_matched_group_keeps_its_members_contacted_alike(self) -> None:
        # Rule 8, through the request, whose module states the groups.
        rows = lambda pattern: (  # noqa: E731
            row(pattern, name="nmos", sd="up"),
            tap("vss", name="ground"),
        )
        for name in PDKS:
            tech = testing.tech(name)
            with self.subTest(pdk=name):
                # The series pair matched: x keeps its contact.
                placed = testing.place(
                    tech, rows("MNA MNB"), _series(tech), groups=[("MNA", "MNB")]
                )
                self.assertEqual(_uncontacted(placed), [])
                self.assertTrue(_contacted(placed, "x"))
                # Two stacks matched member by member: both nodes without
                # one, alike; a `.` on one keeps its partner's too.
                stacks = _devices(
                    tech,
                    ("MNA0", "xa", "a", "vss", 1000, 1, 1),
                    ("MNB0", "y", "b", "xa", 1000, 1, 1),
                    ("MNA1", "xb", "a", "vss", 1000, 1, 1),
                    ("MNB1", "y", "b", "xb", 1000, 1, 1),
                )
                groups = [("MNA0", "MNA1"), ("MNB0", "MNB1")]
                placed = testing.place(
                    tech,
                    rows("MNA0 MNB0 MNB1 MNA1"),
                    stacks,
                    ports=("y",),
                    groups=groups,
                )
                self.assertEqual(_uncontacted(placed), [("nmos", (0, 2))])
                placed = testing.place(
                    tech,
                    rows("MNA0 . MNB0 MNB1 MNA1"),
                    stacks,
                    ports=("y",),
                    groups=groups,
                )
                self.assertEqual(_uncontacted(placed), [])
                self.assertTrue(_contacted(placed, "xa"))
                self.assertTrue(_contacted(placed, "xb"))

    def test_a_region_wider_than_sky130a_publishes_keeps_its_contact(self) -> None:
        # sky130A's licon.12, 5.7 um; gf180mcuD publishes none. At Magic's
        # 15 um from a tap, which a row of fingers so wide needs on sky130A
        # (`fixture_pdk`), as the tap distance isn't the test's subject.
        for name, width, expected in (
            ("sky130A", 5700, [("nmos", (0,))]),
            ("sky130A", 5710, []),
            ("gf180mcuD", 6000, [("nmos", (0,))]),
        ):
            tech = Tech(fixture_pdk(name))
            with self.subTest(pdk=name, width=width):
                placed = _placed(tech, "MNA MNB", _series(tech, width))
                self.assertEqual(_uncontacted(placed), expected)
                self.assertEqual(_contacted(placed, "x"), not expected)


if __name__ == "__main__":
    unittest.main()
