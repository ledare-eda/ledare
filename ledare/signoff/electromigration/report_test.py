"""Tests report.py's binding of the crate `electromigration_reading`: what
crosses, of exact types, and its marks made on the caller's message in the
Python's order; and report.py's own `judged_of`, which table.py read (the
Rust table reads the crate's). The
crate's verdict and its words are its own tests'
(electromigration_reading_tests.rs), and the reading of the arguments that
list what a target and its children accept the tests' program's
(reading_tests/checks_tests.rs), where this file's other cases moved
(16i-14b); this file goes with the binding."""

from __future__ import annotations

import unittest

from ledare import listing
from ledare.signoff import verification_pb2
from ledare.signoff.electromigration.report import (
    Known,
    as_taken,
    judge,
    judged_of,
    known_problems,
    mark_inner,
    summary,
    wires_of,
)


class JudgedOfTest(unittest.TestCase):
    def test_the_judged_figures_of_a_worst_as_the_judge_left_it(self) -> None:
        """A wire that names a place among tied ones gives the judged
        figures apart (`judged_*`), which `judged_of` reads of the report's
        worst after its judgment; a wire without them, its own."""
        report = verification_pb2.ElectromigrationReport(cell="c", pdk="gf180mcuD")
        measured = report.nets.add(net="vdd").layers.add(layer="m1")
        named = verification_pb2.WireCurrent(
            value_ma=1.2,
            limit_ma=1.0,
            ratio=1.2,
            judged_value_ma=1.2000003,
            judged_limit_ma=1.0,
            judged_ratio=1.2000003,
            width_um=0.4,
            state="on",
        )
        measured.worst.CopyFrom(named)
        measured.over.append(named)
        (problem,) = known_problems(report, {("vdd", "m1"): Known(1.2000001, "why")})
        self.assertIn("more than the 1.2 that known_violations accepts", problem)
        self.assertEqual(judged_of(measured.worst), (1.2000003, 1.0, 1.2000003))
        plain = verification_pb2.WireCurrent(value_ma=1.5, limit_ma=1.0, ratio=1.5)
        self.assertEqual(judged_of(plain), (1.5, 1.0, 1.5))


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

    def test_an_opt_out_marks_the_callers_report_unchecked(self) -> None:
        # The crate's mark, replayed on the caller's message, which the
        # sign-off table and reading.py read as judged.
        report = _binding_report()
        del report.declared[:]
        self.assertEqual(judge(report, "//t:inv", "logic", {}), [])
        self.assertEqual(report.unchecked, "logic")

    def test_a_childs_listing_marks_the_callers_wire_inner(self) -> None:
        report = _binding_report()
        m1 = report.nets[0].layers[0]
        m1.over[0].child, m1.over[0].instance_net = "//t:child", "vdd"
        known = {("vdd", "m1"): Known(2.5, "why"), ("vdd", "m2"): Known(2.5, "why")}
        children = {"//t:child": {("vdd", "m1"): Known(2.0, "its own")}}
        self.assertEqual(judge(report, "//t:inv", "", known, children), [])
        self.assertEqual(m1.over[0].inner, "//t:child")
        self.assertEqual(report.nets[0].layers[1].over[0].inner, "")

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
