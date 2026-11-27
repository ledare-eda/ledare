"""Tests poly_currents_reading.py: the poly tests' verdict on reports made
up for them, a net over its figure listed or not, a stale entry, the
opt-out, a decline of either of Ledare's estimates of narrow poly's
figures, and an override of each, and of an estimate of the current; and
what the report says."""

from __future__ import annotations

import unittest

from ledare import listing
from ledare.pdk.estimated_figure_pb2 import EstimatedFigure
from ledare.signoff.poly_currents import _poly_currents_reading, poly_currents_reading
from ledare.signoff.poly_currents.poly_currents_reading import _rated, judged_of
from ledare.signoff.poly_currents.poly_currents_report_pb2 import (
    PolyCurrentsReport,
    PolyNet,
    PolyRun,
)
from ledare.sim.tolerances import STATIC_RELTOL

CHECK = poly_currents_reading.CHECK
NARROW = poly_currents_reading.NARROW

ESTIMATE = "estimated_narrow_poly"
DROP = "estimated_narrow_poly_drop"
CURRENT = "estimated_poly_currents"


def _report(*nets: PolyNet, estimated: bool = False) -> PolyCurrentsReport:
    """A report of `nets`, narrow poly's, at 1 mV and twice 0.18 um, by
    Ledare's estimates of both where `estimated`."""
    return PolyCurrentsReport(
        cell="t",
        pdk="gf180mcuD",
        poly_shapes=4,
        declared=["the DC state biased"],
        source="s",
        states=["biased"],
        least_um=0.18,
        drop_limit_mv=1.0,
        nets=list(nets),
        estimated=(
            [
                EstimatedFigure(
                    hazard=NARROW, field="figure", estimate=ESTIMATE, held=len(nets)
                ),
                EstimatedFigure(
                    hazard=NARROW, field="drop", estimate=DROP, held=len(nets)
                ),
            ]
            if estimated
            else []
        ),
    )


def _net(item: str, ratio: float, over: bool) -> PolyNet:
    run = PolyRun(ma=0.1, ma_per_um=0.5, width_um=0.2, narrowest_um=0.2, ratio=ratio)
    run.over = over
    return PolyNet(item=item, runs=[run], limit=1.0, ratio=ratio, over=over)


def _narrow(item: str, narrowest_um: float, drop_mv: float = 2.0) -> PolyNet:
    """A net whose run is `narrowest_um` wide and drops `drop_mv`, against
    Ledare's estimates, 0.36 um and 1 mV."""
    ratio = 0.36 / narrowest_um
    run = PolyRun(
        ma=0.1,
        ma_per_um=0.5,
        width_um=narrowest_um,
        narrowest_um=narrowest_um,
        drop_mv=drop_mv,
    )
    run.critical = drop_mv >= 1.0
    run.ratio = ratio
    run.over = run.critical and ratio > 1
    return PolyNet(
        item=item,
        runs=[run],
        limit=0.36,
        ratio=ratio if run.critical else 0.0,
        over=run.over,
    )


def _entry(at_most: float | None = None) -> listing.Entry:
    return listing.Entry(why="w", at_most=at_most)


NOTHING = listing.Taken({}, {}, {})


class JudgeTest(unittest.TestCase):
    def test_a_net_over_its_figure_fails_unless_listed(self) -> None:
        report = _report(_net("vdd", 1.5, True), _net("vss", 0.3, False))
        (problem,) = poly_currents_reading.judge(report, "//t", "", {})
        self.assertIn("vdd's poly is over its figure", problem)
        listed = _report(_net("vdd", 1.5, True))
        self.assertEqual(
            poly_currents_reading.judge(listed, "//t", "", {"vdd": _entry(1.6)}), []
        )
        self.assertEqual(listed.nets[0].known, "w")
        more = poly_currents_reading.judge(
            _report(_net("vdd", 1.5, True)), "//t", "", {"vdd": _entry(1.2)}
        )
        self.assertIn("more than the 1.2", more[0])

    def test_the_judged_figures_are_what_a_block_s_own_figure_holds(self) -> None:
        """A run that names a cross-section or a state among tied ones
        gives the judged figures apart, which a block's own figure holds,
        not the run's own; and the runs keep the report's order among tied
        ones."""
        for check, run, figure in (
            (
                "poly_currents",
                PolyRun(ma_per_um=0.5, judged_ma_per_um=0.9, narrowest_um=1.0),
                0.8,
            ),
            (
                NARROW,
                PolyRun(
                    ma_per_um=0.1,
                    drop_mv=0.9999998,
                    judged_drop_mv=1.0000002,
                    narrowest_um=0.1,
                ),
                1.0,
            ),
        ):
            with self.subTest(check=check):
                self.assertEqual(
                    judged_of(run),
                    (
                        run.judged_ma_per_um or run.ma_per_um,
                        run.judged_drop_mv or run.drop_mv,
                    ),
                )
                report = PolyCurrentsReport(nets=[PolyNet(item="vdd", runs=[run])])
                _rated(report, check, 0.18 if check == NARROW else figure, figure)
                self.assertTrue(report.nets[0].over, check)
        tied = PolyCurrentsReport(
            nets=[
                PolyNet(
                    item="vdd",
                    runs=[
                        PolyRun(ma_per_um=1.2, x_um=0),
                        PolyRun(ma_per_um=1.2000003, x_um=1),
                    ],
                )
            ]
        )
        _rated(tied, "poly_currents", 0.99, 0.0)
        self.assertEqual([r.x_um for r in tied.nets[0].runs], [0, 1])

    def test_a_run_of_nan_is_listed_as_base_listed_it(self) -> None:
        """A run whose current per um is NaN, which orders against none,
        leaves the whole net listed as base's sort listed it, a run over
        its limit not apart, as the action lists it."""
        nan = float("nan")
        for currents in ((nan, 2.0), (0.5, nan, 2.0), (2.0, nan, 0.5)):
            report = PolyCurrentsReport(
                nets=[
                    PolyNet(
                        item="vdd",
                        runs=[
                            PolyRun(ma_per_um=ma, narrowest_um=1.0, x_um=x)
                            for x, ma in enumerate(currents)
                        ],
                    )
                ]
            )
            with self.subTest(currents):
                _rated(report, "poly_currents", 1.0, 0.0)
                self.assertEqual(
                    [r.x_um for r in report.nets[0].runs],
                    sorted(range(len(currents)), key=lambda x: -currents[x]),
                )

    def test_a_stale_entry_fails(self) -> None:
        within = poly_currents_reading.judge(
            _report(_net("vdd", 0.3, False)), "//t", "", {"vdd": _entry(1.2)}
        )
        self.assertIn("remove it from the list", within[0])
        missing = poly_currents_reading.judge(
            _report(), "//t", "", {"vdd": _entry(1.2)}
        )
        self.assertIn("doesn't measure a DC current in", missing[0])

    def test_the_opt_out_and_an_error(self) -> None:
        report = _report(_net("vdd", 0.3, False))
        (problem,) = poly_currents_reading.judge(report, "//t", "why", {})
        self.assertIn(
            "remove it from its exceptions file, or, where the file's other "
            "targets keep it, narrow its entry's `target` to them",
            problem,
        )
        report.error = "e"
        self.assertEqual(poly_currents_reading.judge(report, "//t", "", {}), ["e"])

    def test_a_decline_of_either_estimate_drops_the_nets(self) -> None:
        for estimate in (ESTIMATE, DROP):
            with self.subTest(estimate=estimate):
                report = _report(_narrow("a", 0.18), estimated=True)
                taken = listing.Taken({estimate: "why"}, {}, {})
                self.assertEqual(
                    poly_currents_reading.judge(report, "//t", "", {}, NARROW, taken),
                    [],
                )
                self.assertEqual(list(report.nets), [])

    def test_an_override_of_the_width(self) -> None:
        """The block's own multiple, 1, holds the 0.18 um run within it."""
        report = _report(_narrow("a", 0.18), estimated=True)
        taken = listing.Taken({}, {ESTIMATE: "why"}, {ESTIMATE: {"": 1.0}})
        self.assertEqual(
            poly_currents_reading.judge(report, "//t", "", {}, NARROW, taken), []
        )
        (net,) = report.nets
        self.assertAlmostEqual(net.limit, 0.18)
        self.assertAlmostEqual(net.ratio, 1.0)
        self.assertFalse(net.over)
        same = listing.Taken({}, {ESTIMATE: "why"}, {ESTIMATE: {"": 2.0}})
        problems = poly_currents_reading.judge(
            _report(_narrow("a", 0.36), estimated=True), "//t", "", {}, NARROW, same
        )
        self.assertIn("own figure, 2 times the least", problems[0])

    def test_an_override_of_the_drop(self) -> None:
        """The block's own drop, 3 mV, leaves a run that drops 2 mV
        uncritical, so its 0.18 um is no shortfall; 0.5 mV holds one that
        drops 0.8 mV, which falls short."""
        report = _report(_narrow("a", 0.18), estimated=True)
        taken = listing.Taken({}, {DROP: "why"}, {DROP: {"": 3.0}})
        self.assertEqual(
            poly_currents_reading.judge(report, "//t", "", {}, NARROW, taken), []
        )
        (net,) = report.nets
        self.assertEqual((report.drop_limit_mv, net.ratio, net.over), (3.0, 0.0, False))
        lower = _report(_narrow("a", 0.18, drop_mv=0.8), estimated=True)
        taken = listing.Taken({}, {DROP: "why"}, {DROP: {"": 0.5}})
        (problem,) = poly_currents_reading.judge(lower, "//t", "", {}, NARROW, taken)
        self.assertIn("a's poly is over its figure", problem)

    def test_an_override_of_the_current(self) -> None:
        """The block's own current per um, 2 mA, holds a run at 1.5 within
        it, as an estimate of sky130A's figure."""
        report = _report(_net("vdd", 1.5, True))
        report.ClearField("drop_limit_mv")
        report.estimated.append(EstimatedFigure(hazard=CHECK, estimate=CURRENT, held=1))
        report.nets[0].runs[0].ma_per_um = 1.5
        taken = listing.Taken({}, {CURRENT: "why"}, {CURRENT: {"": 2.0}})
        self.assertEqual(
            poly_currents_reading.judge(report, "//t", "", {}, CHECK, taken), []
        )
        (net,) = report.nets
        self.assertAlmostEqual(net.ratio, 0.75)
        self.assertFalse(net.over)

    def test_a_decline_of_what_nothing_rests_on_fails(self) -> None:
        report = _report(estimated=True)
        taken = listing.Taken({ESTIMATE: "why"}, {}, {})
        self.assertTrue(
            poly_currents_reading.judge(report, "//t", "", {}, NARROW, taken)
        )


class SummaryTest(unittest.TestCase):
    def test_what_the_report_says(self) -> None:
        report = _report(_narrow("a", 0.18), estimated=True)
        report.guideline = True
        report.activities.append("cycling")
        report.activities_unchecked = "u"
        text = poly_currents_reading.summary(report, NARROW)
        self.assertIn("Narrow poly of t on gf180mcuD, held to s, a guideline", text)
        self.assertIn("a, 2: 0.18 um, narrower than 0.36 um", text)
        self.assertIn("1 net over the figure", text)
        self.assertIn("The activities cycling: unchecked: u", text)
        self.assertIn(
            "No run of poly carries a DC current",
            poly_currents_reading.summary(_report()),
        )
        unchecked = _report()
        unchecked.unchecked = "r"
        self.assertTrue(
            poly_currents_reading.summary(unchecked).endswith("unchecked: r")
        )


class BindingTest(unittest.TestCase):
    """The crate's binding as poly_currents_reading.py gives it: what
    crosses, of exact types; its marks made on the caller's message in the
    Python's order, so that what the message refuses leaves the marks
    before it; and what the Python raised, raised after them."""

    def test_the_reltol_is_the_dc_states(self) -> None:
        self.assertEqual(_poly_currents_reading.STATIC_RELTOL, STATIC_RELTOL)

    def test_arguments_of_another_type_are_refused(self) -> None:
        class Named(str):
            pass

        report = _report(_net("vdd", 2.0, True))
        for call, words in [
            (
                lambda: poly_currents_reading.judge(report, Named("//t:t"), "", {}),
                "is a str, not Named",
            ),
            (
                lambda: poly_currents_reading.judge(
                    report,
                    "//t:t",
                    "",
                    {"vdd": listing.Entry("why", 2)},
                ),
                "is a float, not int",
            ),
            (
                lambda: poly_currents_reading.summary(PolyNet()),  # ty: ignore[invalid-argument-type]
                "not PolyNet",
            ),
        ]:
            with self.assertRaisesRegex(TypeError, words):
                call()

    def test_a_refused_mark_leaves_those_before_it(self) -> None:
        # Two listed nets in their order, the second's why a lone
        # surrogate, which the message refuses where it is marked.
        report = _report(_net("a", 2.0, True), _net("b", 2.0, True))
        known = {
            "b": listing.Entry("\ud800", 3.0),
            "a": listing.Entry("first", 3.0),
        }
        with self.assertRaises(ValueError):
            poly_currents_reading.known_problems(report, known)
        a, b = report.nets
        self.assertEqual((a.known, a.at_most), ("first", 3.0))
        self.assertEqual((b.known, b.at_most), ("", 0.0))

    def test_a_held_nets_runs_are_marked_in_their_order(self) -> None:
        # Held to narrow poly's own figure: each run's ratio, criticality
        # and verdict marked on the message, the critical first, the worst
        # first.
        runs = [
            PolyRun(narrowest_um=w, drop_mv=d, x_um=x)
            for x, (w, d) in enumerate([(0.36, 0.5), (0.18, 2.0), (0.27, 2.0)])
        ]
        report = _report(PolyNet(item="vdd", runs=runs), estimated=True)
        taken = listing.Taken({}, {ESTIMATE: "own"}, {ESTIMATE: {"": 2.0}})
        poly_currents_reading.as_taken(report, taken, NARROW)
        held = report.nets[0].runs
        self.assertEqual([r.x_um for r in held], [1, 2, 0])
        self.assertEqual([r.critical for r in held], [True, True, False])
        self.assertEqual([r.over for r in held], [True, True, False])

    def test_a_check_is_read_of_an_exact_str(self) -> None:
        # A str's subclass whose `==` holds it the other check's is refused
        # before the check is read (Sol's review of !1369).
        class Sly(str):
            def __eq__(self, other: object) -> bool:
                return other == NARROW or str.__eq__(self, other)

            __hash__ = str.__hash__

        report = _report(_net("vdd", 2.0, True))
        with self.assertRaisesRegex(TypeError, "a check is a str, not Sly"):
            poly_currents_reading._rated(report, Sly(CHECK), 1.0, 1.0)

    def test_what_is_taken_is_read_of_an_exact_taken(self) -> None:
        # A `Taken` whose truth is false is refused, not replaced by none
        # (Sol's review of !1369).
        class Empty(listing.Taken):
            def __bool__(self) -> bool:
                return False

        report = _report(_net("vdd", 2.0, True), estimated=True)
        with self.assertRaisesRegex(TypeError, "what is taken is a Taken, not Empty"):
            poly_currents_reading.judge(
                report, "//t:t", "", {}, NARROW, Empty({ESTIMATE: "why"}, {}, {})
            )

    def test_a_pin_of_another_type_is_refused_where_base_read_it(self) -> None:
        # In the entries' order, as base judged them: what base raised
        # before the pin's net is reached raised first, the marks before it
        # kept; the pin refused where base set its net's `at_most`, after
        # its why (Sol's review of !1369).
        nets = [_net(item, 2.0, True) for item in ("a", "b", "z")]
        report = _report(*nets)
        known = {
            "z": listing.Entry("why", 2),
            "b": listing.Entry("\ud800", 3.0),
            "a": listing.Entry("first", 3.0),
        }
        with self.assertRaises(UnicodeEncodeError):
            poly_currents_reading.known_problems(report, known)
        self.assertEqual(report.nets[0].known, "first")
        report = _report(*nets)
        known = {"b": listing.Entry("\ud800", 3.0), "a": listing.Entry("first", 2)}
        with self.assertRaisesRegex(TypeError, "at_most is a float, not int"):
            poly_currents_reading.known_problems(report, known)
        self.assertEqual((report.nets[0].known, report.nets[0].at_most), ("first", 0.0))
        self.assertEqual(report.nets[1].known, "")
        with self.assertRaises(KeyError):
            poly_currents_reading.known_problems(
                _report(*nets),
                {"nowhere": listing.Entry("w", 1.0), "z": listing.Entry("w", 2)},
                "x",
            )
        # A pin of a net that the report doesn't have isn't read, as base
        # didn't read it.
        self.assertEqual(
            len(
                poly_currents_reading.known_problems(
                    _report(*nets), {"nowhere": listing.Entry("w", 2)}
                )
            ),
            4,
        )

    def test_what_python_raised_is_raised_after_the_marks(self) -> None:
        # A run of no width, held to narrow poly's figure: the net's limit
        # set before the ZeroDivisionError; a check of no name, a KeyError
        # of it; a net of no runs, the IndexError of its worst.
        report = _report(_net("vdd", 2.0, True), estimated=True)
        report.nets[0].runs[0].narrowest_um = 0.0
        taken = listing.Taken({}, {ESTIMATE: "own"}, {ESTIMATE: {"": 2.0}})
        with self.assertRaisesRegex(ZeroDivisionError, "float division by zero"):
            poly_currents_reading.as_taken(report, taken, NARROW)
        self.assertEqual(report.nets[0].limit, 2.0 * 0.18)
        with self.assertRaises(KeyError) as raised:
            poly_currents_reading.summary(report, "x")
        self.assertEqual(raised.exception.args, ("x",))
        empty = _report(PolyNet(item="vdd", over=True))
        with self.assertRaisesRegex(IndexError, "list index out of range"):
            poly_currents_reading.summary(empty)


if __name__ == "__main__":
    unittest.main()
