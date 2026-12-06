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
import re
import unittest
from dataclasses import replace
from decimal import Context, Decimal, localcontext

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import raw_testing
from ledare.sim.gradient import Place, Places
from ledare.spec.conditions import Condition
from ledare.spec.measurements.framework import measured, switch_law
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.framework.switch_law import Case, Held, Law, Values
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Dc,
    Noise,
    Op,
    Result,
    Simulation,
    Tran,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    simulation_proto,
)

_GF = pdk_testing.load("gf180mcuD")
_SWEEP = os.environ.get("SWITCH_LAW_SWEEP") == "1"

# How far the current through a switch with 1 V across it may be from the
# card's own, of it: the solve's last places.
_OWN = 1e-12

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
    (session,) = found.read().sessions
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


class RegressionTest(unittest.TestCase):
    held: list[Held]

    @classmethod
    def setUpClass(cls) -> None:
        cases = switch_law.regression(_SWEEP)
        for case in cases:
            assert switch_law.supported(case.values), case
        cls.held = [switch_law.held(r) for r in switch_law.simulated(cases)]

    def test_every_case_is_the_laws_within_the_stated_accuracy(self) -> None:
        """The current through the switch, the card's own current and the
        transconductance, each within its tolerance, and each finite."""
        self.assertGreater(len(self.held), 9000 if not _SWEEP else 55000)
        for held in self.held:
            self.assertEqual(held.notes, [], switch_law.described(held))
        outside = [h for h in self.held if max(h.ratios()) > 1]
        worst = max(self.held, key=lambda h: max(h.ratios()))
        self.assertEqual(
            len(outside),
            0,
            "\n".join(switch_law.described(h) for h in outside[:10])
            or switch_law.described(worst),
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
                    switch_law.described(held),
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
            "\n".join(f"{h.broken}: {switch_law.described(h)}" for h in broken[:10]),
        )

    def test_the_reviewed_cases_are_the_laws(self) -> None:
        """The two cases that a review found the card of v(cp, cn) wrong
        on, above on and of the other sign: the law's within its
        arithmetic."""
        reviewed = [h for h in self.held if h.reading.case in switch_law.REVIEWED]
        self.assertEqual(len(reviewed), len(switch_law.REVIEWED))
        for held in reviewed:
            self.assertLessEqual(
                held.current_error,
                switch_law.ARITHMETIC * abs(held.law_current),
                switch_law.described(held),
            )

    def test_with_1_v_across_its_current_is_its_cards_own(self) -> None:
        """Its control's resistor and source hold a node of its own at
        v(cp, cn), which the card reads alone, so that no level of the control's pins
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
            self.assertLessEqual(
                abs(current - card), _OWN * abs(card), switch_law.described(h)
            )


@schematic_script(name="inverter")
def _inverter(p: NoParameters, pdk: Pdk) -> str:
    """A gf180mcuD inverter of the core devices' least sizes, its pmos
    twice its nmos's width."""
    del p
    core = pdk.device_class("core")
    nw, length = 2 * core.min_width_nm, core.min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {2 * nw}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {nw}, l = {length})
    """


def _placed_inverter() -> Block:
    """The review's inverter beside its switches, its fingers 10 nm either
    side of its cell's centre, so that the gradient shifts them."""
    places = (Place("MN", "nmos", 10.0, 0), Place("MP", "pmos", -10.0, 0))
    return replace(_inverter(NoParameters(), _GF), places=Places(lambda: places))


# A review's eight switches, of a deck that a gradient's tolerance left with
# no operating point, its 896th, 910th, 914th, 960th, 961st, 976th, 977th and
# 985th cases, beside a gf180mcuD inverter (`_placed_inverter`): its 960th's
# band, 0.39 uV at 3.3 V, moved its current by more than 1e-9 of it with a
# last place of its control, so that Newton's iteration ran to its limit, its
# node moving by 4.4e-16 V.
_GRADIENT_REVIEWED = (
    Case(
        Values(
            32344713.369022593,
            1787543221971.8914,
            -3252.9920613450163,
            0.24277394020383042,
        ),
        -3254.8787735104956,
        -1.7214959650662844,
    ),
    Case(
        Values(
            4.490994720766565e-05,
            25004297.933593113,
            0.0001331520082396532,
            1.7700876204254372e-09,
        ),
        0.00013315216638012264,
        0.0,
        a=-230705.95826100933,
        b=-230706.95826100933,
    ),
    Case(
        Values(
            326595.27792176814,
            105126322.56653884,
            24463.565508283802,
            0.015372315520839603,
        ),
        24463.217516934208,
        -0.3524338012156814,
        a=89.84895326633985,
        b=-18.5555211945795,
    ),
    Case(
        Values(0.017315011620630892, 4501408.558850699, 3.3, 3.8778669601325563e-07),
        0.8550640365306561,
        -2.444936082443153,
        a=0.030958773403984896,
        b=0.029680107432522862,
    ),
    Case(
        Values(
            2.3117059692372917e-05,
            665441716.3628991,
            0.008715371599755214,
            1.6627654913627869e-09,
        ),
        0.008715371897701664,
        0.0,
    ),
    Case(
        Values(
            1.3403138906653659e-06,
            5.5615792519484095e-05,
            1.975299585453596e-05,
            1.829304261944267e-09,
        ),
        6465.527308557426,
        6465.527288804005,
    ),
    Case(
        Values(
            0.000524643565661862,
            7796101312168.008,
            -28.00002211900984,
            0.013910022296168957,
        ),
        93530.04620357207,
        93558.0429703081,
    ),
    Case(
        Values(
            0.00011113064334581719,
            15890811.85879777,
            3.858473068388907e-09,
            1.5393352853885327e-09,
        ),
        2336.6170740556695,
        2336.6170740511866,
        a=-61149.12179700171,
        b=-61191.82950989338,
    ),
)


def _widened(case: Case, reltol: float) -> Case:
    """`case` with its band widened to the least that `reltol` takes, where
    it is narrower."""
    width = max(case.values.width, switch_law.least_width(case.values, reltol))
    return replace(case, values=replace(case.values, width=width))


def _hold(test: unittest.TestCase, readings: list[switch_law.Reading]) -> None:
    """Each of `readings` within its tolerance, of the law at some control."""
    for held in (switch_law.held(r) for r in readings):
        test.assertEqual(held.notes, [], switch_law.described(held))
        test.assertEqual(held.broken, [], switch_law.described(held))
        test.assertLessEqual(max(held.ratios()), 1, switch_law.described(held))


class ToleranceTest(unittest.TestCase):
    """The deck compiler's least band of each tolerance that an operating
    point of a deck is solved to (spice_writer.rs, `switch_least_width`)."""

    def test_the_review_of_a_gradients_deck(self) -> None:
        """The review's deck, its eight switches beside its inverter. At an
        operating point's tolerance, 1e-6, each switch is taken and is the
        law's. At a gradient's, 1e-9, the first whose band four last places
        of its control move past it is refused, named with the band that it
        needs, and so is the review's S960 alone widened; four are narrower
        than 1e-9 takes, and each widened to the least that it takes, S960
        among them, the deck solves and every switch is the law's."""
        inverter = _placed_inverter()
        _hold(self, switch_law.simulated(_GRADIENT_REVIEWED, inverter=inverter))
        least = switch_law.least_width(_GRADIENT_REVIEWED[1].values, 1e-9)
        with self.assertRaisesRegex(
            ProtocolError,
            re.escape(
                "switch 'S1': its band of 1.7700876204254372e-09 V is narrower than "
                f"the {least!r} V that an operating point solved to reltol 1e-09 needs"
            ),
        ):
            switch_law.simulated(_GRADIENT_REVIEWED, gradient=True, inverter=inverter)
        s960_alone = list(_GRADIENT_REVIEWED)
        s960_alone[3] = _widened(s960_alone[3], 1e-9)
        with self.assertRaisesRegex(ProtocolError, "switch 'S1'"):
            switch_law.simulated(s960_alone, gradient=True, inverter=inverter)
        widened = [_widened(case, 1e-9) for case in _GRADIENT_REVIEWED]
        self.assertEqual(
            [
                case.values.width != widened[i].values.width
                for i, case in enumerate(_GRADIENT_REVIEWED)
            ],
            [False, True, True, True, True, False, False, False],
        )
        _hold(self, switch_law.simulated(widened, gradient=True, inverter=inverter))

    def test_each_tolerance_takes_its_least_band_and_refuses_a_narrower_one(
        self,
    ) -> None:
        """The widest switch at 3.3 V: of each analysis's tolerance, a band
        a part in 1e9 above its least is taken and solves to the law, one a
        part in 1e9 below it is refused: an `Op` and a `Dc` at 1e-6, and
        under a gradient at 1e-9; an `Ac`, a `Tran` and a `Noise`, at 1e-3,
        take the circuit's least band, 1e-9 of the threshold, which an
        `Op` refuses, as the operating point kept after them is solved to
        theirs too."""
        values = Values(1e-6, 1e15, 3.3, 1.0)
        dc = Dc("A0", 0.9, 1.1, 0.1)
        for analysis, gradient, reltol, option in (
            (Op(), False, 1e-6, "option reltol=1e-6"),
            (dc, False, 1e-6, "option reltol=1e-6"),
            (Op(), True, 1e-9, "option reltol=1e-9"),
            (dc, True, 1e-9, "option reltol=1e-9"),
        ):
            least = switch_law.least_width(values, reltol)
            with self.subTest(analysis=type(analysis).__name__, gradient=gradient):
                for width, taken in (
                    (least * (1 + 1e-9), True),
                    (least * (1 - 1e-9), False),
                ):
                    at = replace(values, width=width)
                    case = Case(at, 3.3 + 0.25 * width, 0.0)
                    block = switch_law.bench([case])
                    if not taken:
                        with self.assertRaisesRegex(
                            ProtocolError, f"reltol {reltol!r}"
                        ):
                            switch_law.compiled(block, (analysis,), gradient=gradient)
                        continue
                    planned = switch_law.compiled(block, (analysis,), gradient=gradient)
                    self.assertIn(option, planned.request.deck)
                    if isinstance(analysis, Op):
                        _hold(self, switch_law.simulated([case], gradient=gradient))
        narrowest = Case(replace(values, width=3.3e-9), 3.3, 0.0)
        block = switch_law.bench([narrowest])
        with self.assertRaisesRegex(ProtocolError, "reltol 1e-06"):
            switch_law.compiled(block, (Op(),))
        for analysis in (
            Ac(1e3, 1e3, 1),
            Tran(1e-9, 1e-8),
            Noise("b0", "P0", 1e3, 1e4, points_per_decade=1),
        ):
            with self.subTest(analysis=type(analysis).__name__):
                switch_law.compiled(block, (analysis,), gradient=True)

    def test_an_empty_save_list_saves_the_control_under_a_name_no_net_has(self) -> None:
        """A deck whose every pin is its ground saves no vector of its own,
        so that ngspice saves every vector: a switch's control's node, whose
        name holds a `#`, which no net of a circuit does, and which the spec
        view's reader leaves out (ledare/view/spec/op.rs). Its control's
        resistor and source have no branch, so no current of theirs is
        saved. ngspice's `write <file> all` of a plot of one vector writes it
        again as `v(all)`; a switch's deck writes each plot, the analysis's
        and the operating point's capture, with `plainwrite` set, which
        writes the one vector alone (deck.rs, `plotted`)."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "S1",
            Values(1e3, 1e12, 0.5, 0.1).part(),
            a=GROUND,
            b=GROUND,
            cp=GROUND,
            cn=GROUND,
        )
        planned = switch_law.compiled(
            netlist.build("grounded", [ground(GROUND)]), (Op(),)
        )
        lines = planned.request.deck.splitlines()
        self.assertIn("save ", [line for line in lines if line.startswith("save")])
        for write in ("write @LEDARE_OUTPUT@/0_0.raw all", "write $ledare_point all"):
            written = lines.index(write)
            self.assertEqual(lines[written - 1], "set plainwrite", write)
            self.assertEqual(lines[written + 1], "unset plainwrite", write)
        outputs = switch_law.outputs(planned)
        for name in ("0_0.raw", "0_op.raw"):
            (plot,) = raw_testing.plots(outputs[name])
            self.assertEqual(sorted(plot.variables), ["v(s1#control)"], name)

    def test_a_net_named_all_is_refused_and_one_named_ally_saved_alone(
        self,
    ) -> None:
        """A switch's deck of a net named `all`, in any case, is refused, as
        ngspice's `save v(all)` saves every vector, the switch's control's
        node among them (ledare/toolbox/ngspice/docs/decisions.md, "A deck
        saves no net of a name that ngspice's `save` reads as a word of its
        own, ..."). Of the same deck whose net is `ally`, a word that `save`
        reads as a net's, the capture saves the deck's own vectors alone,
        `v(ally)` beside `v(out)` at 1 V, and not the control's node."""

        def named(net: str) -> Block:
            netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            netlist.add("VA", parts.vsource(1.0), p=net, n=GROUND)
            netlist.add("R1", parts.resistor(1e3), a=net, b="out")
            netlist.add(
                "S1",
                Values(1e3, 1e12, 0.5, 0.1).part(),
                a="out",
                b=GROUND,
                cp=GROUND,
                cn=GROUND,
            )
            return netlist.build("named_all", [ground(GROUND)])

        for net in ("all", "ALL"):
            with (
                self.subTest(net=net),
                self.assertRaisesRegex(
                    ProtocolError, f"net '{net}': ngspice can't save a net of that name"
                ),
            ):
                switch_law.compiled(named(net), (Op(),))
        planned = switch_law.compiled(named("ally"), (Op(),))
        self.assertIn("set plainwrite", planned.request.deck.splitlines())
        (plot,) = raw_testing.plots(switch_law.outputs(planned)["0_op.raw"])
        self.assertEqual(sorted(plot.variables), ["i(vva)", "v(ally)", "v(out)"])
        self.assertEqual(float(np.real(plot.vectors["v(ally)"])[0]), 1.0)
        self.assertAlmostEqual(
            float(np.real(plot.vectors["v(out)"])[0]), 1.0, delta=1e-6
        )


def _off_band(case: Case) -> bool:
    """Whether the control, within the second allowance's last places, is
    outside the band."""
    law = Law(case.values)
    delta = switch_law.LAST_PLACES * Decimal(math.ulp(case.magnitude()))
    control = case.control()
    return law.place(control + delta) <= 0 or law.place(control - delta) >= 1


if __name__ == "__main__":
    unittest.main()
