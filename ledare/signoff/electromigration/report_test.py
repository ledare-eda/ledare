"""Tests report.py: what fails a report by what a target lists, a
child's shortfalls, by its target and by what it lists, the report in
words, and the arguments that list shortfalls and a parent's
children's."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Mapping
from pathlib import Path

from ledare import exceptions_pb2, listing, units
from ledare.child import Child
from ledare.signoff import verification_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.check import measure_target
from ledare.signoff.electromigration.report import (
    Known,
    _describe,
    as_taken,
    judge,
    judged_of,
    known_children,
    known_problems,
    known_wires,
    mark_inner,
    summary,
    wires_of,
)
from ledare.signoff.electromigration.testing import (
    GF180,
    MA,
    TECH,
    TT,
    chain,
    drawn_inverter,
    inverter,
    inverter_spec,
    through_inverter,
)
from ledare.signoff.pool_readings import children_of, of_spec


def _measured(milliamperes: float) -> verification_pb2.ElectromigrationReport:
    """The check's report of the inverter's layout, `milliamperes`
    through it at every condition of its use, its program run as a sweep
    runs it (check.py's `measure_target`)."""
    cell, package = drawn_inverter()
    readings = of_spec(
        inverter_spec(),
        "//t:inverter",
        "gf180mcuD",
        "electromigration",
        currents=lambda spec, conditions: {
            At("midway", c.describe()): through_inverter(milliamperes * MA)
            for c in conditions
        },
    )
    return measure_target(cell, package, TECH, readings, "//t:inverter")


def _wire(**fields: object) -> verification_pb2.WireCurrent:
    """A wire over its limit, m1 0.4 um wide at 1.5 mA per um, at the
    typical condition, but for `fields`."""
    wire = verification_pb2.WireCurrent(
        value_ma=1.5,
        limit_ma=1.0,
        ratio=1.5,
        figure="average",
        width_um=0.4,
        x_um=1.0,
        y_um=2.0,
        state="on",
        condition=TT,
        resistances="typical",
        exit="the pin",
        shapes=["(0, 0)-(10, 0.4) um"],
    )
    for name, value in fields.items():
        if isinstance(value, list):
            getattr(wire, name).extend(value)
        else:
            setattr(wire, name, value)
    return wire


def _mark_children(
    report: verification_pb2.ElectromigrationReport, children: Mapping[str, str]
) -> None:
    """Names, in each wire and cut over its limit that the cell of an
    instance one level down holds, the target of the child placed there, of
    `children`, by instance, as the check's program names it."""
    for net in report.nets:
        for measured in net.layers:
            for wire in measured.over:
                if wire.instance and wire.instance in children:
                    wire.child = children[wire.instance]


class ReportTest(unittest.TestCase):
    """What fails a report, and the arguments that say what may."""

    def test_shortfalls_and_what_lists_them(self) -> None:
        """At 20 mA the supplies' wires fall short: unlisted, each fails;
        listed with the worst ratio accepted, they pass, unless they exceed
        it; and an entry that no longer falls short, or names nothing,
        fails."""
        report = _measured(20)
        self.assertEqual(report.error, "")
        short = sorted(
            (net.net, m.layer, m.worst.ratio)
            for net in report.nets
            for m in net.layers
            if m.over
        )
        self.assertTrue(short)
        for net, layer, ratio in short:
            self.assertGreater(ratio, 1)
        unlisted = known_problems(report, {})
        self.assertEqual(len(unlisted), len(short))
        # Each names its net and layer as known_violations lists them.
        self.assertEqual(
            sorted(
                p.partition(
                    " is over its limit, which known_violations doesn't list on "
                    "gf180mcuD: "
                )[0]
                for p in unlisted
            ),
            sorted(f"{net}: {layer}" for net, layer, _ in short),
        )
        known = {
            (net, layer): Known(ratio * 1.01, "why") for net, layer, ratio in short
        }
        self.assertEqual(known_problems(report, known), [])
        listed = next(
            m for net in report.nets for m in net.layers if (net.net, m.layer) in known
        )
        self.assertEqual(listed.known, "why")
        net, layer, ratio = short[0]
        tight = dict(known) | {(net, layer): Known(ratio * 0.99, "why")}
        (problem,) = known_problems(report, tight)
        self.assertIn(
            f"more than the {ratio * 0.99:g} that known_violations accepts", problem
        )
        # At 0.1 mA, none falls short.
        quiet = _measured(0.1)
        stale = known_problems(quiet, {(net, layer): Known(ratio, "why")})
        self.assertEqual(len(stale), 1)
        self.assertIn("remove it from the list", stale[0])
        missing = known_problems(
            quiet, {("a", "m1"): Known(2.0, "why"), ("vdd", "m5"): Known(2.0, "why")}
        )
        cell, _ = drawn_inverter()
        self.assertEqual(
            missing,
            [
                "known_violations lists a: m1, but a carries no current in "
                f"{cell.name}'s wires",
                "known_violations lists vdd: m5, but vdd has no current on m5",
            ],
        )

    def test_the_judged_figures_are_what_the_judge_reads(self) -> None:
        """A wire that names a place among tied ones gives the judged
        figures apart (`judged_*`), which its known bound and a block's own
        figure are held to, not the named place's own."""
        report = verification_pb2.ElectromigrationReport(cell="c", pdk="gf180mcuD")
        measured = report.nets.add(net="vdd").layers.add(layer="m1")
        named = _wire(value_ma=1.2, limit_ma=1.0, ratio=1.2)
        named.judged_value_ma, named.judged_limit_ma, named.judged_ratio = (
            1.2000003,
            1.0,
            1.2000003,
        )
        measured.worst.CopyFrom(named)
        measured.over.append(named)
        (problem,) = known_problems(report, {("vdd", "m1"): Known(1.2000001, "why")})
        self.assertIn("more than the 1.2 that known_violations accepts", problem)
        self.assertEqual(judged_of(measured.worst), (1.2000003, 1.0, 1.2000003))
        self.assertEqual(judged_of(_wire()), (1.5, 1.0, 1.5))

    def test_a_listed_layer_that_no_source_limits(self) -> None:
        report = verification_pb2.ElectromigrationReport(cell="c")
        layer = report.nets.add(net="a").layers.add(layer="capm")
        layer.worst.CopyFrom(_wire(limit_ma=0, ratio=0))
        self.assertEqual(
            known_problems(report, {("a", "capm"): Known(2.0, "why")}),
            ["known_violations lists a: capm, but no source limits capm"],
        )
        self.assertEqual((layer.known, layer.at_most), ("why", 2))

    def test_the_listed_wires(self) -> None:
        """`--listed` gives the check's extracted exceptions, each a net and
        a layer as the check names them, by the net, which may hold ": ", and
        the layer; another check's is refused."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def write(name: str, message: exceptions_pb2.CheckExceptions) -> str:
                path = root / f"{name}.binpb"
                path.write_bytes(message.SerializeToString())
                return f"{message.check}|{path}"

            valid = write(
                "valid",
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="vss: via1",
                            at_most=2.2,
                            why="a reason, with | in it",
                        ),
                        exceptions_pb2.ExtractedItem(
                            name="X1/a: b: m1",
                            at_most=3,
                            why="why",
                        ),
                    ],
                ),
            )
            self.assertEqual(
                known_wires([valid]),
                {
                    ("vss", "via1"): Known(2.2, "a reason, with | in it"),
                    ("X1/a: b", "m1"): Known(3.0, "why"),
                },
            )
            no_layer = write(
                "no_layer",
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(name="vss", at_most=2.2, why="why")
                    ],
                ),
            )
            with self.assertRaisesRegex(ValueError, "isn't a net and a layer"):
                known_wires([no_layer])
            no_at_most = write(
                "no_at_most",
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[exceptions_pb2.ExtractedItem(name="vss: via1", why="why")],
                ),
            )
            with self.assertRaisesRegex(ValueError, "isn't a net and a layer"):
                known_wires([no_at_most])
            wrong_check = write(
                "wrong_check",
                exceptions_pb2.CheckExceptions(
                    check="matching",
                    items=[
                        exceptions_pb2.ExtractedItem(name="M1/M2: dummies", why="why")
                    ],
                ),
            )
            with self.assertRaisesRegex(ValueError, "names 'matching'"):
                known_wires([wrong_check])

    def test_the_childrens_arguments(self) -> None:
        """`--listed-child` gives what each child's own target lists, by the
        child's target."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            inverter_path = root / "inverter.binpb"
            inverter_path.write_bytes(
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="vdd: m1", at_most=1.5, why="why, with | in it"
                        ),
                        exceptions_pb2.ExtractedItem(
                            name="vss: via1", at_most=2, why="why"
                        ),
                    ],
                ).SerializeToString()
            )
            buffer_path = root / "buffer.binpb"
            buffer_path.write_bytes(
                exceptions_pb2.CheckExceptions(
                    check="electromigration",
                    items=[
                        exceptions_pb2.ExtractedItem(
                            name="y: m2", at_most=3, why="its own"
                        )
                    ],
                ).SerializeToString()
            )
            self.assertEqual(
                known_children(
                    [
                        f"//t:inverter|electromigration|{inverter_path}",
                        f"//t:buffer|electromigration|{buffer_path}",
                    ]
                ),
                {
                    "//t:inverter": {
                        ("vdd", "m1"): Known(1.5, "why, with | in it"),
                        ("vss", "via1"): Known(2.0, "why"),
                    },
                    "//t:buffer": {("y", "m2"): Known(3.0, "its own")},
                },
            )


def _estimated(
    report: verification_pb2.ElectromigrationReport,
    name: str,
    figure: str,
    held: int,
) -> None:
    """Names in `report` an estimate of Ledare's that held `held` layers at
    `figure`, a column ("125 °C") or a layer's ("125 °C: contact")."""
    report.estimated.add(
        hazard="electromigration",
        figure=figure,
        estimate=name,
        phrase="a test's",
        firmness="Ledare's rough estimate",
        estimated="Ledare's roughly estimated",
        basis="another PDK's figure",
        source="another PDK's",
        missing="the PDK gives none",
        held=held,
    )


def _estimated_report() -> verification_pb2.ElectromigrationReport:
    """A report at 125 °C whose `vdd` `m1` the column at 125 °C held at
    0.9 of its limit, Ledare's derating 0.374, and whose `vdd` `contact`
    the contact's figure held at 0.12 of 0.18 mA, one cut over a stricter
    figure of 0.1 mA."""
    report = verification_pb2.ElectromigrationReport(
        cell="c",
        pdk="sky130A",
        temperature_c=125,
        limits_c=125,
        activities=["cycling"],
        declared=["the activity cycling"],
        estimated_derating=0.374,
    )
    net = report.nets.add(net="vdd")
    metal = net.layers.add(layer="m1", estimate="estimated_column")
    metal.worst.CopyFrom(_wire(value_ma=0.9, limit_ma=1.0, ratio=0.9))
    contact = net.layers.add(layer="contact", estimate="estimated_contact")
    contact.worst.CopyFrom(
        _wire(value_ma=0.12, limit_ma=0.18, ratio=0.12 / 0.18, cuts=1)
    )
    _estimated(report, "estimated_column", "125 °C", 1)
    _estimated(report, "estimated_contact", "125 °C: contact", 1)
    return report


def _taken(
    declined: dict[str, str] | None = None,
    figures: dict[str, float] | None = None,
) -> listing.Taken:
    """What a block takes of the estimates: `declined`, and its own
    `figures`, each with a reason."""
    return listing.Taken(
        declined or {},
        {name: "its own" for name in figures or {}},
        {name: {"": value} for name, value in (figures or {}).items()},
    )


class TakenTest(unittest.TestCase):
    """A report as the target takes Ledare's estimates of the limits."""

    def test_as_ledares(self) -> None:
        report = _estimated_report()
        self.assertEqual(as_taken(report, _taken()), [])
        self.assertEqual(judge(report, "//t:c", "", {}), [])

    def test_a_layers_figure_declined_leaves_it_unchecked(self) -> None:
        """Its limit none, with the reason; a listing of it refused."""
        report = _estimated_report()
        self.assertEqual(as_taken(report, _taken({"estimated_contact": "why"})), [])
        contact = report.nets[0].layers[1]
        self.assertEqual(
            contact.declined,
            "Ledare's rough estimate declined, as its BUILD.bazel lists: why",
        )
        self.assertEqual((contact.worst.limit_ma, contact.worst.ratio), (0, 0))
        self.assertEqual(
            known_problems(report, {("vdd", "contact"): Known(2.0, "why")}),
            [
                "known_violations lists vdd: contact, but the target declines "
                "estimated_contact, which alone limits contact"
            ],
        )
        self.assertIn("declined, as its BUILD.bazel lists: why", summary(report))

    def test_a_layers_own_figure_holds_it(self) -> None:
        """A stricter figure puts its worst cut over, which fails unless
        listed; a looser one, under."""
        report = _estimated_report()
        self.assertEqual(
            as_taken(report, _taken(figures={"estimated_contact": 0.1})), []
        )
        contact = report.nets[0].layers[1]
        self.assertEqual(contact.worst.limit_ma, 0.1)
        self.assertAlmostEqual(contact.worst.ratio, 1.2)
        self.assertEqual(len(contact.over), 1)
        self.assertEqual(
            judge(report, "//t:c", "", {}),
            [
                "vdd: contact is over its limit, which known_violations doesn't "
                f"list on sky130A: {_describe(contact.worst, 'contact')}"
            ],
        )
        self.assertEqual(
            judge(report, "//t:c", "", {("vdd", "contact"): Known(1.3, "why")}), []
        )
        looser = _estimated_report()
        looser.nets[0].layers[1].over.add().CopyFrom(_wire(value_ma=0.2, cuts=1))
        as_taken(looser, _taken(figures={"estimated_contact": 0.3}))
        self.assertFalse(looser.nets[0].layers[1].over)
        self.assertAlmostEqual(looser.nets[0].layers[1].worst.ratio, 0.4)

    def test_a_columns_figure_was_the_actions(self) -> None:
        """The column's derating, which the pool's actions took, holds the
        report as it is; its own figure, Ledare's, is refused."""
        report = _estimated_report()
        self.assertEqual(
            as_taken(report, _taken(figures={"estimated_column": 0.5})), []
        )
        self.assertEqual(report.nets[0].layers[0].worst.ratio, 0.9)
        self.assertEqual(
            as_taken(_estimated_report(), _taken(figures={"estimated_column": 0.374})),
            [
                "the target gives estimated_column's own figure, 0.374, on sky130A: "
                "a block overrides an estimate with a figure of its own, or takes it"
            ],
        )
        self.assertEqual(
            as_taken(_estimated_report(), _taken(figures={"estimated_contact": 0.18})),
            [
                "the target gives estimated_contact's own figure, 0.18, on sky130A: "
                "a block overrides an estimate with a figure of its own, or takes it"
            ],
        )

    def test_what_nothing_rests_on_is_refused(self) -> None:
        """A decline or an override of an estimate that held nothing, or
        that the report doesn't name, as where nothing was measured: a
        block whose spec declares no DC state and no activity, or a use
        that a declined column leaves uncovered."""
        report = _estimated_report()
        report.estimated[1].held = 0
        self.assertEqual(
            as_taken(
                report, _taken({"estimated_contact": "why", "estimated_none": "why"})
            ),
            [
                "the target declines estimated_contact on sky130A, but the "
                "electromigration check held nothing in the block to it: remove it",
                "the target declines estimated_none on sky130A, which the "
                "electromigration check didn't hold: remove it",
            ],
        )
        uncovered = verification_pb2.ElectromigrationReport(
            cell="c",
            pdk="sky130A",
            declared=["the activity cycling"],
            error="no source covers sky130A at 125 °C",
        )
        self.assertEqual(
            as_taken(uncovered, _taken({"estimated_column": "why"})),
            [
                "the target declines estimated_column on sky130A, which the "
                "electromigration check didn't hold: remove it"
            ],
        )
        self.assertEqual(
            judge(uncovered, "//t:c", "", {}), ["no source covers sky130A at 125 °C"]
        )
        unchecked = verification_pb2.ElectromigrationReport(
            cell="c",
            pdk="sky130A",
            unchecked="its spec declares no DC state and no activity: why; why",
        )
        self.assertEqual(
            as_taken(
                unchecked,
                _taken({"estimated_column": "why"}, figures={"estimated_contact": 0.2}),
            ),
            [
                "the target declines estimated_column on sky130A, which the "
                "electromigration check didn't hold: remove it",
                "the target overrides estimated_contact on sky130A, which the "
                "electromigration check didn't hold: remove it",
            ],
        )


class WordsTest(unittest.TestCase):
    """A report for people."""

    def test_a_wire_or_a_cut_in_words(self) -> None:
        self.assertEqual(
            _describe(_wire(shapes=["s2", "s3", "s4"]), "m1"),
            "1.5 mA per um, m1 0.4 um wide across (0, 0)-(10, 0.4) um, s2 and 2 "
            f"more, at (1.00, 2.00) um, 1.50 of its limit, 1; on at {TT}, typical "
            "resistances, the pin",
        )
        cuts = verification_pb2.WireCurrent(
            value_ma=0.3,
            limit_ma=0.18,
            ratio=0.3 / 0.18,
            figure="bidirectional",
            cuts=4,
            below="diff",
            x_um=0.5,
            y_um=0.25,
            state="cycling",
            resistances="high",
            exit="the pin",
        )
        self.assertEqual(
            _describe(cuts, "contact"),
            "0.3 mA a cut averaged over the direction with the higher peak, 4 cuts "
            "of contact on diff, at (0.50, 0.25) um, 1.67 of its limit, 0.18; "
            "cycling, high resistances, the pin",
        )
        unlimited = verification_pb2.WireCurrent(
            value_ma=0.02,
            figure="rms",
            cuts=1,
            below="m1",
            state="cycling",
            resistances="low",
            exit="the pin",
        )
        self.assertEqual(
            _describe(unlimited, "via1"),
            "0.02 mA a cut RMS, 1 cut of via1, at (0.00, 0.00) um, which no source "
            "limits; cycling, low resistances, the pin",
        )

    def test_a_reports_summary(self) -> None:
        """Its states and activities, at their conditions; each net's
        current, each layer's worst, how many wires or cuts are over the
        limit, some in children's cells, and what the target lists; and
        what has no way out as drawn."""
        report = verification_pb2.ElectromigrationReport(
            cell="c",
            pdk="gf180mcuD",
            temperature_c=100,
            limits_c=110,
            states=["on"],
            activities=["cycling"],
            conditions="tt, passives tt, 100 °C, vdd 3.3 V",
            error="the first\nthe second",
        )
        net = report.nets.add(net="a", amperes=2 * MA)
        m1 = net.layers.add(layer="m1", known="why", at_most=2)
        m1.worst.CopyFrom(_wire())
        m1.over.extend([_wire(), _wire(inner="//t:child")])
        cut = _wire(cuts=4, below="m1", width_um=0)
        via1 = net.layers.add(layer="via1")
        via1.worst.CopyFrom(cut)
        via1.over.extend([cut, _wire(cuts=1, below="m1")])
        self.assertEqual(
            summary(report).splitlines(),
            [
                "Electromigration of c on gf180mcuD, at a junction of 100 °C, held "
                "to the limits of 110 °C; the DC state on, the activity cycling at "
                "tt, passives tt, 100 °C, vdd 3.3 V",
                "  a: 2 mA at most",
                f"    m1: {_describe(_wire(), 'm1')}; 2 wires over the limit, some in "
                "children's cells whose targets list them too: //t:child; known, "
                "at most 2: why",
                f"    via1: {_describe(cut, 'via1')}; 5 cuts over the limit",
                "  2 wires and 5 cuts over their limits",
                "  Current with no way out as drawn:",
                "    the first",
                "    the second",
            ],
        )

    def test_a_report_unchecked_or_not_measured(self) -> None:
        unchecked = verification_pb2.ElectromigrationReport(
            cell="c", pdk="sky130A", unchecked="no spec yet"
        )
        self.assertEqual(
            summary(unchecked),
            "Electromigration of c on sky130A: unchecked: no spec yet",
        )
        failed = verification_pb2.ElectromigrationReport(
            cell="c", pdk="sky130A", error="no lifetime"
        )
        self.assertEqual(
            summary(failed),
            "Electromigration of c on sky130A: not measured: no lifetime",
        )


class ChildrenTest(unittest.TestCase):
    """A shortfall in a child's cell that the child's own target lists."""

    def test_marked_where_the_childs_target_lists_its_net_and_layer(self) -> None:
        """A wire that a child's cell holds whole, placed at the child's
        parameters, is marked with the child's target where that target
        lists its net, as the child names it, and its layer; not one of the
        parent's own, one on a layer that the child doesn't list, one of an
        instance that isn't a block, or of the child at other
        parameters."""
        stage = Child(
            "stage",
            "//t:inverter",
            f"{inverter.module}:{inverter.name}",
            inverter,
            "",
            units.um(2),
        )
        listed = {("vdd", "m1"): Known(2.0, "why"), ("vss", "m1"): Known(2.0, "why")}
        for parameters, target in ((units.um(2), "//t:inverter"), (units.um(3), "")):
            with self.subTest(parameters=str(parameters)):
                report = verification_pb2.ElectromigrationReport()
                net = report.nets.add(net="vdd")
                m1 = net.layers.add(layer="m1")
                m1.over.extend(
                    [
                        _wire(instance="X1", instance_net="vdd"),
                        _wire(),
                        _wire(instance="X2", instance_net="vss"),
                        _wire(instance="X9", instance_net="vdd"),
                    ]
                )
                m2 = net.layers.add(layer="m2")
                m2.over.append(_wire(instance="X1", instance_net="vdd"))
                child = Child(
                    stage.field,
                    stage.target,
                    stage.reference,
                    stage.generator,
                    stage.path,
                    parameters,
                )
                # The action names the child whose cell holds a wire, as its
                # program does (check.rs's `mark_children`), and the test
                # marks it where the child's target lists it.
                _mark_children(report, children_of(chain(units.um(2), GF180), [child]))
                self.assertEqual(
                    [wire.child for wire in m1.over], [target, "", target, ""]
                )
                self.assertEqual([wire.child for wire in m2.over], [target])
                self.assertEqual([wire.inner for wire in m1.over], [""] * 4)
                mark_inner(report, {stage.target: listed})
                self.assertEqual(
                    [wire.inner for wire in m1.over], [target, "", target, ""]
                )
                self.assertEqual([wire.inner for wire in m2.over], [""])


def _binding_report() -> verification_pb2.ElectromigrationReport:
    """A report of vdd's m1 and m2 over their limits, of a spec that
    declares its DC state, and a licon contact held by an estimate."""
    report = verification_pb2.ElectromigrationReport(
        cell="inv", pdk="gf180mcuD", states=["on"], declared=["on"]
    )
    net = report.nets.add(net="vdd", amperes=1e-3)
    for layer in ("m1", "m2"):
        measured = net.layers.add(layer=layer)
        measured.worst.value_ma, measured.worst.limit_ma = 2.0, 1.0
        measured.worst.ratio = 2.0
        measured.over.add().CopyFrom(measured.worst)
    contact = net.layers.add(layer="contact", estimate="licon")
    contact.worst.value_ma, contact.worst.limit_ma, contact.worst.ratio = 0.5, 1.0, 0.5
    report.estimated.add(estimate="licon", figure="125 °C: contact", held=1)
    return report


class BindingTest(unittest.TestCase):
    """The crate's binding as report.py gives it: what crosses, of exact
    types, and its marks made on the caller's message in the Python's
    order, so that what the message refuses leaves the marks before it."""

    def test_arguments_of_another_type_are_refused(self) -> None:
        class Named(str):
            pass

        report = _binding_report()
        known = {("vdd", "m1"): Known(2.5, "why")}
        for call, words in [
            (lambda: judge(report, Named("//t:inv"), "", known), "is a str, not Named"),
            (
                lambda: judge(report, "//t:inv", "", {("vdd", "m1"): Known(2, "why")}),
                "at_most is a float, not int",
            ),
            (
                lambda: judge(report, "//t:inv", "", {"vdd: m1": Known(2.5, "w")}),  # ty: ignore[invalid-argument-type]
                "not str",
            ),
            (
                lambda: summary(verification_pb2.MatchingReport()),  # ty: ignore[invalid-argument-type]
                "not MatchingReport",
            ),
            (lambda: mark_inner(report, {"//t:c": [("vdd", "m1")]}), "not list"),  # ty: ignore[invalid-argument-type]
        ]:
            with self.assertRaisesRegex(TypeError, words):
                call()
        # What a child lists is read by its keys alone.
        mark_inner(report, {"//t:c": {("vdd", "m1"): Known(2, "its own")}})

    def test_what_base_raised_is_raised_in_its_order(self) -> None:
        # What a child lists of None, as base's `children.get` raised it
        # where a wire is over its limit, and nothing where none is (Sol's
        # review of !1367).
        report = _binding_report()
        with self.assertRaisesRegex(
            AttributeError, "^'NoneType' object has no attribute 'get'$"
        ):
            mark_inner(report, None)  # ty: ignore[invalid-argument-type]
        quiet = _binding_report()
        for measured in quiet.nets[0].layers:
            del measured.over[:]
        mark_inner(quiet, None)  # ty: ignore[invalid-argument-type]

    def test_a_listing_is_refused_before_any_pin(self) -> None:
        # A listing that isn't a net and a layer, refused as base refused
        # it, before an entry's pin of another type, before it or after it,
        # as base read every entry's form and no pin's type (Sol's review
        # and re-check of !1367).
        for entries in [
            {"no layer": listing.Entry("why", 2.0), "x: y": listing.Entry("why", 2)},
            {"x: y": listing.Entry("why", 2), "no layer": listing.Entry("why", 2.0)},
        ]:
            with self.assertRaisesRegex(
                ValueError, "lists no layer, which isn't a net"
            ):
                wires_of(entries)
        with self.assertRaisesRegex(TypeError, "at_most is a float, not int"):
            wires_of({"x: y": listing.Entry("why", 2)})

    def test_a_figure_that_isnt_a_float_is_refused(self) -> None:
        # The target's own figure of an int, which base applied: refused, as
        # the listing's parsed figures are floats.
        taken = listing.Taken({}, {"licon": "its own"}, {"licon": {"": 1}})
        with self.assertRaisesRegex(TypeError, "a figure is a float, not int"):
            as_taken(_binding_report(), taken)

    def test_a_refused_mark_leaves_those_before_it(self) -> None:
        # Two listed layers in their order, the second's why a lone
        # surrogate, which the message refuses where it is marked: the
        # first marked, as the Python's verdict left it.
        report = _binding_report()
        known = {
            ("vdd", "m2"): Known(2.5, "\ud800"),
            ("vdd", "m1"): Known(2.5, "first"),
        }
        with self.assertRaises(ValueError):
            known_problems(report, known)
        m1, m2, _ = report.nets[0].layers
        self.assertEqual((m1.known, m1.at_most), ("first", 2.5))
        self.assertEqual((m2.known, m2.at_most), ("", 0.0))

    def test_a_declined_layer_is_marked_unlimited(self) -> None:
        report = _binding_report()
        contact = report.nets[0].layers[2]
        contact.over.add().CopyFrom(contact.worst)
        contact.over[0].judged_value_ma = 0.5
        report.estimated[0].firmness = "ledare's rough estimate"
        as_taken(report, listing.Taken({"licon": "its own"}, {}, {}))
        self.assertEqual(
            contact.declined,
            "Ledare's rough estimate declined, as its BUILD.bazel lists: its own",
        )
        self.assertEqual(len(contact.over), 0)
        self.assertEqual((contact.worst.limit_ma, contact.worst.ratio), (0.0, 0.0))

    def test_a_figure_of_zero_raises_after_the_worsts_limit(self) -> None:
        # The target's own figure 0 of a layer whose worst is no more than
        # it: its worst's limit set, then the ratio's ZeroDivisionError, as
        # `_hold` raised; of one whose worst is more, copied first, the
        # copy's, before any mark.
        taken = listing.Taken({}, {"licon": "its own"}, {"licon": {"": 0.0}})
        for value, limit in [(0.0, 0.0), (0.5, 1.0)]:
            report = _binding_report()
            contact = report.nets[0].layers[2]
            contact.worst.value_ma = value
            with self.assertRaisesRegex(ZeroDivisionError, "float division by zero"):
                as_taken(report, taken)
            self.assertEqual(
                (contact.worst.limit_ma, contact.worst.ratio), (limit, 0.5)
            )
        held = _binding_report()
        taken = listing.Taken({}, {"licon": "its own"}, {"licon": {"": 0.25}})
        self.assertEqual(as_taken(held, taken), [])
        contact = held.nets[0].layers[2]
        self.assertEqual((contact.worst.limit_ma, contact.worst.ratio), (0.25, 2.0))
        self.assertEqual([w.ratio for w in contact.over], [2.0])


if __name__ == "__main__":
    unittest.main()
