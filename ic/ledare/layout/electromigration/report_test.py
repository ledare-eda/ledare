"""Tests report.py: what fails a report by what a target lists, a
child's shortfalls, by its target and by what it lists, the report in
words, and the arguments that list shortfalls and a parent's
children's."""

from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.child import Child
from ic.ledare.layout import verification_pb2
from ic.ledare.layout.electromigration.check import mark_children
from ic.ledare.layout.electromigration.entering import At
from ic.ledare.layout.electromigration.measure import measure
from ic.ledare.layout.electromigration.report import (
    Known,
    _describe,
    known_children,
    known_problems,
    known_wires,
    mark_inner,
    summary,
)
from ic.ledare.layout.electromigration.testing import (
    GF180,
    MA,
    TECH,
    TT,
    chain,
    drawn_inverter,
    inverter,
    through_inverter,
)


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


class ReportTest(unittest.TestCase):
    """What fails a report, and the arguments that say what may."""

    def test_shortfalls_and_what_lists_them(self) -> None:
        """At 20 mA the supplies' wires fall short: unlisted, each fails;
        listed with the worst ratio accepted, they pass, unless they exceed
        it; and an entry that no longer falls short, or names nothing,
        fails."""
        cell, package = drawn_inverter()
        report, problems = measure(
            cell, package, TECH, 125, {At("on", TT): through_inverter(20 * MA)}
        )
        self.assertEqual(problems, [])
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
        quiet, _ = measure(
            cell, package, TECH, 125, {At("on", TT): through_inverter(0.1 * MA)}
        )
        stale = known_problems(quiet, {(net, layer): Known(ratio, "why")})
        self.assertEqual(len(stale), 1)
        self.assertIn("remove it from the list", stale[0])
        missing = known_problems(
            quiet, {("a", "m1"): Known(2, "why"), ("vdd", "m5"): Known(2, "why")}
        )
        self.assertEqual(
            missing,
            [
                "known_violations lists a: m1, but a carries no current in "
                f"{cell.name}'s wires",
                "known_violations lists vdd: m5, but vdd has no current on m5",
            ],
        )

    def test_a_listed_layer_that_no_source_limits(self) -> None:
        report = verification_pb2.ElectromigrationReport(cell="c")
        layer = report.nets.add(net="a").layers.add(layer="capm")
        layer.worst.CopyFrom(_wire(limit_ma=0, ratio=0))
        self.assertEqual(
            known_problems(report, {("a", "capm"): Known(2, "why")}),
            ["known_violations lists a: capm, but no source limits capm"],
        )
        self.assertEqual((layer.known, layer.at_most), ("why", 2))

    def test_the_listed_wires(self) -> None:
        """`--known` gives the check's entries of known_violations, each a
        net and a layer as the check names them, by the net, which may hold
        ": ", and the layer; another check's is refused."""
        self.assertEqual(
            known_wires(
                [
                    "electromigration|vss: via1|2.2|a reason, with | in it",
                    "electromigration|X1/a: b: m1|3|why",
                ]
            ),
            {
                ("vss", "via1"): Known(2.2, "a reason, with | in it"),
                ("X1/a: b", "m1"): Known(3, "why"),
            },
        )
        with self.assertRaisesRegex(ValueError, "isn't a net and a layer"):
            known_wires(["electromigration|vss|2.2|why"])
        with self.assertRaisesRegex(ValueError, "isn't a net and a layer"):
            known_wires(["electromigration|vss: via1||why"])
        with self.assertRaisesRegex(ValueError, "names 'matching'"):
            known_wires(["matching|M1/M2: dummies||why"])

    def test_the_childrens_arguments(self) -> None:
        """`--known-child` gives what each child's own target lists, by the
        child's target."""
        self.assertEqual(
            known_children(
                [
                    "//t:inverter|electromigration|vdd: m1|1.5|why, with | in it",
                    "//t:inverter|electromigration|vss: via1|2|why",
                    "//t:buffer|electromigration|y: m2|3|its own",
                ]
            ),
            {
                "//t:inverter": {
                    ("vdd", "m1"): Known(1.5, "why, with | in it"),
                    ("vss", "via1"): Known(2, "why"),
                },
                "//t:buffer": {("y", "m2"): Known(3, "its own")},
            },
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
        listed = {("vdd", "m1"): Known(2, "why"), ("vss", "m1"): Known(2, "why")}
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
                # The action names the child whose cell holds a wire, and the
                # test marks it where the child's target lists it.
                mark_children(report, chain(units.um(2), GF180), [child])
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


if __name__ == "__main__":
    unittest.main()
