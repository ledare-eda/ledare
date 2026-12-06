# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""circuit.proto's switch on the pinned ngspice, as the deck compiler writes
it, a behavioural current source (ledare/toolbox/ngspice/docs/decisions.md,
"A switch is a behavioural current source of its law, ..."):

- In an AC analysis it is its linearisation at the operating point: on, a
  resistor of `on`, 1 kOhm into 2 pF with 1 MOhm beside it having a
  resistor's gain and phase at the corner of 1 kOhm and 2 pF; off, of `off`;
  at its band's centre, of the geometric mean of the two.
- In a noise analysis it is noiseless: 0 at the output where a resistor of
  its `on` gives 4.07 nV/sqrt(Hz) at 27 degC.
- Its current at an operating point, and its control's transconductance in
  an AC analysis, are the law's, computed apart from the card in 60 digits
  (switch_law.py), within the accuracy that the decision states: 1e-8 of
  the law's for the card's arithmetic, and what the law moves by where
  v(cp, cn) and v(a, b) each move by four last places of their reference
  magnitudes, the greatest of |v(cp)|, |v(cn)| and |threshold|, and of
  |v(a)| and |v(b)|. Its current has v(a, b)'s sign and is from
  |v(a, b)| / off to |v(a, b)| / on, as any value of the law is; and with
  1 V across it, it is the card's own, whatever its control's pins' level.
  Of the corners of the values' bounds, with the control's low pin
  grounded and both control pins at a level; of narrow bands whose
  control's pins stand at +-800 kV and +-1 MV, a review's two cases among
  them; of a and b at a level; and of cases drawn within the bounds with a
  fixed seed. None of them is refused where the deck is compiled.

Every case is one that an ngspice deck takes, of a band at least 1e-7 of its
threshold's magnitude. With SWITCH_LAW_SWEEP=1 (the manual
`switch_ngspice_sweep_test`) the regression takes every corner and those of
60,000 drawn cases."""

from __future__ import annotations

import math
import os
import unittest
from decimal import Context, Decimal, localcontext

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.spec.conditions import Condition
from ledare.spec.measurements.framework import measured, switch_law
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.framework.switch_law import Case, Held, Law, Values
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Noise,
    Result,
    Simulation,
)
from ledare.spec.measurements.protocol import results_of, simulation_proto

_GF = pdk_testing.load("gf180mcuD")
_SWEEP = os.environ.get("SWITCH_LAW_SWEEP") == "1"

# The regular test's corners: every pair, threshold, place and level, of
# the bands at the bounds' ends, between, and each threshold's least.
_WIDTHS = (1e-9, 3.2e-9, 1e-8, 1e-6, 1e-3, 1.001e-3, 1.0, 1e6)
_DRAWN = 2000
# How far the current through a switch with 1 V across it may be from the
# card's own, of it: the solve's last places.
_OWN = 1e-12
_SWEEP_DRAWN = ((20000, 1), (40000, 2))

_ON = 1e3
_OFF = 1e12
_CAPACITOR = 2e-12
_BESIDE = 1e6


def _run(bench: Block, *analyses: Analysis) -> tuple[Result, ...]:
    """`analyses` of `bench` at 27 degC on gf180mcuD, compiled, simulated
    through the kernel and read as a type reads its results."""
    fixture = fixture_proto(bench)
    planned = measured.compiled(
        fixture,
        [simulation_proto(Simulation(tuple(analyses)))],
        Condition(_GF, temperature_c=27.0),
    )
    found = measured.simulated(planned, fixture, _GF, timeout=300)
    (session,) = results_of(found).sessions
    return session


def _switch() -> parts.IdealPart:
    """A switch of 1 kOhm and 1 TOhm, its band 0.45 V to 0.55 V."""
    return Values(_ON, _OFF, 0.5, 0.1).part()


def _low_pass(resistance: float | None, control: float = 1.0) -> Block:
    """VIN into 1 kOhm, a switch's or a resistor's of `resistance`, into 2
    pF with 1 MOhm beside it; the switch's control at `control`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n=GROUND)
    netlist.add("VC", parts.vsource(control), p="ctl", n=GROUND)
    netlist.add("C1", parts.capacitor(_CAPACITOR), a="out", b=GROUND)
    netlist.add("R2", parts.resistor(_BESIDE), a="out", b=GROUND)
    if resistance is None:
        netlist.add("S1", _switch(), a="in", b="out", cp="ctl", cn=GROUND)
    else:
        netlist.add("R1", parts.resistor(resistance), a="in", b="out")
    return netlist.build("low_pass", [ground(GROUND)])


def _noisy(switch: bool) -> Block:
    """A 1 mS transconductance from VIN into `out`, whose load is a switch
    held on at 1 kOhm, or a resistor of 1 kOhm: a gain of 1, and at the
    output the load's noise alone."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n=GROUND)
    netlist.add("G1", parts.vccs(1e-3), p=GROUND, n="out", cp="in", cn=GROUND)
    netlist.add("VC", parts.vsource(1.0), p="ctl", n=GROUND)
    if switch:
        netlist.add("S1", _switch(), a="out", b=GROUND, cp="ctl", cn=GROUND)
    else:
        netlist.add("R1", parts.resistor(_ON), a="out", b=GROUND)
    return netlist.build("noisy", [ground(GROUND)])


class AnalysesTest(unittest.TestCase):
    def test_in_an_ac_analysis_it_is_its_conductance_at_the_operating_point(
        self,
    ) -> None:
        """At the corner of 1 kOhm and 2 pF, a switch held on has a 1 kOhm
        resistor's gain and phase, which 1 MOhm beside 2 pF sets: 1 / (1.001
        + j). Held off it is a resistor of `off`, and at its band's centre
        of sqrt(on * off): no voltage is across it at the operating point,
        so its control gives no current."""
        corner = 1 / (2 * math.pi * _ON * _CAPACITOR)
        analysis = Ac(corner, corner, 1)
        for control, resistance in (
            (1.0, _ON),
            (0.0, _OFF),
            (0.5, math.sqrt(_ON * _OFF)),
        ):
            with self.subTest(control=control):
                (switched,) = _run(_low_pass(None, control), analysis)
                (resistor,) = _run(_low_pass(resistance), analysis)
                np.testing.assert_allclose(switched.x, [corner], rtol=1e-12)
                found = complex(switched.v("out")[0])
                want = complex(resistor.v("out")[0])
                self.assertLess(abs(found / want - 1), 1e-9, (found, want))
                w = 2 * math.pi * corner
                load = 1 / (1 / _BESIDE + 1j * w * _CAPACITOR)
                self.assertLess(abs(found / (load / (resistance + load)) - 1), 1e-9)

    def test_in_a_noise_analysis_it_is_noiseless(self) -> None:
        """A resistor of 1 kOhm gives sqrt(4kTR), 4.07 nV/sqrt(Hz) at 27
        degC, at the output; a switch held on at 1 kOhm gives 0."""
        noise = Noise("out", "VIN", 1e3, 1e4, points_per_decade=1)
        (resistor,) = _run(_noisy(False), noise)
        expected = math.sqrt(4.0 * 1.380649e-23 * 300.15 * _ON)
        self.assertAlmostEqual(expected * 1e9, 4.071372, delta=1e-6)
        np.testing.assert_allclose(resistor.onoise, expected, rtol=1e-4)
        (switched,) = _run(_noisy(True), noise)
        self.assertEqual(len(switched.onoise), len(resistor.onoise))
        np.testing.assert_array_equal(switched.onoise, 0.0)
        np.testing.assert_array_equal(switched.inoise, 0.0)


class LawTest(unittest.TestCase):
    """The law that the regression holds ngspice to, of itself."""

    def test_its_plateaus_are_its_resistances_and_its_centre_their_mean(self) -> None:
        law = Law(Values(1e3, 1e12, 0.5, 0.1))

        def near(found: Decimal, want: Decimal) -> None:
            self.assertLess(abs(found / want - 1), Decimal("1e-55"), (found, want))

        # Past the band's ends, 0.45 V and 0.55 V within the double of
        # 0.1 V's width, a little over it.
        near(law.conductance(Decimal("0.6")), Decimal("1e-3"))
        near(law.conductance(Decimal(2)), Decimal("1e-3"))
        near(law.conductance(Decimal("0.4")), Decimal("1e-12"))
        near(law.conductance(Decimal(-2)), Decimal("1e-12"))
        with localcontext(Context(prec=switch_law.DIGITS)):
            mean = 1 / Decimal("1e15").sqrt()
        near(law.conductance(Decimal("0.5")), mean)
        self.assertEqual(law.slope(Decimal("0.6")), 0)
        self.assertEqual(law.slope(Decimal("0.4")), 0)
        # 1 V across, a band of 0.1 V: 9.830 uS at its centre.
        self.assertAlmostEqual(float(law.slope(Decimal("0.5"))), 9.830e-6, delta=1e-9)

    def test_an_intervals_excursion_holds_its_slopes_peak_inside_it(self) -> None:
        """The slope's greatest over an interval that holds its peak is the
        peak's, above either end's: not the ends' alone."""
        law = Law(Values(1e3, 1e12, 0.0, 1.0))
        peak = law.peak()
        self.assertGreater(peak, Decimal("0.5"))
        self.assertLess(peak, 1)
        centre = peak - Decimal("0.5")
        delta = Decimal("0.01")
        low, high, least, greatest = law.ranges(centre, delta)
        self.assertLess(low, high)
        ends = max(law.slope(centre - delta), law.slope(centre + delta))
        self.assertGreater(greatest, ends)
        self.assertLess(abs(greatest / law.slope(centre) - 1), Decimal("1e-55"))
        self.assertEqual(
            least, min(law.slope(centre - delta), law.slope(centre + delta))
        )


# A review's cases of the card that read v(cp, cn) itself, whose solve
# cancelled the control's transconductance times each pin's level: 1.17 MA
# through the first, 1.31 times its allowance and above the switch's on,
# where the law is 445 kA; -1.23 kA through the second, where it is +201 A.
_REVIEWED = (
    Case(
        Values(1e-6, 1e15, 0.0, 1.1e-9),
        -999999.9999999995,
        -1e6,
        label="reviewed: above on",
    ),
    Case(
        Values(1e-6, 1e15, 0.0, 1e-9),
        1000000.0000000002,
        1e6,
        label="reviewed: of the other sign",
    ),
)


def _cases() -> list[Case]:
    """The regression's cases: the corners, the common mode's matrix, a
    review's two, a and b at a level, and drawn ones; every corner and more
    drawn in the sweep."""
    corners = switch_law.corners() if _SWEEP else switch_law.corners(widths=_WIDTHS)
    drawn = _SWEEP_DRAWN if _SWEEP else ((_DRAWN, 1),)
    found = [
        *corners,
        *switch_law.common_mode(),
        *_REVIEWED,
        *switch_law.across(),
    ]
    for count, seed in drawn:
        found.extend(
            case
            for case in switch_law.drawn(count, seed)
            if switch_law.supported(case.values)
        )
    return found


def _described(held: Held) -> str:
    reading = held.reading
    return (
        f"{reading.case} ({reading.case.label}): of their tolerances "
        f"{', '.join(f'{r:.3g}' for r in held.ratios())}; law I "
        f"{float(held.law_current):.17g}, read {reading.current:.17g}, card "
        f"{reading.card:.17g}; law gm {float(held.law_transconductance):.17g}, read "
        f"{reading.transconductance}"
    )


class RegressionTest(unittest.TestCase):
    held: list[Held]

    @classmethod
    def setUpClass(cls) -> None:
        cases = _cases()
        for case in cases:
            assert switch_law.supported(case.values), case
        cls.held = [switch_law.held(r) for r in switch_law.simulated(cases)]

    def test_every_case_is_the_laws_within_the_stated_accuracy(self) -> None:
        """The current through the switch, the card's own current and the
        transconductance, each within its tolerance, and each finite."""
        self.assertGreater(len(self.held), 9000 if not _SWEEP else 55000)
        for held in self.held:
            self.assertEqual(held.notes, [], _described(held))
        outside = [h for h in self.held if max(h.ratios()) > 1]
        worst = max(self.held, key=lambda h: max(h.ratios()))
        self.assertEqual(
            len(outside),
            0,
            "\n".join(_described(h) for h in outside[:10]) or _described(worst),
        )

    def test_on_its_plateaus_the_arithmetic_alone_holds(self) -> None:
        """Where the control's last places don't reach the band and 1 V
        is across it, its current is the law's within the first allowance
        alone, 1e-8 of it: the second allowance is the control's and the
        voltage's last places', not the card's arithmetic's."""
        plateaus = [
            h
            for h in self.held
            if h.reading.case.a == 1.0
            and h.reading.case.b == 0.0
            and _off_band(h.reading.case)
        ]
        self.assertGreater(len(plateaus), 1000)
        for held in plateaus:
            for error in (held.current_error, held.card_error):
                self.assertLessEqual(
                    error,
                    switch_law.ARITHMETIC * abs(held.law_current),
                    _described(held),
                )

    def test_every_current_is_of_the_law_at_some_control(self) -> None:
        """What the allowances alone don't hold: each current has v(a, b)'s
        sign and is from |v(a, b)| / off to |v(a, b)| / on, within the
        card's arithmetic and v(a, b)'s last places, as the law is at any
        control; above on, or of the other sign, a current is no value of
        the law, as the card that read v(cp, cn) itself gave."""
        broken = [h for h in self.held if h.broken]
        self.assertEqual(
            len(broken),
            0,
            "\n".join(f"{h.broken}: {_described(h)}" for h in broken[:10]),
        )

    def test_the_reviewed_cases_are_the_laws(self) -> None:
        """The two cases that a review found the card of v(cp, cn) wrong
        on, above on and of the other sign: the law's within its
        arithmetic."""
        reviewed = [h for h in self.held if h.reading.case in _REVIEWED]
        self.assertEqual(len(reviewed), len(_REVIEWED))
        for held in reviewed:
            self.assertLessEqual(
                held.current_error,
                switch_law.ARITHMETIC * abs(held.law_current),
                _described(held),
            )

    def test_with_1_v_across_its_current_is_its_cards_own(self) -> None:
        """Its control's source holds a node of its own at v(cp, cn), which
        the card reads alone, so that no level of the control's pins
        reaches the solve's right-hand side: with a at 1 V, b at 0 and a
        threshold of 0, whose control's node holds the pins' difference
        exactly, the current through the switch is the card's own, as the
        operating point's listing gives it, at every level of the pins,
        within the solve's last places. (Of another threshold, the node's
        last place may differ between Newton's last two iterations, which
        moves the current within the allowance.)"""
        held = [
            h
            for h in self.held
            if h.reading.case.a == 1.0
            and h.reading.case.b == 0.0
            and h.reading.case.values.threshold == 0.0
        ]
        self.assertGreater(len(held), 1000)
        levels = {h.reading.case.cn for h in held}
        self.assertTrue({-1e6, -8e5, 3.3, 8e5, 1e6} <= levels, levels)
        for h in held:
            current, card = h.reading.current, h.reading.card
            self.assertLessEqual(abs(current - card), _OWN * abs(card), _described(h))


def _off_band(case: Case) -> bool:
    """Whether the control, within the second allowance's last places, is
    outside the band."""
    law = Law(case.values)
    delta = switch_law.LAST_PLACES * Decimal(math.ulp(case.magnitude()))
    control = case.control()
    return law.place(control + delta) <= 0 or law.place(control - delta) >= 1


if __name__ == "__main__":
    unittest.main()
