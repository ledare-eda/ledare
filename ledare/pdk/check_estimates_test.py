# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of how Ledare's estimates of a check's figures fill a PDK's answers
(check_estimates.py), on answers and estimates made up for them: what an
estimate fills, and every refusal, the PDK's own figure always winning."""

from __future__ import annotations

import unittest

from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    estimates_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.quantity.quantity import Quantity, value_in

_UNCHECKED = pdk_pb2.Unchecked(reason="the PDK's reason")


def _figure(volts: float | None = None) -> pdk_pb2.VoltageFigure:
    """A voltage figure: `volts`, or unchecked."""
    if volts is None:
        return pdk_pb2.VoltageFigure(unchecked=_UNCHECKED)
    return pdk_pb2.VoltageFigure(at_most=Quantity(value=volts, unit="V"))


def _answers() -> signoff_pb2.HazardAnswers:
    """A catalogue: the well bias unchecked, the voltages by their figures,
    the core NMOS's |V_GB| unchecked and its V_GS 1.95 V, the redundant
    cuts by their rule, the tap distance by its figure, and the matched
    sizes unchecked."""
    return signoff_pb2.HazardAnswers(
        well_bias=signoff_pb2.WellBias(unchecked=_UNCHECKED),
        voltages=pdk_pb2.Voltages(
            source="the PDK's ranges",
            limits=pdk_pb2.VoltageFigures(
                kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY,
                mosfets=[
                    pdk_pb2.MosfetVoltages(
                        device_class="core",
                        nmos=pdk_pb2.TerminalVoltages(
                            gate_source=_figure(1.95), gate_body=_figure()
                        ),
                    )
                ],
            ),
        ),
        redundant_cuts=signoff_pb2.RedundantCuts(
            source="the PDK's rule",
            limits=signoff_pb2.RedundantCutRules(cuts=["mcon"]),
        ),
        tap_distance=pdk_pb2.TapDistance(unchecked=_UNCHECKED),
        matching=signoff_pb2.MatchingFigures(
            sizes=signoff_pb2.MatchedSizes(unchecked=_UNCHECKED)
        ),
    )


def _estimate(
    name: str, signoff: signoff_pb2.HazardAnswers
) -> estimates_pb2.PdkEstimate:
    return estimates_pb2.PdkEstimate(
        name=name,
        phrase="a test's",
        missing="the PDK gives none",
        basis=estimate_part_pb2.OTHER_PDK_RULE,
        firmness=estimate_part_pb2.ROUGH,
        source="another PDK's rule",
        signoff=signoff,
    )


def _gate_body(volts: float = 1.95) -> signoff_pb2.HazardAnswers:
    """An estimate's fill of the core NMOS's |V_GB|."""
    return signoff_pb2.HazardAnswers(
        voltages=pdk_pb2.Voltages(
            limits=pdk_pb2.VoltageFigures(
                mosfets=[
                    pdk_pb2.MosfetVoltages(
                        device_class="core",
                        nmos=pdk_pb2.TerminalVoltages(gate_body=_figure(volts)),
                    )
                ]
            )
        )
    )


def _limits(celsius: float, *limits: pdk_pb2.CurrentLimit) -> pdk_pb2.CurrentLimits:
    """A column of electromigration limits at `celsius`."""
    return pdk_pb2.CurrentLimits(
        temperature=Quantity(value=celsius, unit="degC"), limits=list(limits)
    )


# The cut layers of these tests' limits, whose figures are per cut.
_CUTS = ("via1", "contact")


def _limit(
    layer: str, ma: float, rms: float = 0.0, bidirectional: float = 0.0
) -> pdk_pb2.CurrentLimit:
    """`layer`'s limits, in mA per cut of a cut layer, else per um of a
    wire's width; a figure of 0 not given."""
    unit = "mA" if layer in _CUTS else "mA/um"
    found = pdk_pb2.CurrentLimit(layer=layer)
    for figure, value in (
        ("unidirectional", ma),
        ("rms", rms),
        ("bidirectional", bidirectional),
    ):
        if value:
            getattr(found, figure).CopyFrom(Quantity(value=value, unit=unit))
    return found


def _electromigration() -> signoff_pb2.HazardAnswers:
    """A catalogue whose electromigration limits are one column, at 90 °C,
    of `m1` and `via1`, with `contact` and `capm` unlimited, as sky130A's."""
    return signoff_pb2.HazardAnswers(
        electromigration=pdk_pb2.Electromigration(
            source="the PDK's source",
            limits=pdk_pb2.ElectromigrationRules(
                columns=[_limits(90, _limit("m1", 2.8, rms=6.1), _limit("via1", 0.29))],
                unlimited=["contact", "capm"],
            ),
        )
    )


def _columns(*columns: pdk_pb2.CurrentLimits) -> signoff_pb2.HazardAnswers:
    """An estimate's fill of the electromigration limits by `columns`."""
    return signoff_pb2.HazardAnswers(
        electromigration=pdk_pb2.Electromigration(
            limits=pdk_pb2.ElectromigrationRules(columns=list(columns))
        )
    )


# A column at 125 °C of every layer that the PDK's hottest limits, and a
# contact's figures at 90 and 125 °C.
_COLUMN = _columns(_limits(125, _limit("m1", 1.05, rms=2.28), _limit("via1", 0.108)))
_CONTACT = _columns(
    _limits(90, _limit("contact", 0.28)), _limits(125, _limit("contact", 0.18))
)


_WELL_BIAS = signoff_pb2.HazardAnswers(
    well_bias=signoff_pb2.WellBias(
        source="another PDK's manual",
        limits=signoff_pb2.WellBiasRules(n_well="LU.9", substrate="LU.10"),
    )
)


class FilledTest(unittest.TestCase):
    def test_it_fills_what_the_pdk_answers_unchecked(self) -> None:
        """A hazard answered unchecked, whole; a figure answered unchecked
        within one answered by its figures, by its key and field; and
        `matching.sizes`; each fill said, the PDK's answers untouched."""
        answers = _answers()
        before = answers.SerializeToString(deterministic=True)
        sizes = signoff_pb2.HazardAnswers(
            matching=signoff_pb2.MatchingFigures(
                sizes=signoff_pb2.MatchedSizes(least_multiple=2, source="MP.9")
            )
        )
        found = check_estimates.filled(
            answers,
            [
                _estimate("estimated_well_bias", _WELL_BIAS),
                _estimate("estimated_gate_body", _gate_body()),
                _estimate("estimated_sizes", sizes),
            ],
        )
        self.assertEqual(answers.SerializeToString(deterministic=True), before)
        self.assertEqual(
            [(f.hazard, f.figure, f.field, f.name) for f in found.fills],
            [
                ("well_bias", "", "", "estimated_well_bias"),
                ("voltages", "core: nmos", "gate_body", "estimated_gate_body"),
                ("matching", "", "sizes", "estimated_sizes"),
            ],
        )
        self.assertEqual(found.answers.well_bias, _WELL_BIAS.well_bias)
        (core,) = found.answers.voltages.limits.mosfets
        self.assertEqual(value_in(core.nmos.gate_body.at_most, "V"), 1.95)
        # The PDK's own figures, its kind and its source, stay its own.
        self.assertEqual(value_in(core.nmos.gate_source.at_most, "V"), 1.95)
        self.assertEqual(found.answers.voltages.source, "the PDK's ranges")
        self.assertEqual(found.answers.matching.sizes.least_multiple, 2)
        words = found.fills[0].words(3)
        self.assertEqual(
            (words.firmness, words.estimated, words.basis, words.held),
            (
                "Ledare's rough estimate",
                "Ledare's roughly estimated",
                "another PDK's rule",
                3,
            ),
        )

    def _refuses(self, signoff: signoff_pb2.HazardAnswers, message: str) -> None:
        with self.assertRaisesRegex(check_estimates.FillError, message):
            check_estimates.filled(_answers(), [_estimate("estimated_x", signoff)])

    def test_the_pdks_own_figure_always_wins(self) -> None:
        """A figure that the PDK gives, at another figure or the same, is
        refused, as is an answer by its figures that the estimate gives
        again, and a field of the answer beside its figures."""
        refused = signoff_pb2.HazardAnswers()
        refused.voltages.limits.mosfets.add(
            device_class="core"
        ).nmos.gate_source.CopyFrom(_figure(2.5))
        self._refuses(refused, "which the PDK answers by at_most")
        source = signoff_pb2.HazardAnswers()
        source.CopyFrom(_gate_body())
        source.voltages.source = "the estimate's"
        self._refuses(source, "voltages's source, which the PDK answers by its figures")
        kind = signoff_pb2.HazardAnswers()
        kind.CopyFrom(_gate_body())
        kind.voltages.limits.kind = pdk_pb2.VoltageFigures.RELIABILITY
        self._refuses(kind, "which the PDK answers: its own figure always wins")

    def test_it_refuses_what_drawing_reads(self) -> None:
        self._refuses(
            signoff_pb2.HazardAnswers(
                tap_distance=pdk_pb2.TapDistance(
                    source="a figure",
                    limits=pdk_pb2.TapDistances(),
                )
            ),
            "by whose figures the rows draw",
        )

    def test_it_refuses_a_key_that_the_pdk_lacks(self) -> None:
        refused = signoff_pb2.HazardAnswers()
        refused.voltages.limits.mosfets.add(
            device_class="other"
        ).nmos.gate_body.CopyFrom(_figure(1.0))
        self._refuses(refused, "voltages: mosfets other, which the PDK doesn't")

    def test_it_refuses_a_list_that_the_pdk_answers(self) -> None:
        self._refuses(
            signoff_pb2.HazardAnswers(
                redundant_cuts=signoff_pb2.RedundantCuts(
                    limits=signoff_pb2.RedundantCutRules(cuts=["via1"])
                )
            ),
            r"\['via1'\], a list that the PDK answers",
        )

    def test_it_refuses_an_answer_that_the_pdk_leaves_unset(self) -> None:
        answers = _answers()
        answers.ClearField("well_bias")
        with self.assertRaisesRegex(check_estimates.FillError, "doesn't answer"):
            check_estimates.filled(answers, [_estimate("estimated_x", _WELL_BIAS)])

    def test_it_refuses_an_estimate_that_states_nothing(self) -> None:
        """An estimate of no hazard, of an answer unchecked itself or of
        none, or of a mismatch."""
        self._refuses(signoff_pb2.HazardAnswers(), "fills nothing")
        self._refuses(
            signoff_pb2.HazardAnswers(
                well_bias=signoff_pb2.WellBias(unchecked=_UNCHECKED)
            ),
            "as unchecked: an estimate gives a figure or a rule",
        )
        self._refuses(
            signoff_pb2.HazardAnswers(well_bias=signoff_pb2.WellBias(source="nothing")),
            "as nothing",
        )
        mismatch = estimates_pb2.PdkEstimate(
            name="estimated_x",
            mismatch=estimate_part_pb2.MismatchEstimate(cell="r"),
        )
        with self.assertRaisesRegex(
            check_estimates.FillError, "no estimate of a check"
        ):
            check_estimates.filled(_answers(), [mismatch])

    def test_two_estimates_of_one_figure_are_refused_by_whose_it_is(self) -> None:
        """A figure that an earlier estimate filled is that estimate's, not
        the PDK's, as is any within a hazard that it filled whole."""
        with self.assertRaisesRegex(
            check_estimates.FillError,
            "estimated_b gives voltages: core: nmos: gate_body, which estimated_a "
            "fills already",
        ):
            check_estimates.filled(
                _answers(),
                [
                    _estimate("estimated_a", _gate_body(1.95)),
                    _estimate("estimated_b", _gate_body(2.0)),
                ],
            )
        with self.assertRaisesRegex(
            check_estimates.FillError, "which estimated_a fills already"
        ):
            check_estimates.filled(
                _answers(),
                [
                    _estimate("estimated_a", _WELL_BIAS),
                    _estimate("estimated_b", _WELL_BIAS),
                ],
            )

    def test_a_fill_over_or_within_an_earlier_one_is_refused(self) -> None:
        """A figure within one that an earlier estimate filled, and a whole
        answer within which one filled a figure, are refused by whose that
        figure is. `filled` reaches neither today, as no answer that it
        fills whole holds figures, nor one with figures is unchecked; so
        this test fills from made-up earlier fills."""
        descriptor = signoff_pb2.HazardAnswers.DESCRIPTOR
        assert descriptor is not None
        signoff = descriptor.fields_by_name["voltages"]
        earlier = _estimate("estimated_a", _gate_body())
        later = _estimate("estimated_b", _gate_body(2.0))
        within = [check_estimates.Fill("voltages", "core", "", earlier)]
        with self.assertRaisesRegex(
            check_estimates.FillError,
            "estimated_b gives voltages: core: nmos, which estimated_a fills already",
        ):
            check_estimates._fill(
                _answers(),
                signoff,
                later.signoff.voltages,
                "voltages",
                (),
                later,
                within,
            )
        answers = _answers()
        answers.voltages.ClearField("limits")
        answers.voltages.unchecked.CopyFrom(_UNCHECKED)
        keyed = [check_estimates.Fill("voltages", "core: nmos", "gate_body", earlier)]
        with self.assertRaisesRegex(
            check_estimates.FillError,
            "estimated_b gives voltages, which estimated_a fills already",
        ):
            check_estimates._fill(
                answers, signoff, later.signoff.voltages, "voltages", (), later, keyed
            )

    def test_a_figure_that_a_whole_fill_left_unchecked(self) -> None:
        """A later estimate fills a figure that an earlier one, which filled
        the whole answer, left unchecked, as a poly guideline's drop; one
        that the earlier estimate gave is still refused as its."""
        answers = signoff_pb2.HazardAnswers(
            narrow_poly=signoff_pb2.PolyCurrents(unchecked=_UNCHECKED)
        )
        whole = _estimate(
            "estimated_a",
            signoff_pb2.HazardAnswers(
                narrow_poly=signoff_pb2.PolyCurrents(
                    source="s",
                    guideline=True,
                    limits=signoff_pb2.PolyFigures(
                        figure=signoff_pb2.PolyFigure(least_width_multiple=2),
                        drop=signoff_pb2.PolyFigure(unchecked=_UNCHECKED),
                    ),
                )
            ),
        )

        def drop(name: str, mv: float) -> estimates_pb2.PdkEstimate:
            return _estimate(
                name,
                signoff_pb2.HazardAnswers(
                    narrow_poly=signoff_pb2.PolyCurrents(
                        limits=signoff_pb2.PolyFigures(
                            drop=signoff_pb2.PolyFigure(
                                drop=Quantity(value=mv, unit="mV")
                            )
                        )
                    )
                ),
            )

        filled = check_estimates.filled(answers, [whole, drop("estimated_b", 1)])
        limits = filled.answers.narrow_poly.limits
        self.assertEqual(
            (
                limits.figure.least_width_multiple,
                value_in(limits.drop.drop, "mV"),
            ),
            (2, 1),
        )
        self.assertEqual(
            [(f.name, f.place) for f in filled.fills],
            [("estimated_a", ()), ("estimated_b", ("drop",))],
        )
        with self.assertRaisesRegex(
            check_estimates.FillError,
            "estimated_c gives narrow_poly: drop, which estimated_b fills already",
        ):
            check_estimates.filled(
                answers, [whole, drop("estimated_b", 1), drop("estimated_c", 2)]
            )
        figure = _estimate(
            "estimated_d",
            signoff_pb2.HazardAnswers(
                narrow_poly=signoff_pb2.PolyCurrents(
                    limits=signoff_pb2.PolyFigures(
                        figure=signoff_pb2.PolyFigure(least_width_multiple=3)
                    )
                )
            ),
        )
        with self.assertRaisesRegex(
            check_estimates.FillError,
            "estimated_d gives narrow_poly: figure, which estimated_a fills already",
        ):
            check_estimates.filled(answers, [whole, figure])

    def test_the_descriptors_answers_fill_as_the_catalogue_does(self) -> None:
        """The voltage check fills the descriptor's answers from its
        estimates read as `EstimatePart`s, whose `signoff` is the
        descriptor's message."""
        answers = pdk_pb2.DescriptorSignoff()
        answers.voltages.CopyFrom(_answers().voltages)
        part = estimate_part_pb2.EstimatePart(
            name="estimated_gate_body",
            firmness=estimate_part_pb2.ROUGH,
            basis=estimate_part_pb2.OTHER_PDK_RULE,
        )
        part.signoff.voltages.CopyFrom(_gate_body().voltages)
        found = check_estimates.filled(answers, [part])
        self.assertEqual(
            [(f.hazard, f.figure, f.field) for f in found.fills],
            [("voltages", "core: nmos", "gate_body")],
        )

    def test_fill_of_keeps_words_and_equality(self) -> None:
        """A fill read back from its record has the words of the one made,
        held or not, and is equal to another read back, not to the one made,
        which holds its estimate's figures too."""
        made = check_estimates.filled(
            _answers(), [_estimate("estimated_well_bias", _WELL_BIAS)]
        )
        (fill,) = made.fills
        back = check_estimates.Fill.of(fill.record)
        again = check_estimates.Fill.of(fill.record)
        self.assertEqual(back, again)
        self.assertNotEqual(back, fill)
        self.assertIsNone(back.estimate)
        self.assertEqual(
            back.record.SerializeToString(deterministic=True),
            fill.record.SerializeToString(deterministic=True),
        )
        self.assertEqual(
            back.words(7).SerializeToString(deterministic=True),
            fill.words(7).SerializeToString(deterministic=True),
        )
        self.assertEqual(back.words(7).held, 7)
        self.assertEqual(back.record.held, 0)


class ElectromigrationTest(unittest.TestCase):
    """The electromigration limits, filled by columns and layers: a column
    above the PDK's hottest, and an unlimited layer's figures."""

    def filled(
        self, *estimates: tuple[str, signoff_pb2.HazardAnswers]
    ) -> check_estimates.Filled[signoff_pb2.HazardAnswers]:
        return check_estimates.filled(
            _electromigration(), [_estimate(name, given) for name, given in estimates]
        )

    def test_a_column_above_the_hottest_and_an_unlimited_layer(self) -> None:
        """The column whole, the contact's figures in each column, the
        contact out of `unlimited`; in either order."""
        for order in (
            [("estimated_column", _COLUMN), ("estimated_contact", _CONTACT)],
            [("estimated_contact", _CONTACT), ("estimated_column", _COLUMN)],
        ):
            with self.subTest(first=order[0][0]):
                found = self.filled(*order)
                rules = found.answers.electromigration.limits
                self.assertEqual(
                    [value_in(c.temperature, "degC") for c in rules.columns], [90, 125]
                )
                self.assertEqual(
                    [
                        [
                            (l.layer, value_in(l.unidirectional, l.unidirectional.unit))
                            for l in c.limits
                        ]
                        for c in rules.columns
                    ],
                    [
                        [("m1", 2.8), ("via1", 0.29), ("contact", 0.28)],
                        [("m1", 1.05), ("via1", 0.108), ("contact", 0.18)],
                    ],
                )
                self.assertEqual(list(rules.unlimited), ["capm"])
                self.assertEqual(
                    sorted((f.figure, f.name, f.place) for f in found.fills),
                    [
                        ("125 °C", "estimated_column", ("125 °C",)),
                        ("125 °C: contact", "estimated_contact", ("125 °C", "contact")),
                        ("90 °C: contact", "estimated_contact", ("90 °C", "contact")),
                    ],
                )
                self.assertEqual(
                    found.answers.electromigration.source, "the PDK's source"
                )

    def test_an_unlimited_layers_figure_without_its_column_holds_nothing(
        self,
    ) -> None:
        """Without the column at 125 °C, as where a block declines it, the
        contact's figure there holds nothing, and its figure at 90 °C
        limits it."""
        found = self.filled(("estimated_contact", _CONTACT))
        rules = found.answers.electromigration.limits
        self.assertEqual([value_in(c.temperature, "degC") for c in rules.columns], [90])
        self.assertEqual([f.figure for f in found.fills], ["90 °C: contact"])
        self.assertEqual(list(rules.unlimited), ["capm"])

    def test_it_refuses_what_the_pdk_gives_or_would_loosen(self) -> None:
        """A column at or below the PDK's hottest; one above it of some of
        its layers alone; a figure of a layer that the PDK limits; an
        unlimited layer in some columns alone; a bidirectional figure where
        the PDK gives none; and what is the PDK's beside its columns."""
        for given, words in (
            (_columns(_limits(90, _limit("m1", 1.0))), "a layer that the PDK limits"),
            (
                _columns(_limits(85, _limit("m1", 3.0), _limit("via1", 0.3))),
                "at or below the PDK's hottest",
            ),
            (_columns(_limits(125, _limit("m1", 1.0))), "without every wire and cut"),
            (
                _columns(
                    _limits(
                        125, _limit("m1", 1.0), _limit("via1", 0.1), _limit("li", 1)
                    )
                ),
                "neither limits nor names unlimited",
            ),
            (
                _columns(_limits(90, _limit("contact", 0.28, bidirectional=0.42))),
                "bidirectional figure",
            ),
            (
                signoff_pb2.HazardAnswers(
                    electromigration=pdk_pb2.Electromigration(
                        limits=pdk_pb2.ElectromigrationRules(unlimited=["li"])
                    )
                ),
                "an estimate gives columns of limits alone",
            ),
            (
                signoff_pb2.HazardAnswers(
                    electromigration=pdk_pb2.Electromigration(
                        source="Ledare's", limits=_COLUMN.electromigration.limits
                    )
                ),
                "an estimate gives columns of limits alone",
            ),
        ):
            with self.subTest(words=words):
                with self.assertRaisesRegex(check_estimates.FillError, words):
                    self.filled(("estimated_wrong", given))
        with self.assertRaisesRegex(check_estimates.FillError, "but not at 125 °C"):
            self.filled(
                ("estimated_column", _COLUMN),
                ("estimated_contact", _columns(_limits(90, _limit("contact", 0.28)))),
            )

    def test_a_hotter_figure_holds_no_more_loosely(self) -> None:
        """A column above the hottest with a figure above the hottest's, or
        without one that the hottest gives, as a block's derating above 1
        would give it; and an unlimited layer's figure that rises with
        temperature: a limit falls with temperature."""
        for given, words in (
            (
                _columns(
                    _limits(125, _limit("m1", 3.0, rms=2.28), _limit("via1", 0.108))
                ),
                "125 °C: m1 a unidirectional of 3, looser than its 2.8 at 90 °C",
            ),
            (
                _columns(_limits(125, _limit("m1", 1.05), _limit("via1", 0.108))),
                "125 °C: m1 a rms of 0, looser than its 6.1 at 90 °C",
            ),
        ):
            with self.subTest(words=words):
                with self.assertRaisesRegex(check_estimates.FillError, words):
                    self.filled(("estimated_column", given))
        with self.assertRaisesRegex(
            check_estimates.FillError,
            "estimated_contact gives electromigration: 125 °C: contact a "
            "unidirectional of 0.5, looser than its 0.28 at 90 °C",
        ):
            self.filled(
                ("estimated_column", _COLUMN),
                (
                    "estimated_contact",
                    _columns(
                        _limits(90, _limit("contact", 0.28)),
                        _limits(125, _limit("contact", 0.5)),
                    ),
                ),
            )

    def test_a_bidirectional_figure_where_the_pdk_gives_one(self) -> None:
        """Of a layer that the PDK limits, where it gives that layer one;
        of one that it leaves unlimited, where it gives any layer one."""
        answers = _electromigration()
        hottest = answers.electromigration.limits.columns[0]
        hottest.limits[0].bidirectional.CopyFrom(Quantity(value=4.0, unit="mA/um"))
        column = _columns(
            _limits(
                125,
                _limit("m1", 1.05, rms=2.28, bidirectional=1.5),
                _limit("via1", 0.108),
            )
        )
        contact = _columns(
            _limits(90, _limit("contact", 0.28, bidirectional=0.4)),
            _limits(125, _limit("contact", 0.18, bidirectional=0.25)),
        )
        found = check_estimates.filled(
            answers,
            [
                _estimate("estimated_column", column),
                _estimate("estimated_contact", contact),
            ],
        )
        self.assertEqual(
            [
                value_in(c.temperature, "degC")
                for c in found.answers.electromigration.limits.columns
            ],
            [90, 125],
        )
        cut = _columns(
            _limits(
                125,
                _limit("m1", 1.05, rms=2.28, bidirectional=1.5),
                _limit("via1", 0.108, bidirectional=0.1),
            )
        )
        with self.assertRaisesRegex(
            check_estimates.FillError, "gives via1 a bidirectional figure at 125 °C"
        ):
            check_estimates.filled(answers, [_estimate("estimated_column", cut)])

    def test_two_estimates_of_one_figure_are_refused(self) -> None:
        for second, words in (
            (_COLUMN, "which estimated_column gives already"),
            (_CONTACT, "which estimated_contact fills already"),
        ):
            first = "estimated_column" if second is _COLUMN else "estimated_contact"
            with self.subTest(first=first):
                with self.assertRaisesRegex(check_estimates.FillError, words):
                    self.filled(
                        ("estimated_column", _COLUMN),
                        ("estimated_contact", _CONTACT),
                        ("estimated_again", second),
                    )

    def test_an_estimate_of_another_with_the_same_name_is_another(self) -> None:
        """A second estimate of the name of one that filled the whole column
        at 125 °C fills no figure of it: whose a figure is goes by the
        estimate, not by its name, so its via1 there is a layer that the PDK
        limits, refused, rather than taken for the first one's."""
        with self.assertRaisesRegex(
            check_estimates.FillError, "125 °C: via1, a layer that the PDK limits"
        ):
            self.filled(
                ("estimated_column", _COLUMN),
                ("estimated_column", _columns(_limits(125, _limit("via1", 0.1)))),
            )

    def test_the_figures_are_refused_before_the_words_are_read(self) -> None:
        """An estimate whose words the report couldn't give, its firmness
        unset, filling a figure that `filled` takes, beside one that it
        refuses: the refusal is the figure's, as the words are read only of
        the fills that `filled` gives."""
        unworded = _estimate("estimated_column", _COLUMN)
        unworded.ClearField("firmness")
        below = _estimate(
            "estimated_below",
            _columns(_limits(85, _limit("m1", 3.0), _limit("via1", 0.3))),
        )
        with self.assertRaisesRegex(
            check_estimates.FillError, "at or below the PDK's hottest"
        ):
            check_estimates.filled(_electromigration(), [unworded, below])


if __name__ == "__main__":
    unittest.main()
